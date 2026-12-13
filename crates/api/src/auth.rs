use std::{
    collections::{HashMap, VecDeque},
    env,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgPool, Postgres, Transaction, types::Json as DbJson};
use subtle::ConstantTimeEq;
use webauthn_rs::prelude::*;

use crate::{ApiError, StoreError};

const SESSION_COOKIE: &str = "__Host-recall";
const CHALLENGE_COOKIE: &str = "__Host-recall-challenge";
const SESSION_SECONDS: i64 = 7 * 24 * 3600;
const CHALLENGE_SECONDS: i64 = 300;
const MAX_PASSKEYS: i64 = 16;

type TokenHash = [u8; 32];

#[derive(Clone)]
pub enum Auth {
    LocalDevelopment,
    Passkeys(Arc<Passkeys>),
}

pub struct Passkeys {
    webauthn: Webauthn,
    pool: PgPool,
    origin: String,
    enrollment_hash: Option<TokenHash>,
    pending: Mutex<HashMap<TokenHash, Pending>>,
    rate: Mutex<VecDeque<Instant>>,
}

struct Pending {
    expires: Instant,
    ceremony: Ceremony,
}

enum Ceremony {
    Enroll(PasskeyRegistration, Enrollment),
    SignIn(PasskeyAuthentication),
}

enum Enrollment {
    Initial,
    Additional(TokenHash),
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthStatus {
    mode: &'static str,
    signed_in: bool,
    enrolled: bool,
    expires_at: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartEnrollment {
    enrollment_token: Option<String>,
}

type AuthResult<T> = Result<T, ApiError>;

impl Auth {
    pub fn from_env(pool: PgPool) -> Result<Self, Box<dyn std::error::Error>> {
        if env::var("RECALL_DEV_BYPASS").as_deref() == Ok("true") {
            if env::var_os("RECALL_PUBLIC_ORIGIN").is_some() {
                return Err("RECALL_DEV_BYPASS cannot be used with RECALL_PUBLIC_ORIGIN".into());
            }
            tracing::warn!("Recall development mode is running without passkey protection");
            return Ok(Self::LocalDevelopment);
        }
        let origin = Url::parse(&env::var("RECALL_PUBLIC_ORIGIN")?)?;
        let host = origin
            .host_str()
            .ok_or("RECALL_PUBLIC_ORIGIN requires a host")?;
        if (origin.scheme() != "https" && !(origin.scheme() == "http" && host == "localhost"))
            || origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
            || !origin.username().is_empty()
            || origin.password().is_some()
        {
            return Err("RECALL_PUBLIC_ORIGIN must be an HTTPS origin or http://localhost for local testing".into());
        }
        let enrollment_hash = env::var("RECALL_ENROLL_TOKEN")
            .ok()
            .filter(|token| !token.is_empty())
            .map(|token| {
                if token.len() < 32 {
                    return Err("RECALL_ENROLL_TOKEN must contain at least 32 characters");
                }
                Ok(digest(token.as_bytes()))
            })
            .transpose()?;
        let webauthn = WebauthnBuilder::new(host, &origin)?
            .rp_name("Recall")
            .build()?;
        Ok(Self::Passkeys(Arc::new(Passkeys {
            webauthn,
            pool,
            origin: origin.origin().ascii_serialization(),
            enrollment_hash,
            pending: Mutex::new(HashMap::new()),
            rate: Mutex::new(VecDeque::new()),
        })))
    }

    fn passkeys(&self) -> AuthResult<&Passkeys> {
        match self {
            Self::Passkeys(auth) => Ok(auth),
            Self::LocalDevelopment => Err(ApiError(
                StatusCode::NOT_FOUND,
                "Passkeys are disabled in local development.",
            )),
        }
    }

    pub fn browser_routes(self) -> Router {
        Router::new()
            .route("/api/v1/auth/status", get(status))
            .route("/api/v1/auth/register/start", post(register_start))
            .route("/api/v1/auth/register/finish", post(register_finish))
            .route("/api/v1/auth/sign-in/start", post(sign_in_start))
            .route("/api/v1/auth/sign-in/finish", post(sign_in_finish))
            .route("/api/v1/auth/sign-out", post(sign_out))
            .layer(middleware::from_fn(no_store))
            .with_state(self)
    }
}

pub async fn protect(State(auth): State<Auth>, request: Request, next: Next) -> Response {
    let Auth::Passkeys(auth) = auth else {
        return match require_loopback(request.headers()) {
            Ok(()) => next.run(request).await,
            Err(error) => error.into_response(),
        };
    };
    let check_origin = !matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    let headers = request.headers().clone();
    let check = async {
        if check_origin {
            auth.require_origin(&headers)?;
        }
        if auth.session(&headers).await?.is_none() {
            return Err(ApiError(
                StatusCode::UNAUTHORIZED,
                "Sign in with your Recall passkey.",
            ));
        }
        Ok(())
    }
    .await;
    let mut response = match check {
        Ok(()) => next.run(request).await,
        Err(error) => error.into_response(),
    };
    prevent_cache(&mut response);
    response
}

fn require_loopback(headers: &HeaderMap) -> AuthResult<()> {
    fn local(host: &str) -> bool {
        matches!(host, "localhost" | "127.0.0.1" | "[::1]")
    }
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .and_then(|host| host.parse::<axum::http::uri::Authority>().ok());
    let origin_ok = headers.get(header::ORIGIN).is_none_or(|origin| {
        origin
            .to_str()
            .ok()
            .and_then(|value| Url::parse(value).ok())
            .is_some_and(|url| url.host_str().is_some_and(local))
    });
    if !host.is_some_and(|authority| local(authority.host())) || !origin_ok {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "Local development mode requires a loopback host and origin.",
        ));
    }
    Ok(())
}

