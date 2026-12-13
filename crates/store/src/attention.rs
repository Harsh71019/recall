use crate::health::TestContext;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Transaction, types::Json};
use uuid::Uuid;

use crate::{StoreError, now_ms};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Submission {
    pub id: Uuid,
    pub guided_run_id: Option<Uuid>,
    pub context: Option<TestContext>,
    pub protocol: String,
    pub device_id: Uuid,
    pub measured_hz: f32,
    pub frame_jitter_ms: f32,
    pub dropped_frames: i32,
    pub duration_ms: f32,
    pub invalid_reason: Option<String>,
    pub trials: Vec<Trial>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trial {
    pub stimulus_at_ms: Option<f64>,
    pub response_at_ms: Option<f64>,
}

#[derive(sqlx::FromRow, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    id: Uuid,
    guided_run_id: Option<Uuid>,
    #[serde(skip)]
    device_id: Uuid,
    context: Option<Json<TestContext>>,
    protocol: String,
    recorded_at: i64,
    measured_hz: f32,
    frame_jitter_ms: f32,
    dropped_frames: i32,
    invalid_reason: Option<String>,
    trials: i32,
    lapses: i32,
    false_starts: i32,
    mean_inverse_rt: Option<f64>,
}

const COLUMNS: &str = "id, guided_run_id, device_id, protocol, recorded_at, measured_hz, frame_jitter_ms, dropped_frames, invalid_reason, trials, lapses, false_starts, mean_inverse_rt, context";

pub async fn history(pool: &PgPool) -> Result<Vec<Session>, StoreError> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM attention_session ORDER BY recorded_at DESC, id DESC LIMIT 100"
    ))
    .fetch_all(pool)
    .await?)
}

pub async fn save(pool: &PgPool, mut input: Submission) -> Result<Session, StoreError> {
    let threshold = if input.protocol == "pvt-b-v1" {
        355.0
    } else {
        500.0
    };
    let mut lapses = 0;
    let mut false_starts = 0;
    let mut inverse_sum = 0.0;
    let mut valid_responses = 0;
    for trial in &input.trials {
        match (trial.stimulus_at_ms, trial.response_at_ms) {
            (Some(stimulus), Some(response)) if response - stimulus >= 100.0 => {
                let rt = response - stimulus;
                lapses += i32::from(rt >= threshold);
                inverse_sum += 1000.0 / rt;
                valid_responses += 1;
            }
            (Some(_), None) => lapses += 1,
            _ => false_starts += 1,
        }
    }
    let inverse = (valid_responses > 0 && input.invalid_reason.is_none())
        .then(|| inverse_sum / f64::from(valid_responses));
    let mut tx = pool.begin().await?;
    let run = match input.guided_run_id {
        Some(id) => Some(crate::guided::lock_run(&mut tx, id, input.device_id).await?),
        None => None,
    };
    if let Some(saved) = saved_by_id(&mut tx, input.id).await? {
        assert_identity(
            &saved,
            input.device_id,
            input.guided_run_id,
            &input.protocol,
        )?;
        return Ok(saved);
    }
    if let Some(run) = &run {
        input.context = Some(run.stage_context(&input.protocol, input.context)?);
    }
    let valid = input.invalid_reason.is_none();
    let inserted = sqlx::query("INSERT INTO attention_session
        (id, protocol, device_id, recorded_at, measured_hz, frame_jitter_ms, dropped_frames, duration_ms, invalid_reason, trials, lapses, false_starts, mean_inverse_rt, context, guided_run_id)
        VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15) ON CONFLICT (id) DO NOTHING")
        .bind(input.id).bind(&input.protocol).bind(input.device_id).bind(now_ms()).bind(input.measured_hz)
        .bind(input.frame_jitter_ms).bind(input.dropped_frames).bind(input.duration_ms)
        .bind(input.invalid_reason).bind(input.trials.len() as i32).bind(lapses).bind(false_starts)
        .bind(inverse).bind(input.context.map(Json)).bind(input.guided_run_id).execute(&mut *tx).await?;
    if inserted.rows_affected() != 0 {
        for (i, trial) in input.trials.iter().enumerate() {
            sqlx::query("INSERT INTO attention_trial (session_id, seq, stimulus_at_ms, response_at_ms) VALUES ($1,$2,$3,$4)")
                .bind(input.id).bind(i as i32).bind(trial.stimulus_at_ms).bind(trial.response_at_ms)
                .execute(&mut *tx).await?;
        }
    }
    let session = saved_by_id(&mut tx, input.id)
        .await?
        .ok_or(StoreError::Missing)?;
    assert_identity(
        &session,
        input.device_id,
        input.guided_run_id,
        &input.protocol,
    )?;
    if valid
        && inserted.rows_affected() == 1
        && let Some(run) = run
    {
        run.advance(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(session)
}

fn assert_identity(
    saved: &Session,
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
) -> Result<Option<Session>, StoreError> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM attention_session WHERE id=$1"
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?)
}

pub(crate) async fn guided_result(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
) -> Result<Option<Session>, StoreError> {
    Ok(sqlx::query_as(&format!(
        "SELECT {COLUMNS} FROM attention_session WHERE guided_run_id=$1 AND invalid_reason IS NULL"
    ))
    .bind(id)
    .fetch_optional(&mut **tx)
    .await?)
}
