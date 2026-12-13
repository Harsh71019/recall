use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    StoreError, now_ms,
    study_questions::{self, Material},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: Uuid,
    pub source: String,
    pub locator: String,
    pub kind: String,
    pub minutes: Option<i32>,
    pub first_attempt: String,
    pub material: Option<Material>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct StudySession {
    id: Uuid,
    source: String,
    goal: Option<String>,
    locator: String,
    kind: String,
    minutes: Option<i32>,
    first_attempt: String,
    recorded_at: i64,
}

pub async fn recent(pool: &PgPool) -> Result<Vec<StudySession>, StoreError> {
    Ok(sqlx::query_as(
        "SELECT s.id, l.title AS source, g.description AS goal, s.locator, s.kind, s.minutes,
                s.first_attempt, s.recorded_at
         FROM study_session s JOIN learning_source l ON l.id = s.source_id
         LEFT JOIN skill_goal g ON g.id = s.goal_id
         ORDER BY s.recorded_at DESC, s.id DESC LIMIT 100",
    )
    .fetch_all(pool)
    .await?)
}

pub async fn record(pool: &PgPool, input: Entry) -> Result<(), StoreError> {
    let mut tx = pool.begin().await?;
    let source_id: i64 = sqlx::query_scalar(
        "INSERT INTO learning_source(title) VALUES ($1)
         ON CONFLICT(title) DO UPDATE SET title = excluded.title RETURNING id",
    )
    .bind(input.source)
    .fetch_one(&mut *tx)
    .await?;
    let inserted = sqlx::query(
        "INSERT INTO study_session(id, source_id, goal_id, locator, kind, minutes, first_attempt, recorded_at)
         SELECT $1, $2, goal_id, $3, $4, $5, $6, $7 FROM practice_state WHERE singleton
         ON CONFLICT(id) DO NOTHING",
    ).bind(input.id).bind(source_id).bind(input.locator).bind(input.kind).bind(input.minutes)
        .bind(input.first_attempt).bind(now_ms()).execute(&mut *tx).await?;
    if inserted.rows_affected() == 1 {
        if let Some(material) = input.material {
            study_questions::attach_in(&mut tx, input.id, material).await?;
        } else {
            study_questions::match_material(&mut tx, input.id).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}
