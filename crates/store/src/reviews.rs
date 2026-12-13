use std::collections::BTreeMap;

use recall_scheduler::{DEFAULT_RETENTION_PERCENT, Grade, MemoryState};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{StoreError, fsrs_models, now_ms, review_topics};

const DAY_MS: i64 = 86_400_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewCard {
    pub topic: String,
    pub kind: String,
    pub front: String,
    pub back: String,
    pub source_attempt_id: Option<Uuid>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    id: Uuid,
    topic: String,
    kind: String,
    front: String,
    back: String,
    due_at: i64,
    revision: i32,
    last_review_at: Option<i64>,
    stability: Option<f32>,
    difficulty: Option<f32>,
    retention_percent: i16,
    topic_policy_revision: i32,
    interleave_family: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    image_id: Option<Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    occlusion: Option<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pub client_id: Uuid,
    pub revision: i32,
    pub grade: i16,
    pub offline: Option<OfflineReview>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineReview {
    pub reviewed_at: i64,
    pub params_id: String,
    #[serde(default)]
    pub topic_policy_revision: i32,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledReview {
    item_id: Uuid,
    revision: i32,
    grade: i16,
    due_at: i64,
    reviewed_at: i64,
    params_id: String,
    retention_percent: i16,
    topic_policy_revision: i32,
}

#[derive(sqlx::FromRow)]
struct State {
    topic: String,
    due_at: i64,
    last_review_at: Option<i64>,
    stability: Option<f32>,
    difficulty: Option<f32>,
    revision: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflineDeck {
    cards: Vec<Card>,
    server_now: i64,
    params_id: String,
    weights: Option<Vec<f32>>,
    truncated: bool,
    family_last_topics: BTreeMap<String, String>,
}

pub async fn due(pool: &PgPool) -> Result<Vec<Card>, StoreError> {
    let (cards, last_topics, _) = queue_snapshot(pool, now_ms(), 100).await?;
    Ok(interleave(cards, &last_topics))
}

pub async fn offline_deck(pool: &PgPool) -> Result<OfflineDeck, StoreError> {
    let server_now = now_ms();
    let (mut cards, family_last_topics, model) =
        queue_snapshot(pool, server_now + 30 * DAY_MS, 1001).await?;
    let truncated = cards.len() > 1000;
    cards.truncate(1000);
    Ok(OfflineDeck {
        cards,
        server_now,
        params_id: model.id,
        weights: model.weights,
        truncated,
        family_last_topics,
    })
}

async fn queue_snapshot(
    pool: &PgPool,
    cutoff: i64,
    limit: i64,
) -> Result<(Vec<Card>, BTreeMap<String, String>, fsrs_models::Model), StoreError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let cards = cards_by_date(&mut tx, cutoff, limit).await?;
    let last_topics = review_topics::last_topics(&mut tx).await?;
    let model = fsrs_models::active(&mut tx).await?;
    tx.commit().await?;
    Ok((cards, last_topics, model))
}

async fn cards_by_date(
    connection: &mut PgConnection,
    cutoff: i64,
    limit: i64,
) -> Result<Vec<Card>, StoreError> {
    Ok(sqlx::query_as(
        "SELECT i.id, i.topic, i.kind, i.front, i.back, s.due_at, s.revision,
                s.last_review_at, s.stability, s.difficulty,
                coalesce(p.retention_percent,$3) AS retention_percent,
                coalesce(p.revision,0) AS topic_policy_revision,
                CASE WHEN p.interleave THEN p.family END AS interleave_family,
                i.image_id, i.occlusion
         FROM card_state s JOIN review_item i ON i.id = s.item_id
         LEFT JOIN review_topic_current p ON p.topic=i.topic
         WHERE s.due_at <= $1 ORDER BY s.due_at, i.id LIMIT $2",
    )
    .bind(cutoff)
    .bind(limit)
    .bind(DEFAULT_RETENTION_PERCENT)
    .fetch_all(connection)
    .await?)
}

fn interleave(cards: Vec<Card>, last_topics: &BTreeMap<String, String>) -> Vec<Card> {
    let mut families: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, card) in cards.iter().enumerate() {
        if let Some(family) = &card.interleave_family {
            families.entry(family).or_default().push(index);
        }
    }
    // Only reorder slots belonging to the same opted-in family.
    let mut ranks: Vec<_> = (0..cards.len()).collect();
    for (family, slots) in families {
        let mut last = last_topics.get(family).map(String::as_str);
        let mut remaining = slots.clone();
        for slot in slots {
            let index = remaining
                .iter()
                .position(|&index| Some(cards[index].topic.as_str()) != last)
                .unwrap_or(0);
            let selected = remaining.remove(index);
            ranks[selected] = slot;
            last = Some(&cards[selected].topic);
        }
    }
    let mut ranked: Vec<_> = ranks.into_iter().zip(cards).collect();
    ranked.sort_unstable_by_key(|(rank, _)| *rank);
    ranked.into_iter().map(|(_, card)| card).collect()
}

pub async fn add(pool: &PgPool, input: NewCard) -> Result<Uuid, StoreError> {
    let mut tx = pool.begin().await?;
    let id = insert(&mut tx, input).await?;
    tx.commit().await?;
    Ok(id)
}

pub async fn import(pool: &PgPool, inputs: Vec<NewCard>) -> Result<usize, StoreError> {
    let mut tx = pool.begin().await?;
    let count = inputs.len();
    for input in inputs {
        insert(&mut tx, input).await?;
    }
    tx.commit().await?;
    Ok(count)
}

async fn insert(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    input: NewCard,
) -> Result<Uuid, StoreError> {
    let id = Uuid::new_v4();
    let now = now_ms();
    if let Some(attempt) = input.source_attempt_id {
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT FROM practice_attempt WHERE block_id = $1)")
                .bind(attempt)
                .fetch_one(&mut **tx)
                .await?;
        if !exists {
            return Err(StoreError::Missing);
        }
    }
    sqlx::query("INSERT INTO review_item (id, topic, kind, front, back, source_attempt_id, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7)")
        .bind(id).bind(input.topic).bind(input.kind).bind(input.front).bind(input.back)
        .bind(input.source_attempt_id).bind(now).execute(&mut **tx).await?;
    sqlx::query("INSERT INTO card_state (item_id, due_at) VALUES ($1,$2)")
        .bind(id)
        .bind(now)
        .execute(&mut **tx)
        .await?;
    Ok(id)
}

