//! Owner endpoints for suggested review cards and the battery schedule.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use recall_store::{
    StoreError, automation,
    card_drafts::{self, Decision, Pending},
};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{ApiError, checked_text};

pub fn routes() -> Router<PgPool> {
    Router::new()
        .route("/api/v1/card-drafts", get(drafts))
        .route("/api/v1/card-drafts/{id}", post(decide))
        .route("/api/v1/battery/schedule", get(schedule).put(set_schedule))
}

async fn drafts(State(pool): State<PgPool>) -> Result<Json<Vec<Pending>>, ApiError> {
    Ok(Json(card_drafts::pending(&pool).await?))
}

async fn decide(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
    Json(mut decision): Json<Decision>,
) -> Result<Json<Option<Uuid>>, ApiError> {
    if decision.accept {
        decision.front = decision
            .front
            .as_deref()
            .map(|text| checked_text(text, 1000))
            .transpose()?;
        decision.back = decision
            .back
            .as_deref()
            .map(|text| checked_text(text, 3000))
            .transpose()?;
        decision.topic = decision
            .topic
            .as_deref()
            .map(|text| checked_text(text, 120))
            .transpose()?;
    }
    Ok(Json(card_drafts::decide(&pool, id, decision).await?))
}

async fn schedule(State(pool): State<PgPool>) -> Result<Json<Vec<i16>>, ApiError> {
    Ok(Json(automation::battery_days(&pool).await?))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Schedule {
    weekdays: Vec<i16>,
}

async fn set_schedule(
    State(pool): State<PgPool>,
    Json(input): Json<Schedule>,
) -> Result<Json<Vec<i16>>, ApiError> {
    automation::set_battery_days(&pool, input.weekdays)
        .await
        .map(Json)
        .map_err(|error| match error {
            StoreError::Conflict => ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Choose at least one weekday, numbered 1 (Monday) to 7 (Sunday).",
            ),
            other => other.into(),
        })
}
