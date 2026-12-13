use axum::{
    Extension, Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, Query, State},
    http::StatusCode,
    routing::post,
};
use chrono::{Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use recall_store::imports::{self, AnkiSummary, DsaImport, DsaSummary};
use serde::Deserialize;
use sqlx::PgPool;

use crate::{ApiError, checked_text};

/// Packages can carry media, which is not imported but still uploaded.
const MAX_PACKAGE_BYTES: usize = 200 * 1024 * 1024;
const MAX_SOLVES: usize = 5000;

pub fn routes(zone: Tz) -> Router<PgPool> {
    Router::new()
        .route(
            "/api/v1/imports/anki",
            post(anki).layer(DefaultBodyLimit::max(MAX_PACKAGE_BYTES)),
        )
        .route("/api/v1/imports/dsa", post(dsa))
        .layer(Extension(zone))
}

fn invalid(message: &'static str) -> ApiError {
    ApiError(StatusCode::UNPROCESSABLE_ENTITY, message)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AnkiOptions {
    #[serde(default)]
    include_suspended: bool,
}

async fn anki(
    State(pool): State<PgPool>,
    Query(options): Query<AnkiOptions>,
    body: Bytes,
) -> Result<(StatusCode, Json<AnkiSummary>), ApiError> {
    let package = tokio::task::spawn_blocking(move || recall_import::read_apkg(&body))
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "The import stopped unexpectedly.",
            )
        })?
        .map_err(|error| match error {
            recall_import::Error::NotAnkiPackage => {
                invalid("This file is not an Anki package (.apkg).")
            }
            recall_import::Error::UnsupportedCollection(detail) => {
                tracing::warn!(%detail, "unreadable Anki collection");
                invalid("The Anki collection in this package could not be read.")
            }
        })?;
    if package.cards.is_empty() {
        return Err(invalid("The package has no cards that can be imported."));
    }
    let summary = imports::anki(
        &pool,
        package.cards,
        package.empty,
        options.include_suspended,
    )
    .await?;
    Ok((StatusCode::CREATED, Json(summary)))
}

async fn dsa(
    State(pool): State<PgPool>,
    Extension(zone): Extension<Tz>,
    Json(mut input): Json<DsaImport>,
) -> Result<(StatusCode, Json<DsaSummary>), ApiError> {
    input.source = checked_text(&input.source, 240)?;
    if input.solves.is_empty() || input.solves.len() > MAX_SOLVES {
        return Err(invalid(
            "Import between 1 and 5,000 solved problems at a time.",
        ));
    }
    let latest = Utc::now().with_timezone(&zone).date_naive() + Duration::days(1);
    let earliest = NaiveDate::from_ymd_opt(2000, 1, 1).expect("valid date");
    for solve in &mut input.solves {
        solve.problem = checked_text(&solve.problem, 240)?;
        if let Some(url) = &solve.url {
            let url = url.trim();
            if url.chars().count() > 500
                || !(url.starts_with("https://") || url.starts_with("http://"))
            {
                return Err(invalid(
                    "Problem links must be http or https addresses up to 500 characters.",
                ));
            }
            solve.url = Some(url.to_owned());
        }
        if !(earliest..=latest).contains(&solve.day) {
            return Err(invalid("Solve dates must be between 2000 and today."));
        }
    }
    Ok((
        StatusCode::CREATED,
        Json(imports::dsa(&pool, input, zone.name()).await?),
    ))
}
