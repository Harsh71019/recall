use axum::{
    Extension, Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::get,
};
use recall_store::analysis::{self, Cohort, Series};
use sqlx::PgPool;
use uuid::Uuid;

use crate::ApiError;

pub fn routes(study_zone: chrono_tz::Tz) -> Router<PgPool> {
    Router::new()
        .route("/api/v1/analysis", get(cohorts))
        .route(
            "/api/v1/analysis/{protocol}/{device}/{hz}/{metric}",
            get(series),
        )
        .layer(Extension(study_zone))
}

async fn cohorts(State(pool): State<PgPool>) -> Result<Json<Vec<Cohort>>, ApiError> {
    Ok(Json(analysis::cohorts(&pool).await?))
}

async fn series(
    State(pool): State<PgPool>,
    Extension(study_zone): Extension<chrono_tz::Tz>,
    Path((protocol, device, hz, metric)): Path<(String, Uuid, i32, String)>,
) -> Result<Json<Series>, ApiError> {
    if !(1..=1000).contains(&hz) {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid refresh-rate tier.",
        ));
    }
    let input = analysis::inputs(&pool, &protocol, device, hz, &metric, study_zone.name()).await?;
    let today = chrono::Utc::now().with_timezone(&study_zone).date_naive();
    let result = tokio::task::spawn_blocking(move || input.analyze(today))
        .await
        .map_err(|error| {
            tracing::error!(%error,"practice analysis failed");
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not compute the analysis.",
            )
        })?;
    Ok(Json(result))
}
