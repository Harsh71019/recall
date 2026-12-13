use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
};
use chrono::{NaiveDate, Utc};
use recall_store::health::{self, DayContext, ImportResult, Manual};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::{ApiError, checked_text, health_import};

pub fn browser_routes() -> Router<PgPool> {
    Router::new().route("/api/v1/context/{day}", get(day).put(save_day))
}

pub fn ingest_routes() -> Router<PgPool> {
    Router::new()
        .route("/api/v1/ingest/apple-health", post(ingest))
        .layer(DefaultBodyLimit::max(1024 * 1024))
}

async fn day(
    State(pool): State<PgPool>,
    Path(day): Path<NaiveDate>,
) -> Result<Json<DayContext>, ApiError> {
    Ok(Json(health::day(&pool, day).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManualInput {
    revision: i32,
    manual: Manual,
}

async fn save_day(
    State(pool): State<PgPool>,
    Path(day): Path<NaiveDate>,
    Json(mut input): Json<ManualInput>,
) -> Result<Json<DayContext>, ApiError> {
    let data = &mut input.manual;
    if input.revision < 0
        || [
            data.sleep_minutes,
            data.exercise_minutes,
            data.learning_minutes,
            data.meditation_minutes,
        ]
        .into_iter()
        .flatten()
        .any(|value| !(0.0..=1440.0).contains(&value))
        || data
            .caffeine_mg
            .is_some_and(|value| !(0.0..=2000.0).contains(&value))
        || data
            .wake_at
            .is_some_and(|wake| (wake.date_naive() - day).num_days().abs() > 1 || wake > Utc::now())
        || !matches!(
            data.sleep_quality.as_deref(),
            None | Some("poor" | "fair" | "good")
        )
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Some context values are outside the accepted range.",
        ));
    }
    data.exercise_kind = data
        .exercise_kind
        .as_deref()
        .map(|text| checked_text(text, 100))
        .transpose()?;
    data.note = data
        .note
        .as_deref()
        .map(|text| checked_text(text, 2000))
        .transpose()?;
    Ok(Json(
        health::save_manual(&pool, day, input.revision, input.manual).await?,
    ))
}

async fn ingest(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<ImportResult>, ApiError> {
    let unauthorized = || {
        ApiError(
            StatusCode::UNAUTHORIZED,
            "A valid Apple Health integration token is required.",
        )
    };
    let hash = crate::integrations::bearer_hash(&headers).ok_or_else(unauthorized)?;
    if !recall_store::integrations::active_token(
        &pool,
        recall_store::integrations::Scope::AppleHealth,
        &hash,
    )
    .await?
    {
        return Err(unauthorized());
    }
    let json: serde_json::Value = serde_json::from_slice(&body).map_err(|_| {
        ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid Health import JSON.",
        )
    })?;
    let payload_hash = Sha256::digest(json.to_string().as_bytes());
    let input = serde_json::from_value(json).map_err(|_| {
        ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Use the Recall daily payload or a supported Health Auto Export JSON summary.",
        )
    })?;
    let batch = health_import::normalize(input, Utc::now())
        .map_err(|message| ApiError(StatusCode::UNPROCESSABLE_ENTITY, message))?;
    let result = health::import(
        &pool,
        &hash,
        &payload_hash,
        batch.source,
        batch.metrics,
        batch.workouts,
    )
    .await?;
    Ok(Json(result.ok_or_else(unauthorized)?))
}
