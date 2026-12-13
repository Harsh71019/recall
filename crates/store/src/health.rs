use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgPool, types::Json};
use uuid::Uuid;

use crate::StoreError;

use crate::integrations::Scope;

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manual {
    pub sleep_minutes: Option<f64>,
    pub wake_at: Option<DateTime<Utc>>,
    pub sleep_quality: Option<String>,
    pub exercise_minutes: Option<f64>,
    pub learning_minutes: Option<f64>,
    pub exercise_kind: Option<String>,
    pub meditation_minutes: Option<f64>,
    pub caffeine_mg: Option<f64>,
    pub caffeine_before_test: Option<bool>,
    pub screen_heavy: Option<bool>,
    pub note: Option<String>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Metric {
    metric: String,
    value: Json<Value>,
    source: String,
    observed_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Workout {
    pub id: Uuid,
    pub day: NaiveDate,
    pub kind: String,
    pub started_at: DateTime<Utc>,
    pub ended_at: DateTime<Utc>,
    pub duration_seconds: f64,
}

pub struct Observation {
    pub day: NaiveDate,
    pub metric: &'static str,
    pub value: Value,
    pub observed_at: DateTime<Utc>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayContext {
    timed_meditation_minutes: Option<f64>,
    day: NaiveDate,
    manual: Option<Json<Manual>>,
    revision: i32,
    imported: Vec<Metric>,
    workouts: Vec<Workout>,
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub metric_count: i32,
    pub workout_count: i32,
}

pub async fn day(pool: &PgPool, day: NaiveDate) -> Result<DayContext, StoreError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let saved: Option<(Json<Manual>, i32)> =
        sqlx::query_as("SELECT data, revision FROM lever_log WHERE day=$1")
            .bind(day)
            .fetch_optional(&mut *tx)
            .await?;
    let (manual, revision) = saved.map_or((None, 0), |(data, revision)| (Some(data), revision));
    let imported = sqlx::query_as("SELECT metric, value, source, observed_at FROM wearable_daily_metric WHERE day=$1 ORDER BY metric")
        .bind(day).fetch_all(&mut *tx).await?;
    let workouts = sqlx::query_as("SELECT id, day, kind, started_at, ended_at, duration_seconds FROM wearable_workout WHERE day=$1 ORDER BY started_at,id")
        .bind(day).fetch_all(&mut *tx).await?;
    let timed_meditation_minutes = sqlx::query_scalar("SELECT sum((finished_at-started_at)/60000.0)::double precision FROM meditation_session WHERE day=$1 AND finished_at IS NOT NULL")
        .bind(day).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(DayContext {
        timed_meditation_minutes,
        day,
        manual,
        revision,
        imported,
        workouts,
    })
}

pub async fn save_manual(
    pool: &PgPool,
    target: NaiveDate,
    revision: i32,
    record: Manual,
) -> Result<DayContext, StoreError> {
    let result = if revision == 0 {
        sqlx::query("INSERT INTO lever_log(day,data) VALUES($1,$2) ON CONFLICT DO NOTHING")
            .bind(target)
            .bind(Json(record))
            .execute(pool)
            .await?
    } else {
        sqlx::query("UPDATE lever_log SET data=$2, revision=revision+1, updated_at=now() WHERE day=$1 AND revision=$3")
            .bind(target).bind(Json(record)).bind(revision).execute(pool).await?
    };
    if result.rows_affected() != 1 {
        return Err(StoreError::Conflict);
    }
    day(pool, target).await
}

pub async fn import(
    pool: &PgPool,
    token_hash: &[u8],
    payload_hash: &[u8],
    source: &str,
    metrics: Vec<Observation>,
    workouts: Vec<Workout>,
) -> Result<Option<ImportResult>, StoreError> {
    let mut tx = pool.begin().await?;
    let token: Option<Uuid> = sqlx::query_scalar(
        "UPDATE integration_token SET last_used_at=now()
        WHERE token_hash=$1 AND scope=$2 AND revoked_at IS NULL RETURNING id",
    )
    .bind(token_hash)
    .bind(Scope::AppleHealth.as_str())
    .fetch_optional(&mut *tx)
    .await?;
    let Some(token) = token else { return Ok(None) };
    let metric_count = metrics.len() as i32;
    let workout_count = workouts.len() as i32;
    let receipt = sqlx::query(
        "INSERT INTO health_import(payload_hash,token_id,source,metric_count,workout_count)
         VALUES($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING",
    )
    .bind(payload_hash)
    .bind(token)
    .bind(source)
    .bind(metric_count)
    .bind(workout_count)
    .execute(&mut *tx)
    .await?;
    if receipt.rows_affected() == 0 {
        let prior = sqlx::query_as(
            "SELECT metric_count,workout_count FROM health_import WHERE payload_hash=$1",
        )
        .bind(payload_hash)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(Some(prior));
    }
    for observation in metrics {
        sqlx::query(
            "INSERT INTO wearable_daily_metric (day,metric,value,observed_at,source)
            VALUES ($1,$2,$3,$4,$5) ON CONFLICT (day,metric) DO UPDATE
            SET value=excluded.value,observed_at=excluded.observed_at,source=excluded.source
            WHERE wearable_daily_metric.observed_at <= excluded.observed_at",
        )
        .bind(observation.day)
        .bind(observation.metric)
        .bind(Json(observation.value))
        .bind(observation.observed_at)
        .bind(source)
        .execute(&mut *tx)
        .await?;
    }
    for workout in workouts {
        sqlx::query(
            "INSERT INTO wearable_workout (id,day,kind,started_at,ended_at,duration_seconds)
            VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (id) DO NOTHING",
        )
        .bind(workout.id)
        .bind(workout.day)
        .bind(workout.kind)
        .bind(workout.started_at)
        .bind(workout.ended_at)
        .bind(workout.duration_seconds)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Some(ImportResult {
        metric_count,
        workout_count,
    }))
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TestContext {
    pub day: NaiveDate,
    pub started_at: DateTime<Utc>,
    pub wake_at: Option<DateTime<Utc>>,
    pub sleep_minutes: Option<f64>,
    pub caffeine_before_test: Option<bool>,
    pub local_offset_minutes: Option<i16>,
    #[serde(default)]
    pub stable_reference: bool,
    pub exercise_minutes: Option<f64>,
}

impl TestContext {
    pub fn valid(&self) -> bool {
        self.started_at.timestamp() >= 0
            && self.started_at <= Utc::now() + chrono::Duration::minutes(10)
            && (self.started_at.date_naive() - self.day).num_days().abs() <= 1
            && self.wake_at.is_none_or(|wake| {
                wake <= self.started_at && (self.started_at - wake) <= chrono::Duration::days(2)
            })
            && self.local_offset_minutes.is_none_or(|offset| {
                (-720..=840).contains(&offset)
                    && (self.started_at + chrono::Duration::minutes(i64::from(offset))).date_naive()
                        == self.day
            })
            && self
                .exercise_minutes
                .is_none_or(|minutes| (0.0..=1440.0).contains(&minutes))
            && self
                .sleep_minutes
                .is_none_or(|minutes| (0.0..=1440.0).contains(&minutes))
    }
}
