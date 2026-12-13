use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post, put},
};
use chrono::{Duration, Utc};
use chrono_tz::Tz;
use recall_store::experiments::{self, Design, Detail, Experiment, Metric, Outcome, Protocol};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{ApiError, checked_text};

/// Longest registered schedule: 16 pairs of two 14-day phases.
const MAX_PHASE_DAYS: i32 = 14;
/// How far ahead a schedule may start, so a design is registered close to its first session.
const MAX_START_DELAY_DAYS: i64 = 60;

pub fn routes(zone: Tz) -> Router<PgPool> {
    Router::new()
        .route("/api/v1/experiments", get(list).post(create))
        .route("/api/v1/experiments/{id}", get(detail))
        .route("/api/v1/experiments/{id}/advance", post(advance))
        .route(
            "/api/v1/experiments/{id}/sessions/{seq}/task",
            put(lock_task),
        )
        .route(
            "/api/v1/experiments/{id}/sessions/{seq}/outcome",
            put(record),
        )
        .layer(Extension(zone))
}

fn invalid(message: &'static str) -> ApiError {
    ApiError(StatusCode::UNPROCESSABLE_ENTITY, message)
}

async fn list(State(pool): State<PgPool>) -> Result<Json<Vec<Experiment>>, ApiError> {
    Ok(Json(experiments::list(&pool).await?))
}

fn checked_protocol(protocol: &mut Protocol, zone: Tz) -> Result<(), ApiError> {
    let today = Utc::now().with_timezone(&zone).date_naive();
    if protocol.start_day < today {
        return Err(invalid(
            "Choose a start day from today onward so the design is fixed before the first session.",
        ));
    }
    if protocol.start_day > today + Duration::days(MAX_START_DELAY_DAYS) {
        return Err(invalid("Choose a start day within the next 60 days."));
    }
    if !(1..=MAX_PHASE_DAYS).contains(&protocol.phase_days) {
        return Err(invalid("Choose a phase length from 1 to 14 days."));
    }
    if !(0..protocol.phase_days).contains(&protocol.washout_days) {
        return Err(invalid(
            "Washout must leave at least one analyzed day in each phase.",
        ));
    }
    for condition in [&mut protocol.condition_a, &mut protocol.condition_b] {
        condition.label = checked_text(&condition.label, 80)?;
        condition.instructions = checked_text(&condition.instructions, 1000)?;
    }
    if protocol
        .condition_a
        .label
        .eq_ignore_ascii_case(&protocol.condition_b.label)
    {
        return Err(invalid("Give the two conditions different names."));
    }
    protocol.task_plan = checked_text(&protocol.task_plan, 2000)?;
    if let Metric::Numeric { label, unit } = &mut protocol.metric {
        *label = checked_text(label, 80)?;
        *unit = checked_text(unit, 24)?;
    }
    Ok(())
}

async fn create(
    State(pool): State<PgPool>,
    Extension(zone): Extension<Tz>,
    Json(mut input): Json<Design>,
) -> Result<(StatusCode, Json<Detail>), ApiError> {
    input.title = checked_text(&input.title, 160)?;
    input.completion_rule = checked_text(&input.completion_rule, 2000)?;
    if !(2..=16).contains(&input.pair_count) {
        return Err(invalid("Choose between 2 and 16 pairs."));
    }
    if let Some(protocol) = &mut input.protocol {
        checked_protocol(protocol, zone)?;
    }
    Ok((
        StatusCode::CREATED,
        Json(experiments::create(&pool, input, zone.name()).await?),
    ))
}

async fn detail(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<Detail>, ApiError> {
    Ok(Json(experiments::detail(&pool, id).await?))
}

async fn advance(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<Json<Detail>, ApiError> {
    Ok(Json(experiments::advance(&pool, id).await?))
}

#[derive(Deserialize)]
struct Task {
    task: String,
}

async fn lock_task(
    State(pool): State<PgPool>,
    Path((id, seq)): Path<(Uuid, i32)>,
    Json(input): Json<Task>,
) -> Result<Json<Detail>, ApiError> {
    Ok(Json(
        experiments::lock_task(&pool, id, seq, checked_text(&input.task, 500)?).await?,
    ))
}

fn checked_outcome(input: &Outcome) -> Result<(), ApiError> {
    match (input.outcome.as_str(), input.value) {
        ("complete" | "incomplete" | "skipped", None) => {}
        ("measured", Some(value)) if value.is_finite() && value.abs() <= 1e9 => {}
        ("measured", _) => return Err(invalid("Enter a finite measured value.")),
        _ => return Err(invalid("Choose a session outcome.")),
    }
    match input.resumption_seconds {
        Some(_) if input.outcome == "skipped" => {
            Err(invalid("A skipped session has no resumption time."))
        }
        Some(seconds) if !(0..=86_400).contains(&seconds) => Err(invalid(
            "Resumption time must be between 0 seconds and 24 hours.",
        )),
        _ => Ok(()),
    }
}

async fn record(
    State(pool): State<PgPool>,
    Path((id, seq)): Path<(Uuid, i32)>,
    Json(input): Json<Outcome>,
) -> Result<Json<Detail>, ApiError> {
    checked_outcome(&input)?;
    Ok(Json(experiments::record(&pool, id, seq, input).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(kind: &str, value: Option<f64>, resumption: Option<i32>) -> Outcome {
        Outcome {
            outcome: kind.into(),
            value,
            resumption_seconds: resumption,
        }
    }

    #[test]
    fn outcomes_match_their_values() {
        assert!(checked_outcome(&outcome("complete", None, Some(30))).is_ok());
        assert!(checked_outcome(&outcome("measured", Some(4.5), None)).is_ok());
        assert!(checked_outcome(&outcome("measured", None, None)).is_err());
        assert!(checked_outcome(&outcome("measured", Some(f64::NAN), None)).is_err());
        assert!(checked_outcome(&outcome("complete", Some(1.0), None)).is_err());
        assert!(checked_outcome(&outcome("skipped", None, Some(5))).is_err());
        assert!(checked_outcome(&outcome("complete", None, Some(-1))).is_err());
        assert!(checked_outcome(&outcome("other", None, None)).is_err());
    }
}
