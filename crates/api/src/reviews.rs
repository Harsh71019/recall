use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use recall_store::fsrs_models::{self, Calibration};
use recall_store::review_topics::{self, TopicPolicy, UpdatePolicy};
use recall_store::reviews::{
    self, Card, NewCard, OfflineDeck, RetentionCount, Review, ScheduledReview,
};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{ApiError, checked_text};

pub fn routes() -> Router<PgPool> {
    Router::new()
        .route("/api/v1/cards", post(add))
        .route("/api/v1/cards/import", post(import))
        .route("/api/v1/cards/due", get(due))
        .route("/api/v1/cards/offline", get(offline_deck))
        .route("/api/v1/retention", get(retention))
        .route("/api/v1/fsrs/calibration", get(calibration))
        .route("/api/v1/review-topics", get(topics).put(update_topic))
        .route("/api/v1/cards/{id}/reviews", post(rate))
}

async fn topics(State(pool): State<PgPool>) -> Result<Json<Vec<TopicPolicy>>, ApiError> {
    Ok(Json(review_topics::list(&pool).await?))
}

async fn update_topic(
    State(pool): State<PgPool>,
    Json(mut policy): Json<UpdatePolicy>,
) -> Result<Json<TopicPolicy>, ApiError> {
    policy.topic = checked_text(&policy.topic, 120)?;
    policy.family = policy
        .family
        .as_deref()
        .map(|family| checked_text(family, 120))
        .transpose()?;
    if policy.expected_revision < 0
        || policy
            .retention_percent
            .is_some_and(|target| !(70..=99).contains(&target))
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose a retention target from 70 to 99 percent.",
        ));
    }
    Ok(Json(review_topics::update(&pool, policy).await?))
}

async fn due(State(pool): State<PgPool>) -> Result<Json<Vec<Card>>, ApiError> {
    Ok(Json(reviews::due(&pool).await?))
}

async fn offline_deck(State(pool): State<PgPool>) -> Result<Json<OfflineDeck>, ApiError> {
    Ok(Json(reviews::offline_deck(&pool).await?))
}

async fn add(
    State(pool): State<PgPool>,
    Json(mut input): Json<NewCard>,
) -> Result<(StatusCode, Json<Uuid>), ApiError> {
    validate(&mut input)?;
    Ok((StatusCode::CREATED, Json(reviews::add(&pool, input).await?)))
}

async fn rate(
    State(pool): State<PgPool>,
    Path(id): Path<Uuid>,
    Json(input): Json<Review>,
) -> Result<Json<ScheduledReview>, ApiError> {
    if !(1..=4).contains(&input.grade)
        || input.revision < 0
        || input
            .offline
            .as_ref()
            .is_some_and(|offline| offline.topic_policy_revision < 0)
    {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Invalid review rating or revision.",
        ));
    }
    Ok(Json(reviews::rate(&pool, id, input).await?))
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct TopicRetention {
    #[serde(flatten)]
    count: RetentionCount,
    wilson_95: Option<[f64; 2]>,
}

fn wilson(count: &RetentionCount) -> Option<[f64; 2]> {
    if count.reviewed < 30 {
        return None;
    }
    let n = count.reviewed as f64;
    let p = count.recalled as f64 / n;
    let z = 1.959963984540054_f64;
    let denominator = 1.0 + z * z / n;
    let midpoint = (p + z * z / (2.0 * n)) / denominator;
    let radius = z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt() / denominator;
    Some([(midpoint - radius).max(0.0), (midpoint + radius).min(1.0)])
}

async fn retention(State(pool): State<PgPool>) -> Result<Json<Vec<TopicRetention>>, ApiError> {
    Ok(Json(
        reviews::retention(&pool)
            .await?
            .into_iter()
            .map(|count| TopicRetention {
                wilson_95: wilson(&count),
                count,
            })
            .collect(),
    ))
}

fn validate(input: &mut NewCard) -> Result<(), ApiError> {
    input.topic = checked_text(&input.topic, 120)?;
    input.front = checked_text(&input.front, 8000)?;
    input.back = checked_text(&input.back, 16000)?;
    if !matches!(input.kind.as_str(), "basic" | "cloze" | "free_recall") {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Choose a supported card type.",
        ));
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct MarkdownImport {
    topic: String,
    markdown: String,
}

async fn import(
    State(pool): State<PgPool>,
    Json(input): Json<MarkdownImport>,
) -> Result<(StatusCode, Json<usize>), ApiError> {
    let topic = checked_text(&input.topic, 120)?;
    let mut cards = Vec::new();
    for (index, block) in input
        .markdown
        .split("\n")
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .split("\n\n")
        .enumerate()
    {
        let block = block.trim();
        if block.is_empty() {
            continue;
        }
        let (kind, front, back) = if let Some((front, back)) = block
            .strip_prefix("Q:")
            .and_then(|text| text.split_once("\nA:"))
        {
            ("basic", front.to_owned(), back.to_owned())
        } else if let Some((before, rest)) = block.split_once("{{")
            && let Some((hidden, after)) = rest.split_once("}}")
            && !hidden.trim().is_empty()
            && !after.contains("{{")
        {
            (
                "cloze",
                format!("{before}[…]{after}"),
                block.replace("{{", "").replace("}}", ""),
            )
        } else {
            tracing::debug!(block = index + 1, "invalid Markdown card");
            return Err(ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Separate cards with blank lines and use Q:/A: or a single {{blank}} in each card.",
            ));
        };
        let mut card = NewCard {
            topic: topic.clone(),
            kind: kind.to_owned(),
            front,
            back,
            source_attempt_id: None,
        };
        validate(&mut card)?;
        cards.push(card);
        if cards.len() > 200 {
            return Err(ApiError(
                StatusCode::UNPROCESSABLE_ENTITY,
                "Import up to 200 cards per batch.",
            ));
        }
    }
    if cards.is_empty() {
        return Err(ApiError(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Add at least one Markdown card.",
        ));
    }
    Ok((
        StatusCode::CREATED,
        Json(reviews::import(&pool, cards).await?),
    ))
}

async fn calibration(State(pool): State<PgPool>) -> Result<Json<Calibration>, ApiError> {
    Ok(Json(fsrs_models::calibration_status(&pool).await?))
}