pub async fn rate(pool: &PgPool, id: Uuid, input: Review) -> Result<ScheduledReview, StoreError> {
    let grade = Grade::try_from(input.grade).map_err(|_| StoreError::Conflict)?;
    let mut tx = pool.begin().await?;
    sqlx::query("SELECT model_id FROM fsrs_active WHERE singleton FOR SHARE")
        .execute(&mut *tx)
        .await?;
    let state: State = sqlx::query_as(
        "SELECT i.topic,s.due_at,s.last_review_at,s.stability,s.difficulty,s.revision
         FROM card_state s JOIN review_item i ON i.id=s.item_id WHERE s.item_id=$1 FOR UPDATE OF s",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::Missing)?;
    let saved: Option<ScheduledReview> = sqlx::query_as(
        "SELECT item_id,revision,grade,due_at,reviewed_at,params_id,retention_percent,topic_policy_revision
         FROM review_event WHERE client_id=$1",
    )
    .bind(input.client_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(saved) = saved {
        return if saved.item_id == id
            && saved.grade == input.grade
            && saved.revision - 1 == input.revision
            && input.offline.as_ref().is_none_or(|offline| {
                offline.reviewed_at == saved.reviewed_at
                    && offline.topic_policy_revision == saved.topic_policy_revision
                    && offline.params_id == saved.params_id
            }) {
            Ok(saved)
        } else {
            Err(StoreError::Conflict)
        };
    }
    let now = now_ms();
    let reviewed_at = input
        .offline
        .as_ref()
        .map_or(now, |offline| offline.reviewed_at);
    if input.revision != state.revision
        || reviewed_at < state.due_at
        || reviewed_at > now.saturating_add(60_000)
    {
        return Err(StoreError::Conflict);
    }
    let memory = state
        .stability
        .zip(state.difficulty)
        .map(|(stability, difficulty)| MemoryState {
            stability,
            difficulty,
        });
    let (policy_revision, target) = review_topics::target(
        &mut tx,
        &state.topic,
        input
            .offline
            .as_ref()
            .map(|offline| offline.topic_policy_revision),
    )
    .await?;
    let active = fsrs_models::active(&mut tx).await?;
    let scheduler = active.scheduler()?;
    let current = scheduler
        .schedule_due(memory, state.last_review_at, reviewed_at, grade, target)
        .map_err(fsrs_models::scheduler_error)?;
    let current_memory = current.memory;
    let (model_id, next) = if let Some(offline) = input
        .offline
        .filter(|offline| offline.params_id != active.id)
    {
        let cached = fsrs_models::cached(&mut tx, &offline.params_id).await?;
        let replay = cached.scheduler()?;
        let history = fsrs_models::history(&mut tx, id).await?;
        let prior = if history.reviews.is_empty() {
            None
        } else {
            Some(
                replay
                    .rebuild(history)
                    .map_err(fsrs_models::scheduler_error)?,
            )
        };
        let next = replay
            .schedule_due(prior, state.last_review_at, reviewed_at, grade, target)
            .map_err(fsrs_models::scheduler_error)?;
        (cached.id, next)
    } else {
        (active.id, current)
    };
    let due_at = next.due_at;
    let revision = state.revision + 1;
    let saved = sqlx::query_as(
        "INSERT INTO review_event
         (client_id,item_id,revision,grade,reviewed_at,previous_due_at,due_at,elapsed_days,stability,difficulty,fsrs_version,params_id,retention_percent,topic_policy_revision)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)
         ON CONFLICT (client_id) DO NOTHING RETURNING item_id,revision,grade,due_at,reviewed_at,params_id,retention_percent,topic_policy_revision",
    ).bind(input.client_id).bind(id).bind(revision).bind(input.grade).bind(reviewed_at).bind(state.due_at)
        .bind(due_at).bind(next.elapsed_days as i32).bind(next.memory.stability).bind(next.memory.difficulty)
        .bind(recall_scheduler::MODEL).bind(model_id)
        .bind(target).bind(policy_revision)
        .fetch_optional(&mut *tx).await?.ok_or(StoreError::Conflict)?;
    sqlx::query("UPDATE card_state SET due_at=$2, last_review_at=$3, stability=$4, difficulty=$5, revision=$6 WHERE item_id=$1")
        .bind(id).bind(due_at).bind(reviewed_at).bind(current_memory.stability).bind(current_memory.difficulty).bind(revision)
        .execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(saved)
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct RetentionCount {
    pub topic: String,
    pub reviewed: i64,
    pub recalled: i64,
}

pub async fn retention(pool: &PgPool) -> Result<Vec<RetentionCount>, StoreError> {
    Ok(sqlx::query_as(
        "SELECT i.topic,
                count(e.client_id) AS reviewed,
                count(e.client_id) FILTER (WHERE e.grade >= 2) AS recalled
         FROM review_item i
         LEFT JOIN review_event e ON e.item_id = i.id AND e.revision > 1
                                  AND e.previous_due_at <= e.reviewed_at
                                  AND e.elapsed_days > 0
         GROUP BY i.topic ORDER BY lower(i.topic), i.topic",
    )
    .fetch_all(pool)
    .await?)
}
