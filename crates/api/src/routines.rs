use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, put},
};
use chrono::{NaiveDate, Utc};
use recall_store::{
    Journal,
    routines::{self, MeditationState},
};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{ApiError, checked_text};

pub fn routes() -> Router<PgPool> {
    Router::new()
        .route("/api/v1/rubric", put(save_rubric))
        .route("/api/v1/work-samples/{id}/score", put(score))
        .route("/api/v1/meditation", get(meditation).post(start_meditation))
        .route("/api/v1/meditation/{id}/finish", put(finish_meditation))
}

#[derive(Deserialize)]
struct RubricInput {
    goal: i64,
    version: i32,
    criteria: Vec<String>,
}

async fn save_rubric(
    State(pool): State<PgPool>,
    Json(mut input): Json<RubricInput>,
) -> Result<Json<Journal>, ApiError> {
    if !(1..=8).contains(&input.criteria.len()) || !(0..i32::MAX).contains(&input.version) {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Use one to eight criteria.",
        ));
    }
    for criterion in &mut input.criteria {
        *criterion = checked_text(criterion, 240)?;
    }
    Ok(Json(
        routines::save_rubric(&pool, input.goal, input.version, input.criteria).await?,
    ))
}
#[derive(Deserialize)]
struct Assessment {
    met: Vec<bool>,
}

async fn score(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
    Json(input): Json<Assessment>,
) -> Result<Json<Journal>, ApiError> {
    Ok(Json(routines::score(&pool, id, input.met).await?))
}
#[derive(Deserialize)]
struct MeditationInput {
    id: Uuid,
    day: NaiveDate,
    minutes: i32,
}

async fn meditation(State(pool): State<PgPool>) -> Result<Json<MeditationState>, ApiError> {
    Ok(Json(routines::meditation(&pool).await?))
}
async fn start_meditation(
    State(pool): State<PgPool>,
    Json(input): Json<MeditationInput>,
) -> Result<Json<MeditationState>, ApiError> {
    if !(1..=60).contains(&input.minutes)
        || (input.day - Utc::now().date_naive()).num_days().abs() > 1
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose 1 to 60 minutes and use today's local date.",
        ));
    }
    Ok(Json(
        routines::start_meditation(&pool, input.id, input.day, input.minutes).await?,
    ))
}
async fn finish_meditation(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<MeditationState>, ApiError> {
    Ok(Json(routines::finish_meditation(&pool, id).await?))
}
