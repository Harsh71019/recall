use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    routing::{delete, get},
};
use recall_store::integrations::{self, IntegrationToken, Scope};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{ApiError, checked_text};

pub fn routes(path: &'static str, revoke_path: &'static str, scope: Scope) -> Router<PgPool> {
    Router::new()
        .route(path, get(tokens).post(make_token))
        .route(revoke_path, delete(revoke_token))
        .layer(Extension(scope))
}

async fn tokens(
    State(pool): State<PgPool>,
    Extension(scope): Extension<Scope>,
) -> Result<Json<Vec<IntegrationToken>>, ApiError> {
    Ok(Json(integrations::tokens(&pool, scope).await?))
}

#[derive(Deserialize)]
struct TokenLabel {
    label: String,
}

#[derive(Serialize)]
struct Created {
    secret: String,
    token: IntegrationToken,
}

async fn make_token(
    State(pool): State<PgPool>,
    Extension(scope): Extension<Scope>,
    Json(input): Json<TokenLabel>,
) -> Result<
    (
        StatusCode,
        [(header::HeaderName, &'static str); 1],
        Json<Created>,
    ),
    ApiError,
> {
    let label = checked_text(&input.label, 100)?;
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not generate an integration token.",
        )
    })?;
    let secret = format!("recall_{}", hex::encode(bytes));
    let hash = Sha256::digest(secret.as_bytes());
    let token = integrations::add_token(&pool, scope, label, &hash).await?;
    Ok((
        StatusCode::CREATED,
        [(header::CACHE_CONTROL, "no-store")],
        Json(Created { secret, token }),
    ))
}

async fn revoke_token(
    State(pool): State<PgPool>,
    Extension(scope): Extension<Scope>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    integrations::revoke_token(&pool, scope, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn bearer_hash(headers: &HeaderMap) -> Option<[u8; 32]> {
    let (scheme, token) = headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .split_once(' ')?;
    let suffix = token.strip_prefix("recall_")?;
    if !scheme.eq_ignore_ascii_case("Bearer")
        || suffix.len() != 64
        || !suffix.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    Some(Sha256::digest(token.as_bytes()).into())
}
