use recall_metrics::{Score, Trials};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Transaction, types::Json};
use uuid::Uuid;

use crate::{StoreError, health::TestContext, now_ms};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Assessment {
    pub id: Uuid,
    pub guided_run_id: Option<Uuid>,
    pub context: Option<TestContext>,
    pub device_id: Uuid,
    pub measured_hz: f32,
    pub frame_jitter_ms: f32,
    pub invalid_reason: Option<String>,
    pub data: Trials,
}

impl Assessment {
    pub fn valid(&self) -> bool {
        self.context.as_ref().is_none_or(TestContext::valid)
            && (1.0..=1000.0).contains(&self.measured_hz)
            && (0.0..=1000.0).contains(&self.frame_jitter_ms)
            && matches!(
                self.invalid_reason.as_deref(),
                None | Some("visibility" | "focus" | "stopped" | "frame timing")
            )
            && self.data.validate(self.invalid_reason.is_none())
    }
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ResultRow {
    id: Uuid,
    guided_run_id: Option<Uuid>,
    #[serde(skip)]
    device_id: Uuid,
    context: Option<Json<TestContext>>,
    protocol: String,
    recorded_at: i64,
    measured_hz: f32,
    frame_jitter_ms: f32,
    invalid_reason: Option<String>,
    score: Option<Json<Score>>,
}

const COLUMNS: &str = "id, guided_run_id, device_id, protocol, recorded_at, measured_hz, frame_jitter_ms, invalid_reason, score, context";

pub async fn history(pool: &PgPool) -> Result<Vec<ResultRow>, StoreError> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS}
         FROM battery_assessment ORDER BY recorded_at DESC, id DESC LIMIT 100",
    ))
    .fetch_all(pool)
    .await?)
}

pub async fn save(pool: &PgPool, mut input: Assessment) -> Result<ResultRow, StoreError> {
    let score = input
        .invalid_reason
        .is_none()
        .then(|| input.data.score())
        .flatten()
        .map(Json);
    let protocol = input.data.protocol();
    let mut tx = pool.begin().await?;
    let run = match input.guided_run_id {
        Some(id) => Some(crate::guided::lock_run(&mut tx, id, input.device_id).await?),
        None => None,
    };
    if let Some(saved) = saved_by_id(&mut tx, input.id).await? {
        assert_identity(&saved, input.device_id, input.guided_run_id, protocol)?;
        return Ok(saved);
    }
    if let Some(run) = &run {
        input.context = Some(run.stage_context(protocol, input.context)?);
    }
    let valid = input.invalid_reason.is_none();
    let inserted = sqlx::query(
        "INSERT INTO battery_assessment (id, protocol, recorded_at, device_id, measured_hz, frame_jitter_ms, invalid_reason, trial_log, score, context, guided_run_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) ON CONFLICT (id) DO NOTHING",
    ).bind(input.id).bind(protocol).bind(now_ms()).bind(input.device_id).bind(input.measured_hz)
        .bind(input.frame_jitter_ms).bind(input.invalid_reason).bind(Json(input.data)).bind(score).bind(input.context.map(Json)).bind(input.guided_run_id)
        .execute(&mut *tx).await?;
    let assessment = saved_by_id(&mut tx, input.id)
        .await?
        .ok_or(StoreError::Missing)?;
    assert_identity(&assessment, input.device_id, input.guided_run_id, protocol)?;
    if valid
        && inserted.rows_affected() == 1
        && let Some(run) = run
    {
        run.advance(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(assessment)
}

fn assert_identity(
    saved: &ResultRow,
    device: Uuid,
    run: Option<Uuid>,
    protocol: &str,
) -> Result<(), StoreError> {
    if saved.device_id != device || saved.guided_run_id != run || saved.protocol != protocol {
        return Err(StoreError::Conflict);
    }
    Ok(())
}

async fn saved_by_id(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<Option<ResultRow>, StoreError> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM battery_assessment WHERE id=$1"
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?)
}

pub(crate) async fn guided_result(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    protocol: &str,
) -> Result<Option<ResultRow>, StoreError> {
    Ok(sqlx::query_as(&format!("SELECT {COLUMNS} FROM battery_assessment WHERE guided_run_id=$1 AND protocol=$2 AND invalid_reason IS NULL"))
        .bind(id).bind(protocol).fetch_optional(&mut **tx).await?)
}
