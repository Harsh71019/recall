use axum::{
    Json, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post, put},
};
use recall_store::study::{self, Entry, StudySession};
use recall_store::study_grading::{self, Resolution};
use recall_store::study_questions::{self, Material};
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{ApiError, checked_text};

pub fn routes() -> Router<PgPool> {
    Router::new()
        .route("/api/v1/study", get(recent).post(record))
        .route(
            "/api/v1/study/{id}/preparation",
            get(preparation).post(attach),
        )
        .route(
            "/api/v1/study/{id}/preparation/review",
            get(preview).put(check),
        )
        .route("/api/v1/study/{id}/preparation/revise", post(revise))
        .route("/api/v1/study/{id}/questions/{question}/open", put(open))
        .route(
            "/api/v1/study/{id}/questions/{question}/answer",
            put(answer),
        )
        .route(
            "/api/v1/study/{id}/questions/{question}/dispute",
            put(dispute),
        )
        .route(
            "/api/v1/study/{id}/questions/{question}/regrade",
            post(regrade),
        )
        .route(
            "/api/v1/study/{id}/questions/{question}/resolution",
            put(resolve),
        )
        .route("/api/v1/study/grade-summary", get(grade_summary))
}

async fn recent(State(pool): State<PgPool>) -> Result<Json<Vec<StudySession>>, ApiError> {
    Ok(Json(study::recent(&pool).await?))
}

async fn record(
    State(pool): State<PgPool>,
    Json(mut input): Json<Entry>,
) -> Result<StatusCode, ApiError> {
    input.source = checked_text(&input.source, 240)?;
    input.locator = input.locator.trim().to_owned();
    input.first_attempt = input.first_attempt.trim().to_owned();
    if input.locator.chars().count() > 500
        || input.first_attempt.chars().count() > 8000
        || input.locator.contains('\0')
        || input.first_attempt.contains('\0')
        || input
            .minutes
            .is_some_and(|minutes| !(1..=1440).contains(&minutes))
        || !matches!(
            input.kind.as_str(),
            "reading" | "course" | "building" | "problem"
        )
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid study session.",
        ));
    }
    input.material = input.material.map(validate_material).transpose()?;
    study::record(&pool, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn validate_material(mut material: Material) -> Result<Material, ApiError> {
    material.passage = checked_text(&material.passage, 12000)?;
    if !matches!(
        material.provenance.as_str(),
        "sourceExcerpt" | "learnerNotes"
    ) {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose an excerpt or learner notes.",
        ));
    }
    Ok(material)
}

async fn preparation(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(study_questions::preparation(&pool, id, false).await?),
    ))
}

async fn preview(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
) -> Result<impl IntoResponse, ApiError> {
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(study_questions::preparation(&pool, id, true).await?),
    ))
}

async fn attach(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
    Json(material): Json<Material>,
) -> Result<StatusCode, ApiError> {
    let material = validate_material(material)?;
    let mut tx = pool.begin().await.map_err(recall_store::StoreError::from)?;
    study_questions::attach_in(&mut tx, id, material).await?;
    tx.commit().await.map_err(recall_store::StoreError::from)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Check {
    accepted: bool,
}

async fn check(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
    Json(input): Json<Check>,
) -> Result<StatusCode, ApiError> {
    study_questions::check(&pool, id, input.accepted).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn revise(State(pool): State<PgPool>, Path(id): Path<Uuid>) -> Result<StatusCode, ApiError> {
    study_questions::revise(&pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Open {
    prior_exposure: bool,
}

async fn open(
    State(pool): State<PgPool>,
    Path((id, question)): Path<(Uuid, Uuid)>,
    Json(input): Json<Open>,
) -> Result<StatusCode, ApiError> {
    study_questions::open_application(&pool, id, question, input.prior_exposure).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Answer {
    answer: String,
}

async fn answer(
    State(pool): State<PgPool>,
    Path((id, question)): Path<(Uuid, Uuid)>,
    Json(input): Json<Answer>,
) -> Result<StatusCode, ApiError> {
    let answer = checked_text(&input.answer, 8000)?;
    study_questions::submit(&pool, id, question, &answer).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn dispute(
    State(pool): State<PgPool>,
    Path((id, question)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, ApiError> {
    study_grading::dispute(&pool, id, question).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Regrade {
    revision: i32,
}

async fn regrade(
    State(pool): State<PgPool>,
    Path((id, question)): Path<(Uuid, Uuid)>,
    Json(input): Json<Regrade>,
) -> Result<StatusCode, ApiError> {
    if !(1..i32::MAX).contains(&input.revision) {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid grade revision.",
        ));
    }
    study_grading::regrade(&pool, id, question, input.revision).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn resolve(
    State(pool): State<PgPool>,
    Path((id, question)): Path<(Uuid, Uuid)>,
    Json(mut input): Json<Resolution>,
) -> Result<StatusCode, ApiError> {
    input.reason = input.reason.trim().to_owned();
    if input.reason.chars().count() > 1500
        || input.reason.contains('\0')
        || !(0..i32::MAX).contains(&input.expected_revision)
        || input.grade_revision < 1
        || !(1..=5).contains(&input.verdicts.len())
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid owner review.",
        ));
    }
    study_grading::resolve(&pool, id, question, input).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn grade_summary(State(pool): State<PgPool>) -> Result<impl IntoResponse, ApiError> {
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(study_grading::summary(&pool).await?),
    ))
}
