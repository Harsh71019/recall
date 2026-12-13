use std::collections::BTreeMap;

use recall_scheduler::{
    FSRSItem, FSRSReview, MemoryState, Scheduler,
    calibration::{self, INITIAL_REVIEWS, MONTHLY_REVIEWS, Observation, Report},
};
use serde::Serialize;
use sqlx::{PgConnection, PgPool, types::Json};
use uuid::Uuid;

use crate::StoreError;

#[derive(Serialize, sqlx::FromRow)]
pub(crate) struct Model {
    pub(crate) id: String,
    pub(crate) weights: Option<Vec<f32>>,
}

impl Model {
    pub(crate) fn weights(&self) -> &[f32] {
        self.weights.as_deref().unwrap_or_default()
    }

    pub(crate) fn scheduler(&self) -> Result<Scheduler, StoreError> {
        Scheduler::new(self.weights()).map_err(scheduler_error)
    }
}

pub(crate) async fn active(connection: &mut PgConnection) -> Result<Model, StoreError> {
    Ok(sqlx::query_as(
        "SELECT m.id,m.weights FROM fsrs_active a JOIN fsrs_model m ON m.id=a.model_id WHERE a.singleton",
    ).fetch_one(connection).await?)
}

pub(crate) async fn cached(connection: &mut PgConnection, id: &str) -> Result<Model, StoreError> {
    sqlx::query_as(
        "SELECT id,weights FROM fsrs_model m WHERE id=$1 AND
         (weights IS NULL OR EXISTS (SELECT FROM fsrs_fit f WHERE f.candidate_model_id=m.id AND f.status='accepted'))",
    ).bind(id).fetch_optional(connection).await?.ok_or(StoreError::Conflict)
}

pub(crate) fn scheduler_error(error: impl std::fmt::Display) -> StoreError {
    StoreError::Scheduler(error.to_string())
}

pub(crate) async fn history(
    connection: &mut PgConnection,
    id: Uuid,
) -> Result<FSRSItem, StoreError> {
    let rows: Vec<(i16, i32)> = sqlx::query_as(
        "SELECT grade,elapsed_days FROM review_event WHERE item_id=$1 ORDER BY revision",
    )
    .bind(id)
    .fetch_all(connection)
    .await?;
    Ok(FSRSItem {
        reviews: rows
            .into_iter()
            .map(|(grade, elapsed_days)| FSRSReview {
                rating: grade as u32,
                delta_t: elapsed_days as u32,
            })
            .collect(),
    })
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Fit {
    kind: String,
    eligible_reviews: i64,
    evaluated_at: chrono::DateTime<chrono::Utc>,
    status: String,
    report: Option<serde_json::Value>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Calibration {
    active_model_id: String,
    eligible_reviews: i64,
    next_fit_at: Option<chrono::DateTime<chrono::Utc>>,
    latest: Option<Fit>,
}

#[derive(sqlx::FromRow)]
struct Eligibility {
    total: i64,
    eligible: i64,
    initial_done: bool,
    next_fit_at: Option<chrono::DateTime<chrono::Utc>>,
    monthly_due: bool,
    prior_fit: Option<Uuid>,
}

impl Eligibility {
    fn kind(&self) -> Option<&'static str> {
        if self.eligible >= MONTHLY_REVIEWS as i64 && self.monthly_due {
            Some("monthly")
        } else if self.eligible >= INITIAL_REVIEWS as i64 && !self.initial_done && self.monthly_due
        {
            Some("initial")
        } else {
            None
        }
    }
}

async fn eligibility(connection: &mut PgConnection) -> Result<Eligibility, StoreError> {
    Ok(sqlx::query_as(
        "SELECT count(*) AS total,
                count(*) FILTER (WHERE revision>1 AND elapsed_days>0 AND reviewed_at>=previous_due_at) AS eligible,
                EXISTS (SELECT FROM fsrs_fit) AS initial_done,
                (SELECT max(evaluated_at)+interval '1 month' FROM fsrs_fit WHERE kind='monthly') AS next_fit_at,
                NOT EXISTS (SELECT FROM fsrs_fit WHERE kind='monthly' AND evaluated_at>now()-interval '1 month') AS monthly_due,
                (SELECT id FROM fsrs_fit ORDER BY evaluated_at DESC,id DESC LIMIT 1) AS prior_fit
         FROM review_event",
    ).fetch_one(connection).await?)
}

pub async fn calibration_status(pool: &PgPool) -> Result<Calibration, StoreError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let state = eligibility(&mut tx).await?;
    let model = active(&mut tx).await?;
    let latest = sqlx::query_as(
        "SELECT kind,eligible_reviews,evaluated_at,status,report FROM fsrs_fit WHERE id=$1",
    )
    .bind(state.prior_fit)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Calibration {
        active_model_id: model.id,
        eligible_reviews: state.eligible,
        next_fit_at: state.next_fit_at,
        latest,
    })
}

