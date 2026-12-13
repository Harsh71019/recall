//! Study-question drafting and grading for an external agent, such as a scheduled
//! Claude task, in place of the Ollama worker. The agent claims a job, receives the
//! same instructions and input the worker sends to Ollama, and posts its JSON answer
//! back with the lease. The server applies the same checks as for Ollama output:
//! drafts must quote the passage and grades must quote the answer. Unlike the
//! worker, an agent can correct itself: an answer that fails the checks is refused
//! with the reason and the lease stays held until it expires.

use axum::{
    Json, Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use recall_store::{
    card_drafts::{self, CARD_INSTRUCTIONS},
    integrations::{self, Scope},
    study_grading::{self, CriterionFeedback, GRADER_VERSION, GRADING_INSTRUCTIONS},
    study_questions::{self, DRAFT_INSTRUCTIONS, Draft, PROMPT_VERSION},
};
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::{ApiError, integrations::bearer_hash};

/// Long enough for an agent to read the material and answer in one turn.
const LEASE_MINUTES: i32 = 15;
/// Questions already checked for a source are reused without the agent; skip past them.
const MAX_REUSED_PER_CLAIM: usize = 20;

pub fn routes() -> Router<PgPool> {
    Router::new()
        .route("/api/v1/agent/study/status", axum::routing::get(status))
        .route("/api/v1/agent/study/drafts/claim", post(claim_draft))
        .route("/api/v1/agent/study/drafts/{job}", post(submit_draft))
        .route(
            "/api/v1/agent/study/drafts/{job}/release",
            post(release_draft),
        )
        .route("/api/v1/agent/study/cards/claim", post(claim_cards))
        .route("/api/v1/agent/study/cards/{job}", post(submit_cards))
        .route(
            "/api/v1/agent/study/cards/{job}/release",
            post(release_cards),
        )
        .route("/api/v1/agent/study/grades/claim", post(claim_grade))
        .route("/api/v1/agent/study/grades/{job}", post(submit_grade))
        .route(
            "/api/v1/agent/study/grades/{job}/release",
            post(release_grade),
        )
}

async fn authorize(pool: &PgPool, headers: &HeaderMap) -> Result<(), ApiError> {
    let unauthorized = || {
        ApiError(
            StatusCode::UNAUTHORIZED,
            "A valid study agent token is required.",
        )
    };
    let token = bearer_hash(headers).ok_or_else(unauthorized)?;
    if integrations::use_token(pool, Scope::StudyAgent, &token).await? {
        Ok(())
    } else {
        Err(unauthorized())
    }
}

fn lease_lost() -> ApiError {
    ApiError(
        StatusCode::CONFLICT,
        "This lease has expired or the job was finished elsewhere. Claim a new job.",
    )
}

fn checked_model(model: &str) -> Result<String, ApiError> {
    let model = model.trim();
    if model.is_empty() || model.chars().count() > 120 || model.contains('\0') {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Name the model in 1 to 120 characters.",
        ));
    }
    Ok(model.to_owned())
}

async fn status(State(pool): State<PgPool>, headers: HeaderMap) -> Result<Response, ApiError> {
    authorize(&pool, &headers).await?;
    let waiting = |table: &str| {
        format!(
            "(SELECT count(*) FROM {table}
              WHERE (status='queued' AND next_attempt_at<=now()) OR (status='running' AND lease_until<=now()))"
        )
    };
    let (drafts, grades, cards): (i64, i64, i64) = sqlx::query_as(&format!(
        "SELECT {}, {}, {}",
        waiting("study_preparation"),
        waiting("study_grade"),
        waiting("card_preparation")
    ))
    .fetch_one(&pool)
    .await
    .map_err(recall_store::StoreError::from)?;
    Ok(
        Json(json!({ "draftsWaiting": drafts, "gradesWaiting": grades, "cardsWaiting": cards }))
            .into_response(),
    )
}

async fn claim_draft(State(pool): State<PgPool>, headers: HeaderMap) -> Result<Response, ApiError> {
    authorize(&pool, &headers).await?;
    for _ in 0..MAX_REUSED_PER_CLAIM {
        let Some(job) = study_questions::claim_for(&pool, LEASE_MINUTES).await? else {
            break;
        };
        if study_questions::reuse_checked(&pool, &job).await? {
            continue;
        }
        return Ok(Json(json!({
            "jobId": job.session_id,
            "leaseId": job.lease_id,
            "leaseMinutes": LEASE_MINUTES,
            "instructions": DRAFT_INSTRUCTIONS,
            "input": job,
            "submit": {
                "path": format!("/api/v1/agent/study/drafts/{}", job.session_id),
                "body": { "leaseId": job.lease_id, "model": "<model name>", "questions": "<the questions array from your JSON answer>" },
            },
        }))
        .into_response());
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DraftResult {
    lease_id: Uuid,
    model: String,
    questions: Vec<Draft>,
}

async fn submit_draft(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(job): Path<Uuid>,
    Json(result): Json<DraftResult>,
) -> Result<Json<serde_json::Value>, ApiError> {
    authorize(&pool, &headers).await?;
    let model = checked_model(&result.model)?;
    if result.questions.len() > 10 {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Return at most 10 questions.",
        ));
    }
    let job = study_questions::leased(&pool, job, result.lease_id)
        .await?
        .ok_or_else(lease_lost)?;
    if !result.questions.is_empty() && !study_questions::drafts_valid(&job, &result.questions) {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Return exactly one recall and one application question. Each sourceAnchor must be a verbatim passage quote of at least 12 characters, with 1 to 5 criteria, and the prompt must not contain the answer key. Send an empty questions array if the material is insufficient.",
        ));
    }
    let status =
        study_questions::complete(&pool, &job, &model, PROMPT_VERSION, result.questions).await?;
    if status == "lease-lost" {
        return Err(lease_lost());
    }
    // `review`: waiting for the owner's check. `revision`: the material was
    // insufficient (an empty array) or a prompt duplicated an existing question.
    Ok(Json(json!({ "status": status })))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Release {
    lease_id: Uuid,
}

