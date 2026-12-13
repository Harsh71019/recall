use axum::{
    Extension, Json, Router,
    extract::{Query, State},
    routing::get,
};
use chrono::{NaiveDate, Utc};
use chrono_tz::Tz;
use recall_store::weekly::{self, Report};
use serde::Deserialize;
use sqlx::PgPool;

use crate::ApiError;

pub fn routes(zone: Tz) -> Router<PgPool> {
    Router::new()
        .route("/api/v1/reports/weekly", get(report))
        .layer(Extension(zone))
}

#[derive(Deserialize)]
struct Week {
    day: Option<NaiveDate>,
}

async fn report(
    State(pool): State<PgPool>,
    Extension(zone): Extension<Tz>,
    Query(week): Query<Week>,
) -> Result<Json<Report>, ApiError> {
    let day = week
        .day
        .unwrap_or_else(|| Utc::now().with_timezone(&zone).date_naive());
    Ok(Json(weekly::report(&pool, day, zone.name()).await?))
}
