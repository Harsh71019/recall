use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::{Journal, StoreError, now_ms, read};

#[derive(Deserialize, Serialize, sqlx::FromRow)]
pub struct Rubric {
    id: Uuid,
    pub version: i32,
    criteria: Vec<String>,
}

pub(crate) async fn current_rubric(
    tx: &mut Transaction<'_, Postgres>,
) -> Result<Option<Rubric>, sqlx::Error> {
    sqlx::query_as("SELECT r.id,r.version,r.criteria FROM practice_rubric r JOIN practice_state s ON s.goal_id=r.goal_id
        ORDER BY r.version DESC LIMIT 1")
        .fetch_optional(&mut **tx).await
}

pub async fn save_rubric(
    pool: &PgPool,
    goal: i64,
    version: i32,
    criteria: Vec<String>,
) -> Result<Journal, StoreError> {
    let mut tx = pool.begin().await?;
    let active: Option<i64> =
        sqlx::query_scalar("SELECT goal_id FROM practice_state WHERE singleton FOR UPDATE")
            .fetch_one(&mut *tx)
            .await?;
    if active != Some(goal) || current_rubric(&mut tx).await?.map_or(0, |r| r.version) != version {
        return Err(StoreError::Conflict);
    }
    sqlx::query("INSERT INTO practice_rubric (id,goal_id,version,criteria) VALUES ($1,$2,$3,$4)")
        .bind(Uuid::new_v4())
        .bind(goal)
        .bind(version + 1)
        .bind(criteria)
        .execute(&mut *tx)
        .await?;
    let journal = read(&mut tx).await?;
    tx.commit().await?;
    Ok(journal)
}

pub async fn score(pool: &PgPool, id: Uuid, met: Vec<bool>) -> Result<Journal, StoreError> {
    let mut tx = pool.begin().await?;
    let inserted = sqlx::query(
        "INSERT INTO practice_score (block_id, met)
        SELECT a.block_id,$2 FROM practice_attempt a JOIN focus_block b ON b.id=a.block_id
        JOIN practice_rubric r ON r.id=b.rubric_id
        WHERE a.block_id=$1 AND cardinality(r.criteria)=cardinality($2) ON CONFLICT DO NOTHING",
    )
    .bind(id)
    .bind(&met)
    .execute(&mut *tx)
    .await?;
    if inserted.rows_affected() == 0 {
        let saved: Option<Vec<bool>> =
            sqlx::query_scalar("SELECT met FROM practice_score WHERE block_id=$1")
                .bind(id)
                .fetch_optional(&mut *tx)
                .await?;
        if saved.as_ref() != Some(&met) {
            return Err(StoreError::Conflict);
        }
    }
    let journal = read(&mut tx).await?;
    tx.commit().await?;
    Ok(journal)
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Meditation {
    id: Uuid,
    day: NaiveDate,
    started_at: i64,
    ends_at: i64,
    finished_at: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MeditationState {
    sessions: Vec<Meditation>,
    server_now: i64,
}

pub async fn meditation(pool: &PgPool) -> Result<MeditationState, StoreError> {
    let sessions = sqlx::query_as(
        "SELECT id,day,started_at,ends_at,finished_at FROM meditation_session
        ORDER BY (finished_at IS NULL) DESC,started_at DESC,id DESC LIMIT 30",
    )
    .fetch_all(pool)
    .await?;
    Ok(MeditationState {
        sessions,
        server_now: now_ms(),
    })
}

pub async fn start_meditation(
    pool: &PgPool,
    id: Uuid,
    day: NaiveDate,
    minutes: i32,
) -> Result<MeditationState, StoreError> {
    let now = now_ms();
    sqlx::query("INSERT INTO meditation_session (id,day,started_at,ends_at) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING")
        .bind(id).bind(day).bind(now).bind(now+i64::from(minutes)*60_000).execute(pool).await?;
    meditation(pool).await
}

pub async fn finish_meditation(pool: &PgPool, id: Uuid) -> Result<MeditationState, StoreError> {
    let result=sqlx::query("UPDATE meditation_session SET finished_at=COALESCE(finished_at,GREATEST(started_at,LEAST($2,ends_at))) WHERE id=$1")
        .bind(id).bind(now_ms()).execute(pool).await?;
    if result.rows_affected() == 0 {
        return Err(StoreError::Missing);
    }
    meditation(pool).await
}