fn prevent_cache(response: &mut Response) {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
}

async fn no_store(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    prevent_cache(&mut response);
    response
}

async fn status(State(auth): State<Auth>, headers: HeaderMap) -> AuthResult<Json<AuthStatus>> {
    let status = match auth {
        Auth::LocalDevelopment => {
            require_loopback(&headers)?;
            AuthStatus {
                mode: "development",
                signed_in: true,
                enrolled: false,
                expires_at: None,
            }
        }
        Auth::Passkeys(auth) => {
            let expires_at = auth.session(&headers).await?;
            let enrolled = auth.credential_count().await? > 0;
            AuthStatus {
                mode: "passkey",
                signed_in: expires_at.is_some(),
                enrolled,
                expires_at,
            }
        }
    };
    Ok(Json(status))
}

async fn register_start(
    State(auth): State<Auth>,
    headers: HeaderMap,
    Json(input): Json<StartEnrollment>,
) -> AuthResult<Response> {
    let auth = auth.passkeys()?;
    auth.require_origin(&headers)?;
    auth.limit()?;
    let count = auth.credential_count().await?;
    let enrollment = if count == 0 {
        let supplied = input
            .enrollment_token
            .as_ref()
            .map(|token| digest(token.as_bytes()));
        if !auth
            .enrollment_hash
            .zip(supplied)
            .is_some_and(|(expected, supplied)| bool::from(expected.ct_eq(&supplied)))
        {
            return Err(ApiError(
                StatusCode::FORBIDDEN,
                "The owner enrollment token is required.",
            ));
        }
        Enrollment::Initial
    } else {
        let token = cookie_hash(&headers, SESSION_COOKIE).ok_or(sign_in_required())?;
        if auth.session(&headers).await?.is_none() {
            return Err(sign_in_required());
        }
        Enrollment::Additional(token)
    };
    if count >= MAX_PASSKEYS {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "The passkey limit has been reached.",
        ));
    }
    let user: Uuid = sqlx::query_scalar("SELECT user_handle FROM recall_owner WHERE singleton")
        .fetch_one(&auth.pool)
        .await
        .map_err(database)?;
    let exclude: Vec<Vec<u8>> = sqlx::query_scalar("SELECT credential_id FROM owner_passkey")
        .fetch_all(&auth.pool)
        .await
        .map_err(database)?;
    let (challenge, state) = auth
        .webauthn
        .start_passkey_registration(
            user,
            "recall-owner",
            "Recall owner",
            Some(exclude.into_iter().map(Into::into).collect()),
        )
        .map_err(webauthn_error)?;
    auth.challenge_response(Ceremony::Enroll(state, enrollment), challenge, &headers)
}

async fn register_finish(
    State(auth): State<Auth>,
    headers: HeaderMap,
    Json(credential): Json<RegisterPublicKeyCredential>,
) -> AuthResult<Response> {
    let auth = auth.passkeys()?;
    auth.require_origin(&headers)?;
    let Ceremony::Enroll(state, enrollment) = auth.consume_challenge(&headers)? else {
        return Err(challenge_expired());
    };
    let passkey = auth
        .webauthn
        .finish_passkey_registration(&credential, &state)
        .map_err(webauthn_error)?;
    let mut tx = auth.pool.begin().await.map_err(database)?;
    sqlx::query("SELECT user_handle FROM recall_owner WHERE singleton FOR UPDATE")
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM owner_passkey")
        .fetch_one(&mut *tx)
        .await
        .map_err(database)?;
    match enrollment {
        Enrollment::Initial if count != 0 => {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Owner enrollment is already complete.",
            ));
        }
        Enrollment::Additional(token) => {
            let valid: Option<Vec<u8>> = sqlx::query_scalar("SELECT token_hash FROM owner_session WHERE token_hash=$1 AND expires_at > now() FOR UPDATE")
                .bind(token.as_slice()).fetch_optional(&mut *tx).await.map_err(database)?;
            if cookie_hash(&headers, SESSION_COOKIE) != Some(token) || valid.is_none() {
                return Err(sign_in_required());
            }
        }
        Enrollment::Initial => {}
    }
    if count >= MAX_PASSKEYS {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "The passkey limit has been reached.",
        ));
    }
    let rows = sqlx::query(
        "INSERT INTO owner_passkey(credential_id, passkey) VALUES ($1,$2) ON CONFLICT DO NOTHING",
    )
    .bind(passkey.cred_id().as_ref())
    .bind(DbJson(&passkey))
    .execute(&mut *tx)
    .await
    .map_err(database)?;
    if rows.rows_affected() != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "This passkey is already enrolled.",
        ));
    }
    establish_session(tx, &headers).await
}

