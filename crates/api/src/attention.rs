use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use recall_store::attention::{self, Session, Submission};
use recall_store::battery::{self, Assessment, ResultRow};
use recall_store::guided::{self, CreateRun, Progress};
use sqlx::PgPool;
use uuid::Uuid;

use crate::ApiError;

pub fn routes() -> Router<PgPool> {
    Router::new()
        .route("/api/v1/attention/guided", post(start_guided))
        .route(
            "/api/v1/attention/guided/latest/{device}",
            get(latest_guided),
        )
        .route("/api/v1/attention/guided/{id}/end", post(end_guided))
        .route("/api/v1/attention", get(history).post(save))
        .route(
            "/api/v1/attention/battery",
            get(battery_history).post(save_battery),
        )
}

async fn history(State(pool): State<PgPool>) -> Result<Json<Vec<Session>>, ApiError> {
    Ok(Json(attention::history(&pool).await?))
}

async fn save(
    State(pool): State<PgPool>,
    Json(input): Json<Submission>,
) -> Result<Json<Session>, ApiError> {
    let minimum = match input.protocol.as_str() {
        "pvt-b-v1" => 180_000.0,
        "pvt-10-v1" => 600_000.0,
        _ => {
            return Err(ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Unknown attention protocol.",
            ));
        }
    };
    let invalid = input.invalid_reason.as_deref();
    if input
        .context
        .as_ref()
        .is_some_and(|context| !context.valid())
        || !(1.0..=1000.0).contains(&input.measured_hz)
        || !(0.0..=1000.0).contains(&input.frame_jitter_ms)
        || !(0..=200_000).contains(&input.dropped_frames)
        || !(0.0..=if invalid.is_none() {
            minimum + 10_500.0
        } else {
            86_400_000.0
        })
            .contains(&input.duration_ms)
        || (invalid.is_none()
            && (input.duration_ms < minimum
                || !input
                    .trials
                    .iter()
                    .any(|trial| trial.stimulus_at_ms.is_some())))
        || !matches!(
            invalid,
            None | Some("visibility" | "focus" | "stopped" | "frame timing")
        )
        || input.trials.len() > 2000
        || input.trials.iter().any(|trial| {
            (trial.stimulus_at_ms.is_none() && trial.response_at_ms.is_none())
                || [trial.stimulus_at_ms, trial.response_at_ms]
                    .into_iter()
                    .flatten()
                    .any(|time| !(0.0..=f64::from(input.duration_ms) + 1.0).contains(&time))
        })
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid attention session.",
        ));
    }
    Ok(Json(attention::save(&pool, input).await?))
}

async fn battery_history(State(pool): State<PgPool>) -> Result<Json<Vec<ResultRow>>, ApiError> {
    Ok(Json(battery::history(&pool).await?))
}

async fn save_battery(
    State(pool): State<PgPool>,
    Json(input): Json<Assessment>,
) -> Result<Json<ResultRow>, ApiError> {
    if !input.valid() {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid battery assessment.",
        ));
    }
    Ok(Json(battery::save(&pool, input).await?))
}

async fn start_guided(
    State(pool): State<PgPool>,
    Json(input): Json<CreateRun>,
) -> Result<Json<Progress>, ApiError> {
    if !input.context.valid() {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid daily battery context.",
        ));
    }
    Ok(Json(guided::start(&pool, input).await?))
}

async fn latest_guided(
    State(pool): State<PgPool>,
    Path(device): Path<Uuid>,
) -> Result<Json<Option<Progress>>, ApiError> {
    Ok(Json(guided::latest(&pool, device).await?))
}

async fn end_guided(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<Progress>, ApiError> {
    Ok(Json(guided::end(&pool, id).await?))
}
