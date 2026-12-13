use axum::{
    Extension, Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    routing::get,
};
use chrono::Utc;
use chrono_tz::Tz;
use recall_store::{
    hud::{self, Home, Hud},
    integrations::{self, Scope},
};
use sqlx::PgPool;

use crate::{ApiError, integrations::bearer_hash};

pub fn owner_routes(zone: Tz) -> Router<PgPool> {
    Router::new()
        .route("/api/v1/home-summary", get(home))
        .layer(Extension(zone))
}

pub fn integration_routes(zone: Tz) -> Router<PgPool> {
    Router::new()
        .route("/api/v1/stats/hud", get(feed))
        .layer(Extension(zone))
}

async fn home(
    State(pool): State<PgPool>,
    Extension(zone): Extension<Tz>,
) -> Result<Json<Home>, ApiError> {
    let now = Utc::now();
    Ok(Json(
        hud::snapshot(&pool, now.with_timezone(&zone).date_naive(), now).await?,
    ))
}

async fn feed(
    State(pool): State<PgPool>,
    Extension(zone): Extension<Tz>,
    headers: HeaderMap,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Hud>), ApiError> {
    let unauthorized = || {
        ApiError(
            StatusCode::UNAUTHORIZED,
            "A valid HUD read token is required.",
        )
    };
    let token = bearer_hash(&headers).ok_or_else(unauthorized)?;
    if !integrations::use_token(&pool, Scope::Hud, &token).await? {
        return Err(unauthorized());
    }
    let now = Utc::now();
    let result = hud::snapshot(&pool, now.with_timezone(&zone).date_naive(), now).await?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(result.into_hud()),
    ))
}