pub struct FitWork {
    eligibility: Eligibility,
    kind: &'static str,
    model: Model,
    histories: BTreeMap<Uuid, Vec<Observation>>,
}

pub async fn prepare(pool: &PgPool) -> Result<Option<FitWork>, StoreError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let state = eligibility(&mut tx).await?;
    let Some(kind) = state.kind() else {
        return Ok(None);
    };
    let model = active(&mut tx).await?;
    let rows: Vec<(Uuid, i64, i16, i32, bool)> = sqlx::query_as(
        "SELECT item_id,reviewed_at,grade,elapsed_days,
                (revision>1 AND elapsed_days>0 AND reviewed_at>=previous_due_at) AS due
         FROM review_event ORDER BY item_id,revision",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    let mut histories: BTreeMap<Uuid, Vec<Observation>> = BTreeMap::new();
    for (id, reviewed_at, grade, elapsed_days, due) in rows {
        histories.entry(id).or_default().push(Observation {
            reviewed_at,
            due,
            review: FSRSReview {
                rating: grade as u32,
                delta_t: elapsed_days as u32,
            },
        });
    }
    Ok(Some(FitWork {
        eligibility: state,
        kind,
        model,
        histories,
    }))
}

pub struct FitResult {
    eligibility: Eligibility,
    kind: &'static str,
    previous_model: String,
    candidate: Option<(Vec<f32>, Report)>,
    memory: Vec<(Uuid, MemoryState)>,
}

impl FitWork {
    pub fn compute(self) -> Result<FitResult, StoreError> {
        let (ids, histories): (Vec<_>, Vec<_>) = self.histories.into_iter().unzip();
        let candidate =
            calibration::fit(&histories, self.model.weights()).map_err(scheduler_error)?;
        let mut memory = Vec::new();
        if let Some((weights, report)) = &candidate {
            if report.improves() {
                let model = Scheduler::new(weights).map_err(scheduler_error)?;
                for (id, history) in ids.into_iter().zip(histories) {
                    let state = model
                        .rebuild(FSRSItem {
                            reviews: history.into_iter().map(|row| row.review).collect(),
                        })
                        .map_err(scheduler_error)?;
                    memory.push((id, state));
                }
            }
        }
        Ok(FitResult {
            eligibility: self.eligibility,
            kind: self.kind,
            previous_model: self.model.id,
            candidate,
            memory,
        })
    }
}

pub async fn finish(pool: &PgPool, result: FitResult) -> Result<&'static str, StoreError> {
    let mut tx = pool.begin().await?;
    let active_id: String =
        sqlx::query_scalar("SELECT model_id FROM fsrs_active WHERE singleton FOR UPDATE")
            .fetch_one(&mut *tx)
            .await?;
    let latest = eligibility(&mut tx).await?;
    if active_id != result.previous_model
        || latest.total != result.eligibility.total
        || latest.prior_fit != result.eligibility.prior_fit
        || latest.kind() != Some(result.kind)
    {
        return Ok("snapshot-changed");
    }
    let id = Uuid::new_v4();
    let (status, candidate_id, report) = if let Some((weights, report)) = result.candidate {
        let candidate_id = format!("fsrs-6-personal-{id}");
        sqlx::query("INSERT INTO fsrs_model(id,weights) VALUES ($1,$2)")
            .bind(&candidate_id)
            .bind(weights)
            .execute(&mut *tx)
            .await?;
        let status = if report.improves() {
            let (mut ids, mut stabilities, mut difficulties) = (Vec::new(), Vec::new(), Vec::new());
            for (id, memory) in result.memory {
                ids.push(id);
                stabilities.push(memory.stability);
                difficulties.push(memory.difficulty);
            }
            // Preserve the already scheduled due dates and event revisions for offline replay.
            let updated = sqlx::query(
                "UPDATE card_state s SET stability=r.stability,difficulty=r.difficulty
                 FROM unnest($1::uuid[],$2::real[],$3::real[]) r(id,stability,difficulty) WHERE s.item_id=r.id",
            ).bind(&ids).bind(stabilities).bind(difficulties).execute(&mut *tx).await?;
            if updated.rows_affected() != ids.len() as u64 {
                return Err(StoreError::Conflict);
            }
            sqlx::query("UPDATE fsrs_active SET model_id=$1 WHERE singleton")
                .bind(&candidate_id)
                .execute(&mut *tx)
                .await?;
            "accepted"
        } else {
            "rejected"
        };
        (status, Some(candidate_id), Some(Json(report)))
    } else {
        ("insufficient", None, None)
    };
    sqlx::query(
        "INSERT INTO fsrs_fit(id,kind,eligible_reviews,previous_model_id,candidate_model_id,status,report)
         VALUES($1,$2,$3,$4,$5,$6,$7)",
    ).bind(id).bind(result.kind).bind(result.eligibility.eligible).bind(active_id)
        .bind(candidate_id).bind(status).bind(report).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(status)
}