async fn release_draft(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(job): Path<Uuid>,
    Json(release): Json<Release>,
) -> Result<StatusCode, ApiError> {
    authorize(&pool, &headers).await?;
    let job = study_questions::leased(&pool, job, release.lease_id)
        .await?
        .ok_or_else(lease_lost)?;
    study_questions::retry(&pool, &job).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn claim_grade(State(pool): State<PgPool>, headers: HeaderMap) -> Result<Response, ApiError> {
    authorize(&pool, &headers).await?;
    let Some(job) = study_grading::claim_for(&pool, LEASE_MINUTES).await? else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    Ok(Json(json!({
        "jobId": job.question_id(),
        "leaseId": job.lease_id(),
        "leaseMinutes": LEASE_MINUTES,
        "instructions": GRADING_INSTRUCTIONS,
        "input": job.input,
        "submit": {
            "path": format!("/api/v1/agent/study/grades/{}", job.question_id()),
            "body": { "leaseId": job.lease_id(), "model": "<model name>", "verdicts": "<the verdicts array from your JSON answer>" },
        },
    }))
    .into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GradeResult {
    lease_id: Uuid,
    model: String,
    verdicts: Vec<CriterionFeedback>,
}

async fn submit_grade(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(job): Path<Uuid>,
    Json(result): Json<GradeResult>,
) -> Result<Json<serde_json::Value>, ApiError> {
    authorize(&pool, &headers).await?;
    let model = checked_model(&result.model)?;
    let job = study_grading::leased(&pool, job, result.lease_id)
        .await?
        .ok_or_else(lease_lost)?;
    let verdicts = study_grading::validate_feedback(&job.input, result.verdicts).ok_or(ApiError(
        StatusCode::UNPROCESSABLE_ENTITY,
        "Give one verdict per criterion, in order. Quotes must be verbatim substrings of the answer of at most 300 characters, explanations 1 to 500 characters, and met or contradicted verdicts need a quote.",
    ))?;
    let status =
        study_grading::complete(&pool, &job, &model, GRADER_VERSION, Some(verdicts)).await?;
    if status == "lease-lost" {
        return Err(lease_lost());
    }
    // `provisional`: shown to the owner, who can confirm or correct it.
    Ok(Json(json!({ "status": status })))
}

async fn release_grade(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(job): Path<Uuid>,
    Json(release): Json<Release>,
) -> Result<StatusCode, ApiError> {
    authorize(&pool, &headers).await?;
    let job = study_grading::leased(&pool, job, release.lease_id)
        .await?
        .ok_or_else(lease_lost)?;
    study_grading::retry(&pool, &job).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn claim_cards(State(pool): State<PgPool>, headers: HeaderMap) -> Result<Response, ApiError> {
    authorize(&pool, &headers).await?;
    let Some(job) = card_drafts::claim_for(&pool, LEASE_MINUTES).await? else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    Ok(Json(json!({
        "jobId": job.passage_hash,
        "leaseId": job.lease_id,
        "leaseMinutes": LEASE_MINUTES,
        "instructions": CARD_INSTRUCTIONS,
        "input": job,
        "submit": {
            "path": format!("/api/v1/agent/study/cards/{}", job.passage_hash),
            "body": { "leaseId": job.lease_id, "model": "<model name>", "cards": "<the cards array from your JSON answer>" },
        },
    }))
    .into_response())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CardResult {
    lease_id: Uuid,
    model: String,
    cards: Vec<card_drafts::Draft>,
}

fn job_key(job: &str) -> Result<&str, ApiError> {
    if job.len() == 32 && job.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(job)
    } else {
        Err(ApiError(StatusCode::NOT_FOUND, "Record not found."))
    }
}

async fn submit_cards(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(job): Path<String>,
    Json(result): Json<CardResult>,
) -> Result<Response, ApiError> {
    authorize(&pool, &headers).await?;
    let model = checked_model(&result.model)?;
    let job = card_drafts::leased(&pool, job_key(&job)?, result.lease_id)
        .await?
        .ok_or_else(lease_lost)?;
    if let Some(problem) = card_drafts::problem(&job, &result.cards) {
        // The lease stays held so the agent can correct the cards and resubmit.
        return Ok((StatusCode::UNPROCESSABLE_ENTITY, problem).into_response());
    }
    let saved = card_drafts::complete(&pool, &job, &model, result.cards)
        .await?
        .ok_or_else(lease_lost)?;
    Ok(Json(json!({ "status": "saved", "cards": saved })).into_response())
}

async fn release_cards(
    State(pool): State<PgPool>,
    headers: HeaderMap,
    Path(job): Path<String>,
    Json(release): Json<Release>,
) -> Result<StatusCode, ApiError> {
    authorize(&pool, &headers).await?;
    let job = card_drafts::leased(&pool, job_key(&job)?, release.lease_id)
        .await?
        .ok_or_else(lease_lost)?;
    card_drafts::retry(&pool, &job).await?;
    Ok(StatusCode::NO_CONTENT)
}
