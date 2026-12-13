pub mod analysis;
pub mod routines;

pub mod attention;
pub mod battery;

pub mod experiments;
pub mod fsrs_models;
pub mod guided;

pub mod automation;
pub mod card_drafts;
pub mod health;
pub mod hud;
pub mod images;
pub mod imports;

pub mod integrations;

pub mod review_topics;
pub mod reviews;
pub mod study;
pub mod study_grading;
pub mod study_questions;
pub mod weekly;

use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Transaction};
use uuid::Uuid;

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    rubric: Option<sqlx::types::Json<routines::Rubric>>,
    id: Uuid,
    goal: String,
    task: String,
    minutes: i32,
    ends_at: i64,
    finished_at: Option<i64>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    rubric: Option<sqlx::types::Json<routines::Rubric>>,
    confidence: Option<i16>,
    met: Option<Vec<bool>>,
    id: Uuid,
    date: i64,
    goal: String,
    task: String,
    answer: String,
    kind: String,
    assistance: String,
    outcome: String,
    refocus: String,
    seconds: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Journal {
    goal_id: Option<i64>,
    rubric: Option<sqlx::types::Json<routines::Rubric>>,
    goal: String,
    block: Option<Block>,
    samples: Vec<Sample>,
    server_now: i64,
}

#[derive(Deserialize)]
pub struct Attempt {
    pub confidence: Option<i16>,
    pub answer: String,
    pub kind: String,
    pub assistance: String,
    pub outcome: String,
    pub refocus: String,
}

pub enum Change {
    Goal(String),
    Start { task: String, minutes: i32 },
    Finish(Uuid),
    Record(Uuid, Attempt),
}

#[derive(Debug)]
pub enum StoreError {
    Conflict,
    Missing,
    Scheduler(String),
    Database(sqlx::Error),
}

impl From<sqlx::Error> for StoreError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock before Unix epoch")
        .as_millis() as i64
}

async fn read(tx: &mut Transaction<'_, Postgres>) -> Result<Journal, sqlx::Error> {
    let current: Option<(i64, String)> = sqlx::query_as(
        "SELECT g.id,g.description FROM skill_goal g JOIN practice_state s ON s.goal_id = g.id",
    )
    .fetch_optional(&mut **tx)
    .await?;
    let (goal_id, goal) = current.map_or((None, String::new()), |(id, description)| {
        (Some(id), description)
    });
    let block = sqlx::query_as(
        "SELECT b.id, g.description AS goal, b.task, b.minutes, b.ends_at, b.finished_at,
                CASE WHEN r.id IS NOT NULL THEN jsonb_build_object('id',r.id,'version',r.version,'criteria',r.criteria) END AS rubric
         FROM practice_state s JOIN focus_block b ON b.id = s.block_id
         JOIN skill_goal g ON g.id = b.goal_id LEFT JOIN practice_rubric r ON r.id=b.rubric_id",
    )
    .fetch_optional(&mut **tx)
    .await?;
    let samples = sqlx::query_as(
        "SELECT b.id, a.recorded_at AS date, g.description AS goal, b.task, a.answer,
                a.kind, a.assistance, a.outcome, a.refocus, a.seconds, a.confidence, ps.met,
                CASE WHEN r.id IS NOT NULL THEN jsonb_build_object('id',r.id,'version',r.version,'criteria',r.criteria) END AS rubric
         FROM practice_attempt a JOIN focus_block b ON b.id = a.block_id
         JOIN skill_goal g ON g.id = b.goal_id LEFT JOIN practice_rubric r ON r.id=b.rubric_id
         LEFT JOIN practice_score ps ON ps.block_id=b.id ORDER BY a.recorded_at DESC, b.id DESC",
    )
    .fetch_all(&mut **tx)
    .await?;
    Ok(Journal {
        goal_id,
        rubric: routines::current_rubric(tx).await?.map(sqlx::types::Json),
        goal,
        block,
        samples,
        server_now: now_ms(),
    })
}

pub async fn journal(pool: &PgPool) -> Result<Journal, StoreError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let journal = read(&mut tx).await?;
    tx.commit().await?;
    Ok(journal)
}

pub async fn change(pool: &PgPool, change: Change) -> Result<Journal, StoreError> {
    let mut tx = pool.begin().await?;
    let (goal_id, block_id): (Option<i64>, Option<Uuid>) =
        sqlx::query_as("SELECT goal_id, block_id FROM practice_state WHERE singleton FOR UPDATE")
            .fetch_one(&mut *tx)
            .await?;

    match change {
        Change::Goal(description) => {
            let id: i64 =
                sqlx::query_scalar("INSERT INTO skill_goal (description) VALUES ($1) RETURNING id")
                    .bind(description)
                    .fetch_one(&mut *tx)
                    .await?;
            sqlx::query("UPDATE practice_state SET goal_id = $1 WHERE singleton")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        Change::Start { task, minutes } => {
            let goal_id = goal_id.ok_or(StoreError::Conflict)?;
            if block_id.is_some() {
                return Err(StoreError::Conflict);
            }
            let id = Uuid::new_v4();
            let ends_at = now_ms() + i64::from(minutes) * 60_000;
            sqlx::query("INSERT INTO focus_block (id, goal_id, task, minutes, ends_at, rubric_id)
                    VALUES ($1, $2, $3, $4, $5, (SELECT id FROM practice_rubric WHERE goal_id=$2 ORDER BY version DESC LIMIT 1))")
                .bind(id).bind(goal_id).bind(task).bind(minutes).bind(ends_at)
                .execute(&mut *tx).await?;
            sqlx::query("UPDATE practice_state SET block_id = $1 WHERE singleton")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        Change::Finish(id) => {
            if block_id != Some(id) {
                return Err(StoreError::Conflict);
            }
            sqlx::query("UPDATE focus_block SET finished_at = LEAST($2, ends_at) WHERE id = $1 AND finished_at IS NULL")
                .bind(id).bind(now_ms()).execute(&mut *tx).await?;
        }
        Change::Record(id, attempt) => {
            let already_recorded: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM practice_attempt WHERE block_id = $1)",
            )
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
            if !already_recorded {
                if block_id != Some(id) {
                    return Err(StoreError::Conflict);
                }
                let inserted = sqlx::query(
                    "INSERT INTO practice_attempt (block_id, recorded_at, answer, kind, assistance, outcome, refocus, seconds, confidence)
                     SELECT id, $2, $3, $4, $5, $6, $7,
                            GREATEST(0, (COALESCE(finished_at, ends_at) - ends_at + minutes * 60000) / 1000)::integer, $8
                     FROM focus_block WHERE id = $1 AND (finished_at IS NOT NULL OR ends_at <= $2)",
                ).bind(id).bind(now_ms()).bind(attempt.answer).bind(attempt.kind)
                    .bind(attempt.assistance).bind(attempt.outcome).bind(attempt.refocus).bind(attempt.confidence)
                    .execute(&mut *tx).await?;
                if inserted.rows_affected() == 0 {
                    return Err(StoreError::Conflict);
                }
                sqlx::query("UPDATE practice_state SET block_id = NULL WHERE singleton")
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }
    let journal = read(&mut tx).await?;
    tx.commit().await?;
    Ok(journal)
}
