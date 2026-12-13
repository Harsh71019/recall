use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, Postgres, Transaction, types::Json};
use uuid::Uuid;

use crate::{StoreError, attention, battery, health::TestContext};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRun {
    pub id: Uuid,
    pub device_id: Uuid,
    pub context: TestContext,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    id: Uuid,
    device_id: Uuid,
    context: Json<TestContext>,
    completed_stages: i16,
    completed_at: Option<DateTime<Utc>>,
    ended_at: Option<DateTime<Utc>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    #[serde(flatten)]
    run: Run,
    vigilance: Option<attention::Session>,
    go_no_go: Option<battery::ResultRow>,
    digit_span: Option<battery::ResultRow>,
}

const RUN_FIELDS: &str = "id, device_id, context, completed_stages, completed_at, ended_at";

pub async fn latest(pool: &PgPool, device: Uuid) -> Result<Option<Progress>, StoreError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let run = sqlx::query_as(&format!(
        "SELECT {RUN_FIELDS} FROM guided_battery_run WHERE device_id=$1
         ORDER BY (completed_at IS NULL AND ended_at IS NULL) DESC, created_at DESC, id DESC LIMIT 1"
    )).bind(device).fetch_optional(&mut *tx).await?;
    let progress = match run {
        Some(run) => Some(progress(&mut tx, run).await?),
        None => None,
    };
    tx.commit().await?;
    Ok(progress)
}

pub async fn start(pool: &PgPool, input: CreateRun) -> Result<Progress, StoreError> {
    let mut tx = pool.begin().await?;
    sqlx::query("INSERT INTO guided_battery_run (id,device_id,context) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
        .bind(input.id).bind(input.device_id).bind(Json(input.context)).execute(&mut *tx).await?;
    let run: Run = sqlx::query_as(&format!(
        "SELECT {RUN_FIELDS} FROM guided_battery_run WHERE device_id=$1
         AND (id=$2 OR (completed_at IS NULL AND ended_at IS NULL))
         ORDER BY (id=$2) DESC LIMIT 1"
    ))
    .bind(input.device_id)
    .bind(input.id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::Conflict)?;
    let result = progress(&mut tx, run).await?;
    tx.commit().await?;
    Ok(result)
}

pub async fn end(pool: &PgPool, id: Uuid) -> Result<Progress, StoreError> {
    let mut tx = pool.begin().await?;
    let run = sqlx::query_as(&format!(
        "UPDATE guided_battery_run SET ended_at=COALESCE(ended_at,now()) WHERE id=$1 AND completed_at IS NULL
         RETURNING {RUN_FIELDS}"
    )).bind(id).fetch_optional(&mut *tx).await?.ok_or(StoreError::Conflict)?;
    let result = progress(&mut tx, run).await?;
    tx.commit().await?;
    Ok(result)
}

async fn progress(tx: &mut Transaction<'_, Postgres>, run: Run) -> Result<Progress, StoreError> {
    let vigilance = attention::guided_result(tx, run.id).await?;
    let go_no_go = battery::guided_result(tx, run.id, "sart-v1").await?;
    let digit_span = battery::guided_result(tx, run.id, "digit-span-v1").await?;
    Ok(Progress {
        run,
        vigilance,
        go_no_go,
        digit_span,
    })
}

pub(crate) async fn lock_run(
    tx: &mut Transaction<'_, Postgres>,
    id: Uuid,
    device: Uuid,
) -> Result<Run, StoreError> {
    Ok(sqlx::query_as(&format!(
        "SELECT {RUN_FIELDS} FROM guided_battery_run WHERE id=$1 AND device_id=$2 FOR UPDATE"
    ))
    .bind(id)
    .bind(device)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(StoreError::Missing)?)
}

impl Run {
    pub(crate) fn stage_context(
        &self,
        protocol: &str,
        from_client: Option<TestContext>,
    ) -> Result<TestContext, StoreError> {
        let required = match self.completed_stages {
            0 => "pvt-b-v1",
            1 => "sart-v1",
            2 => "digit-span-v1",
            _ => return Err(StoreError::Conflict),
        };
        let client = from_client.ok_or(StoreError::Conflict)?;
        let context = &self.context.0;
        if self.ended_at.is_some()
            || protocol != required
            || client.day != context.day
            || client.started_at < context.started_at
        {
            return Err(StoreError::Conflict);
        }
        let wake_at = context
            .wake_at
            .filter(|wake| (client.started_at - *wake).num_hours() < 48);
        Ok(TestContext {
            day: context.day,
            started_at: client.started_at,
            wake_at,
            sleep_minutes: context.sleep_minutes,
            caffeine_before_test: context.caffeine_before_test,
            local_offset_minutes: client.local_offset_minutes.or(context.local_offset_minutes),
            exercise_minutes: context.exercise_minutes,
            stable_reference: context.stable_reference,
        })
    }

    pub(crate) async fn advance(
        &self,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "UPDATE guided_battery_run SET completed_stages=completed_stages+1,
                 completed_at=CASE WHEN completed_stages=2 THEN now() ELSE NULL END WHERE id=$1",
        )
        .bind(self.id)
        .execute(&mut **tx)
        .await?;
        Ok(())
    }
}