async fn sign_in_start(State(auth): State<Auth>, headers: HeaderMap) -> AuthResult<Response> {
    let auth = auth.passkeys()?;
    auth.require_origin(&headers)?;
    auth.limit()?;
    let credentials: Vec<DbJson<Passkey>> =
        sqlx::query_scalar("SELECT passkey FROM owner_passkey ORDER BY created_at")
            .fetch_all(&auth.pool)
            .await
            .map_err(database)?;
    if credentials.is_empty() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "Enroll the first Recall passkey.",
        ));
    }
    let credentials: Vec<_> = credentials.into_iter().map(|DbJson(value)| value).collect();
    let (challenge, state) = auth
        .webauthn
        .start_passkey_authentication(&credentials)
        .map_err(webauthn_error)?;
    auth.challenge_response(Ceremony::SignIn(state), challenge, &headers)
}

async fn sign_in_finish(
    State(auth): State<Auth>,
    headers: HeaderMap,
    Json(credential): Json<PublicKeyCredential>,
) -> AuthResult<Response> {
    let auth = auth.passkeys()?;
    auth.require_origin(&headers)?;
    let Ceremony::SignIn(state) = auth.consume_challenge(&headers)? else {
        return Err(challenge_expired());
    };
    let result = auth
        .webauthn
        .finish_passkey_authentication(&credential, &state)
        .map_err(webauthn_error)?;
    if !result.user_verified() {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "The passkey must verify the owner.",
        ));
    }
    let mut tx = auth.pool.begin().await.map_err(database)?;
    let id = result.cred_id().as_ref();
    let DbJson(mut passkey): DbJson<Passkey> =
        sqlx::query_scalar("SELECT passkey FROM owner_passkey WHERE credential_id=$1 FOR UPDATE")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(database)?
            .ok_or(sign_in_required())?;
    if passkey.update_credential(&result) == Some(true) {
        sqlx::query("UPDATE owner_passkey SET passkey=$2 WHERE credential_id=$1")
            .bind(id)
            .bind(DbJson(passkey))
            .execute(&mut *tx)
            .await
            .map_err(database)?;
    }
    establish_session(tx, &headers).await
}

