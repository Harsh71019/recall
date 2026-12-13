mod agent;
mod analysis;
mod automation;
mod hud;
mod integrations;
mod routines;

mod attention;
mod auth;
mod experiments;
mod health;
mod health_import;
mod images;
mod imports;
mod weekly;

mod reviews;
mod study;

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use recall_store::{Attempt, Change, Journal, StoreError};
use serde::Deserialize;
use sqlx::{PgPool, postgres::PgPoolOptions};
use uuid::Uuid;

struct ApiError(StatusCode, &'static str);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Conflict => Self(
                StatusCode::CONFLICT,
                "The current practice state has changed. Reload and try again.",
            ),
            StoreError::Missing => Self(StatusCode::NOT_FOUND, "Record not found."),
            StoreError::Scheduler(error) => {
                tracing::error!(%error, "scheduler operation failed");
                Self(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Could not schedule the review.",
                )
            }
            StoreError::Database(error) => {
                tracing::error!(%error, "database operation failed");
                Self(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Could not access the practice journal.",
                )
            }
        }
    }
}

type JournalResult = Result<Json<Journal>, ApiError>;

#[derive(Deserialize)]
struct GoalInput {
    goal: String,
}

#[derive(Deserialize)]
struct BlockInput {
    task: String,
    minutes: i32,
}

fn checked_text(text: &str, maximum: usize) -> Result<String, ApiError> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.contains('\0') || trimmed.chars().count() > maximum {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Text is empty or exceeds the allowed length.",
        ));
    }
    Ok(trimmed.to_owned())
}

async fn journal(State(pool): State<PgPool>) -> JournalResult {
    Ok(Json(recall_store::journal(&pool).await?))
}

async fn set_goal(State(pool): State<PgPool>, Json(input): Json<GoalInput>) -> JournalResult {
    let goal = checked_text(&input.goal, 220)?;
    Ok(Json(recall_store::change(&pool, Change::Goal(goal)).await?))
}

async fn start(State(pool): State<PgPool>, Json(input): Json<BlockInput>) -> JournalResult {
    let task = checked_text(&input.task, 240)?;
    if !(1..=120).contains(&input.minutes) {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose a duration from 1 to 120 minutes.",
        ));
    }
    Ok(Json(
        recall_store::change(
            &pool,
            Change::Start {
                task,
                minutes: input.minutes,
            },
        )
        .await?,
    ))
}

async fn finish(State(pool): State<PgPool>, Path(id): Path<Uuid>) -> JournalResult {
    Ok(Json(recall_store::change(&pool, Change::Finish(id)).await?))
}

async fn record(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
    Json(mut input): Json<Attempt>,
) -> JournalResult {
    input.answer = checked_text(&input.answer, 32_000)?;
    input.refocus = input.refocus.trim().to_owned();
    if input
        .confidence
        .is_some_and(|confidence| !(0..=100).contains(&confidence))
        || input.refocus.chars().count() > 4_000
        || input.refocus.contains('\0')
        || !matches!(input.kind.as_str(), "Practice" | "Baseline" | "Fresh task")
        || !matches!(
            input.assistance.as_str(),
            "Unaided" | "Used a hint" | "Checked a reference"
        )
        || !matches!(
            input.outcome.as_str(),
            "Completed" | "Partial" | "Unfinished"
        )
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Check the attempt fields and try again.",
        ));
    }
    Ok(Json(
        recall_store::change(&pool, Change::Record(id, input)).await?,
    ))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();
    let database_url = std::env::var("DATABASE_URL")?;
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;
    sqlx::migrate!("../../migrations").run(&pool).await?;
    let auth = auth::Auth::from_env(pool.clone())?;
    let zone = std::env::var("RECALL_HUD_TIME_ZONE")
        .unwrap_or_else(|_| "Asia/Kolkata".to_owned())
        .parse::<chrono_tz::Tz>()
        .map_err(|_| "RECALL_HUD_TIME_ZONE must be an IANA time zone")?;
    let study_zone = std::env::var("RECALL_ANALYSIS_TIME_ZONE")
        .map_or(Ok(zone), |value| value.parse::<chrono_tz::Tz>())
        .map_err(|_| "RECALL_ANALYSIS_TIME_ZONE must be an IANA time zone")?;
    let private = Router::new()
        .route("/api/v1/journal", get(journal))
        .route("/api/v1/goals/current", put(set_goal))
        .route("/api/v1/blocks", post(start))
        .route("/api/v1/blocks/{id}/finish", put(finish))
        .route("/api/v1/blocks/{id}/attempt", put(record))
        .merge(reviews::routes())
        .merge(attention::routes())
        .merge(study::routes())
        .merge(experiments::routes(study_zone))
        .merge(health::browser_routes())
        .merge(hud::owner_routes(zone))
        .merge(integrations::routes(
            "/api/v1/integrations/apple-health/tokens",
            "/api/v1/integrations/apple-health/tokens/{id}",
            recall_store::integrations::Scope::AppleHealth,
        ))
        .merge(integrations::routes(
            "/api/v1/integrations/hud/tokens",
            "/api/v1/integrations/hud/tokens/{id}",
            recall_store::integrations::Scope::Hud,
        ))
        .merge(integrations::routes(
            "/api/v1/integrations/study-agent/tokens",
            "/api/v1/integrations/study-agent/tokens/{id}",
            recall_store::integrations::Scope::StudyAgent,
        ))
        .merge(analysis::routes(study_zone))
        .merge(weekly::routes(study_zone))
        .merge(imports::routes(study_zone))
        .merge(images::routes())
        .merge(automation::routes())
        .merge(routines::routes())
        .with_state(pool.clone())
        .route_layer(axum::middleware::from_fn_with_state(
            auth.clone(),
            auth::protect,
        ));
    let app = Router::new()
        .route("/api/v1/health", get(|| async { StatusCode::NO_CONTENT }))
        .merge(auth.browser_routes())
        .merge(private)
        .merge(health::ingest_routes().with_state(pool.clone()))
        .merge(hud::integration_routes(zone).with_state(pool.clone()))
        .merge(agent::routes().with_state(pool));
    let port = std::env::var("RECALL_API_PORT")
        .unwrap_or_else(|_| "8080".to_owned())
        .parse::<u16>()?;
    // Loopback by default; containers set RECALL_API_BIND=0.0.0.0 behind the web proxy.
    let bind = std::env::var("RECALL_API_BIND")
        .unwrap_or_else(|_| "127.0.0.1".to_owned())
        .parse::<std::net::IpAddr>()?;
    let listener = tokio::net::TcpListener::bind((bind, port)).await?;
    tracing::info!(address = %listener.local_addr()?, "Recall API listening");
    axum::serve(listener, app).await?;
    Ok(())
}