async fn sign_out(State(auth): State<Auth>, headers: HeaderMap) -> AuthResult<Response> {
    let auth = auth.passkeys()?;
    auth.require_origin(&headers)?;
    if let Some(token) = cookie_hash(&headers, SESSION_COOKIE) {
        sqlx::query("DELETE FROM owner_session WHERE token_hash=$1")
            .bind(token.as_slice())
            .execute(&auth.pool)
            .await
            .map_err(database)?;
    }
    if let Some(token) = cookie_hash(&headers, CHALLENGE_COOKIE) {
        auth.pending.lock().map_err(|_| internal())?.remove(&token);
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    set_cookie(&mut response, SESSION_COOKIE, "", 0);
    set_cookie(&mut response, CHALLENGE_COOKIE, "", 0);
    Ok(response)
}

impl Passkeys {
    fn require_origin(&self, headers: &HeaderMap) -> AuthResult<()> {
        if headers
            .get(header::ORIGIN)
            .and_then(|origin| origin.to_str().ok())
            != Some(self.origin.as_str())
        {
            return Err(ApiError(
                StatusCode::FORBIDDEN,
                "Recall requires a request from its configured origin.",
            ));
        }
        Ok(())
    }

    fn limit(&self) -> AuthResult<()> {
        let now = Instant::now();
        let mut attempts = self.rate.lock().map_err(|_| internal())?;
        while attempts
            .front()
            .is_some_and(|time| now.duration_since(*time) >= Duration::from_secs(60))
        {
            attempts.pop_front();
        }
        if attempts.len() >= 30 {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "Wait a minute before starting another sign-in.",
            ));
        }
        attempts.push_back(now);
        Ok(())
    }

    async fn session(&self, headers: &HeaderMap) -> AuthResult<Option<i64>> {
        let Some(token) = cookie_hash(headers, SESSION_COOKIE) else {
            return Ok(None);
        };
        sqlx::query_scalar("SELECT (EXTRACT(EPOCH FROM expires_at) * 1000)::bigint FROM owner_session WHERE token_hash=$1 AND expires_at > now()")
            .bind(token.as_slice()).fetch_optional(&self.pool).await.map_err(database)
    }

    async fn credential_count(&self) -> AuthResult<i64> {
        sqlx::query_scalar("SELECT count(*) FROM owner_passkey")
            .fetch_one(&self.pool)
            .await
            .map_err(database)
    }

    fn challenge_response(
        &self,
        ceremony: Ceremony,
        challenge: impl Serialize,
        headers: &HeaderMap,
    ) -> AuthResult<Response> {
        let (token, token_hash) = new_token()?;
        let now = Instant::now();
        let mut pending = self.pending.lock().map_err(|_| internal())?;
        pending.retain(|_, item| item.expires > now);
        if let Some(old) = cookie_hash(headers, CHALLENGE_COOKIE) {
            pending.remove(&old);
        }
        if pending.len() >= 150 {
            return Err(ApiError(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many pending passkey requests.",
            ));
        }
        pending.insert(
            token_hash,
            Pending {
                expires: now + Duration::from_secs(CHALLENGE_SECONDS as u64),
                ceremony,
            },
        );
        let mut response = Json(challenge).into_response();
        set_cookie(&mut response, CHALLENGE_COOKIE, &token, CHALLENGE_SECONDS);
        Ok(response)
    }

    fn consume_challenge(&self, headers: &HeaderMap) -> AuthResult<Ceremony> {
        let hash = cookie_hash(headers, CHALLENGE_COOKIE).ok_or_else(challenge_expired)?;
        self.pending
            .lock()
            .map_err(|_| internal())?
            .remove(&hash)
            .filter(|pending| pending.expires > Instant::now())
            .map(|pending| pending.ceremony)
            .ok_or_else(challenge_expired)
    }
}

async fn establish_session(
    mut tx: Transaction<'_, Postgres>,
    headers: &HeaderMap,
) -> AuthResult<Response> {
    let (token, hash) = new_token()?;
    let old = cookie_hash(headers, SESSION_COOKIE);
    sqlx::query("DELETE FROM owner_session WHERE expires_at <= now() OR token_hash = $1")
        .bind(old.as_ref().map(|hash| hash.as_slice()))
        .execute(&mut *tx)
        .await
        .map_err(database)?;
    sqlx::query("INSERT INTO owner_session(token_hash, expires_at) VALUES ($1, now() + $2 * interval '1 second')")
        .bind(hash.as_slice()).bind(SESSION_SECONDS as f64).execute(&mut *tx).await.map_err(database)?;
    tx.commit().await.map_err(database)?;
    let mut response = StatusCode::NO_CONTENT.into_response();
    set_cookie(&mut response, SESSION_COOKIE, &token, SESSION_SECONDS);
    set_cookie(&mut response, CHALLENGE_COOKIE, "", 0);
    Ok(response)
}

fn digest(input: &[u8]) -> TokenHash {
    Sha256::digest(input).into()
}

fn new_token() -> AuthResult<(String, TokenHash)> {
    let mut random = [0_u8; 32];
    getrandom::fill(&mut random).map_err(|_| internal())?;
    let token = hex::encode(random);
    let hash = digest(token.as_bytes());
    Ok((token, hash))
}

fn cookie_hash(headers: &HeaderMap, name: &str) -> Option<TokenHash> {
    let value = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|cookie| cookie.split(';'))
        .filter_map(|segment| segment.trim().split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))?;
    (value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| digest(value.as_bytes()))
}

fn set_cookie(response: &mut Response, name: &str, value: &str, seconds: i64) {
    let cookie =
        format!("{name}={value}; Path=/; Max-Age={seconds}; Secure; HttpOnly; SameSite=Strict");
    response.headers_mut().append(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).expect("generated cookie is ASCII"),
    );
}

fn database(error: sqlx::Error) -> ApiError {
    StoreError::Database(error).into()
}

fn webauthn_error(error: WebauthnError) -> ApiError {
    tracing::debug!(%error, "WebAuthn verification failed");
    ApiError(
        StatusCode::UNAUTHORIZED,
        "Passkey verification failed. Try again.",
    )
}

fn internal() -> ApiError {
    ApiError(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Could not complete the passkey request.",
    )
}

fn challenge_expired() -> ApiError {
    ApiError(
        StatusCode::UNAUTHORIZED,
        "This passkey request expired. Start again.",
    )
}

fn sign_in_required() -> ApiError {
    ApiError(
        StatusCode::UNAUTHORIZED,
        "Sign in with your Recall passkey.",
    )
}
