use chrono::{DateTime, NaiveDate, Utc};
use recall_stats::crossover;
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, types::Json};
use uuid::Uuid;

use crate::{StoreError, now_ms};

const EXPERIMENT_FIELDS: &str = "id,title,completion_rule,pair_count,created_at,protocol,time_zone";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Design {
    pub client_id: Option<Uuid>,
    pub title: String,
    pub completion_rule: String,
    pub pair_count: i32,
    pub protocol: Option<Protocol>,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Protocol {
    pub start_day: NaiveDate,
    pub phase_days: i32,
    pub washout_days: i32,
    pub condition_a: Condition,
    pub condition_b: Condition,
    pub task_plan: String,
    pub metric: Metric,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    pub label: String,
    pub instructions: String,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Metric {
    Completion,
    Numeric { label: String, unit: String },
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Experiment {
    pub id: Uuid,
    title: String,
    completion_rule: String,
    pair_count: i32,
    created_at: i64,
    protocol: Option<Json<Protocol>>,
    time_zone: Option<String>,
}

impl Experiment {
    fn phase_days(&self) -> i32 {
        self.protocol
            .as_ref()
            .map_or(1, |protocol| protocol.phase_days)
    }

    fn washout_days(&self) -> i32 {
        self.protocol
            .as_ref()
            .map_or(0, |protocol| protocol.washout_days)
    }
}

#[derive(Serialize, sqlx::FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    seq: i32,
    condition: String,
    scheduled_day: Option<NaiveDate>,
    task: Option<String>,
    outcome: Option<String>,
    measured_value: Option<f64>,
    resumption_seconds: Option<i32>,
    locked_at: Option<DateTime<Utc>>,
    recorded_at: Option<DateTime<Utc>>,
}

impl Session {
    fn condition_a(&self) -> bool {
        matches!(self.condition.as_str(), "breath" | "a")
    }

    fn score(&self) -> Option<f64> {
        match self.outcome.as_deref() {
            Some("complete") => Some(1.0),
            Some("incomplete") => Some(0.0),
            Some("measured") => self.measured_value,
            _ => None,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detail {
    experiment: Experiment,
    completed_sessions: usize,
    total_sessions: usize,
    next: Option<Next>,
    history: Vec<Session>,
    summary: Option<Summary>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Next {
    seq: i32,
    task: Option<String>,
    condition: Option<String>,
    scheduled_day: Option<NaiveDate>,
    phase_day: i32,
    available: bool,
    overdue: bool,
    washout: bool,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    complete_pairs: usize,
    skipped_pairs: usize,
    breath_completions: usize,
    quiet_completions: usize,
    paired_difference: Option<f64>,
    exact_p: Option<f64>,
    exact_interval_95: Option<[Option<f64>; 2]>,
    paired_block_interval_95: Option<[f64; 2]>,
    condition_a: Outcomes,
    condition_b: Outcomes,
    washout_sessions: usize,
    skipped_sessions: usize,
    a_first: OrderSummary,
    b_first: OrderSummary,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Outcomes {
    scored_days: usize,
    completions: usize,
    mean: Option<f64>,
    resumption_observations: usize,
    mean_resumption_seconds: Option<f64>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct OrderSummary {
    pairs: usize,
    mean_difference: Option<f64>,
}

pub async fn list(pool: &PgPool) -> Result<Vec<Experiment>, StoreError> {
    Ok(sqlx::query_as(&format!(
        "SELECT {EXPERIMENT_FIELDS} FROM focus_experiment ORDER BY created_at DESC,id DESC LIMIT 50"
    ))
    .fetch_all(pool)
    .await?)
}

pub async fn create(pool: &PgPool, input: Design, zone: &str) -> Result<Detail, StoreError> {
    let id = input.client_id.unwrap_or_else(Uuid::new_v4);
    let phase_days = input
        .protocol
        .as_ref()
        .map_or(1, |protocol| protocol.phase_days);
    let start_day = input.protocol.as_ref().map(|protocol| protocol.start_day);
    let time_zone = input.protocol.as_ref().map(|_| zone);
    let mut tx = pool.begin().await?;
    let created = sqlx::query(
        "INSERT INTO focus_experiment (id,title,completion_rule,pair_count,created_at,protocol,time_zone)
         VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING",
    ).bind(id).bind(&input.title).bind(&input.completion_rule).bind(input.pair_count).bind(now_ms())
        .bind(input.protocol.as_ref().map(Json)).bind(time_zone).execute(&mut *tx).await?.rows_affected();
    if created == 0 {
        let existing: Experiment = sqlx::query_as(&format!(
            "SELECT {EXPERIMENT_FIELDS} FROM focus_experiment WHERE id=$1"
        ))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if existing.title != input.title
            || existing.completion_rule != input.completion_rule
            || existing.pair_count != input.pair_count
            || existing.protocol.as_deref() != input.protocol.as_ref()
        {
            return Err(StoreError::Conflict);
        }
    } else {
        sqlx::query(
            "WITH pairs AS MATERIALIZED (
               SELECT pair,random() < 0.5 AS a_first FROM generate_series(0,$2::integer-1) AS pair
             ), phases AS (
               SELECT (2 * pair + phase)*$3::integer AS first_day,(phase=0)=a_first AS assigned_a
               FROM pairs CROSS JOIN generate_series(0,1) AS phase
             )
             INSERT INTO focus_experiment_session(experiment_id,seq,condition,scheduled_day)
             SELECT $1,first_day+day,
                    CASE WHEN $4::date IS NULL THEN CASE WHEN assigned_a THEN 'breath' ELSE 'quiet' END
                         WHEN assigned_a THEN 'a' ELSE 'b' END,
                    $4::date + (first_day+day)
             FROM phases CROSS JOIN generate_series(0,$3::integer-1) AS day",
        ).bind(id).bind(input.pair_count).bind(phase_days).bind(start_day).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    detail(pool, id).await
}

pub async fn detail(pool: &PgPool, id: Uuid) -> Result<Detail, StoreError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .execute(&mut *tx)
        .await?;
    let experiment: Experiment = sqlx::query_as(&format!(
        "SELECT {EXPERIMENT_FIELDS} FROM focus_experiment WHERE id=$1"
    ))
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(StoreError::Missing)?;
    let today: Option<NaiveDate> = sqlx::query_scalar("SELECT (now() AT TIME ZONE $1)::date")
        .bind(&experiment.time_zone)
        .fetch_one(&mut *tx)
        .await?;
    let mut sessions: Vec<Session> = sqlx::query_as(
        "SELECT seq,condition,scheduled_day,task,outcome,measured_value,resumption_seconds,locked_at,recorded_at
         FROM focus_experiment_session WHERE experiment_id=$1 ORDER BY seq",
    ).bind(id).fetch_all(&mut *tx).await?;
    tx.commit().await?;
    let total_sessions = sessions.len();
    let completed_sessions = sessions
        .iter()
        .take_while(|session| session.outcome.is_some())
        .count();
    let next = sessions.get(completed_sessions).map(|session| {
        let available = session.scheduled_day.is_none() || session.scheduled_day == today;
        let phase_day = session.seq % experiment.phase_days() + 1;
        Next {
            seq: session.seq,
            task: session.task.clone(),
            condition: (available && session.task.is_some()).then(|| session.condition.clone()),
            scheduled_day: session.scheduled_day,
            phase_day,
            available,
            overdue: session
                .scheduled_day
                .zip(today)
                .is_some_and(|(day, today)| day < today),
            washout: phase_day <= experiment.washout_days(),
        }
    });
    let summary = next.is_none().then(|| summarize(&sessions, &experiment));
    sessions.truncate(completed_sessions);
    Ok(Detail {
        experiment,
        completed_sessions,
        total_sessions,
        next,
        history: sessions,
        summary,
    })
}

pub async fn lock_task(
    pool: &PgPool,
    id: Uuid,
    seq: i32,
    task: String,
) -> Result<Detail, StoreError> {
    let rows = sqlx::query(
        "UPDATE focus_experiment_session s SET task=$3,locked_at=coalesce(locked_at,now())
         FROM focus_experiment e
         WHERE e.id=$1 AND s.experiment_id=e.id AND seq=$2 AND (task IS NULL OR task=$3) AND outcome IS NULL
           AND (s.scheduled_day IS NULL OR s.scheduled_day=(now() AT TIME ZONE e.time_zone)::date)
           AND NOT EXISTS (SELECT 1 FROM focus_experiment_session earlier
                           WHERE earlier.experiment_id=s.experiment_id AND earlier.seq<s.seq AND earlier.outcome IS NULL)",
    ).bind(id).bind(seq).bind(task).execute(pool).await?.rows_affected();
    if rows == 0 {
        return Err(StoreError::Conflict);
    }
    detail(pool, id).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Outcome {
    pub outcome: String,
    pub value: Option<f64>,
    pub resumption_seconds: Option<i32>,
}

pub async fn record(
    pool: &PgPool,
    id: Uuid,
    seq: i32,
    input: Outcome,
) -> Result<Detail, StoreError> {
    let rows = sqlx::query(
        "UPDATE focus_experiment_session s
         SET outcome=$3,measured_value=$4,resumption_seconds=$5,recorded_at=coalesce(recorded_at,now())
         FROM focus_experiment e WHERE e.id=$1 AND s.experiment_id=e.id AND seq=$2 AND (
           (outcome=$3 AND measured_value IS NOT DISTINCT FROM $4 AND resumption_seconds IS NOT DISTINCT FROM $5)
           OR (outcome IS NULL AND (task IS NOT NULL OR ($3='skipped' AND s.scheduled_day IS NOT NULL))
             AND (s.scheduled_day IS NULL OR s.scheduled_day=(now() AT TIME ZONE e.time_zone)::date)
             AND ($3='skipped' OR (coalesce(e.protocol->'metric'->>'kind','completion')='numeric')=($3='measured'))
             AND NOT EXISTS (SELECT 1 FROM focus_experiment_session earlier
                WHERE earlier.experiment_id=s.experiment_id AND earlier.seq<s.seq AND earlier.outcome IS NULL))
         )",
    ).bind(id).bind(seq).bind(input.outcome).bind(input.value).bind(input.resumption_seconds)
        .execute(pool).await?.rows_affected();
    if rows == 0 {
        return Err(StoreError::Conflict);
    }
    detail(pool, id).await
}

pub async fn advance(pool: &PgPool, id: Uuid) -> Result<Detail, StoreError> {
    sqlx::query(
        "UPDATE focus_experiment_session s SET outcome='skipped',recorded_at=now()
         FROM focus_experiment e WHERE e.id=$1 AND s.experiment_id=e.id AND s.outcome IS NULL
           AND s.scheduled_day < (now() AT TIME ZONE e.time_zone)::date",
    )
    .bind(id)
    .execute(pool)
    .await?;
    detail(pool, id).await
}

fn summarize(sessions: &[Session], experiment: &Experiment) -> Summary {
    let phase_days = experiment.phase_days() as usize;
    let washout = experiment.washout_days() as usize;
    let analyzed = sessions
        .iter()
        .enumerate()
        .filter(|(index, _)| index % phase_days >= washout)
        .map(|(_, session)| session);
    let (a, b): (Vec<_>, Vec<_>) = analyzed.partition(|session| session.condition_a());
    let mut result = Summary {
        condition_a: outcomes(&a),
        condition_b: outcomes(&b),
        washout_sessions: experiment.pair_count as usize * 2 * washout,
        skipped_sessions: sessions
            .iter()
            .filter(|row| row.outcome.as_deref() == Some("skipped"))
            .count(),
        ..Default::default()
    };
    let mut differences = Vec::new();
    let (mut a_first, mut b_first) = (Vec::new(), Vec::new());
    for pair in sessions.chunks_exact(2 * phase_days) {
        let a_before_b = pair[0].condition_a();
        let (early, late) = pair.split_at(phase_days);
        let (a, b) = if a_before_b {
            (&early[washout..], &late[washout..])
        } else {
            (&late[washout..], &early[washout..])
        };
        let (a_scores, b_scores): (Option<Vec<_>>, Option<Vec<_>>) = (
            a.iter().map(Session::score).collect(),
            b.iter().map(Session::score).collect(),
        );
        let Some((a_scores, b_scores)) = a_scores.zip(b_scores) else {
            result.skipped_pairs += 1;
            continue;
        };
        result.breath_completions += a
            .iter()
            .filter(|row| row.outcome.as_deref() == Some("complete"))
            .count();
        result.quiet_completions += b
            .iter()
            .filter(|row| row.outcome.as_deref() == Some("complete"))
            .count();
        let diff =
            (a_scores.iter().sum::<f64>() - b_scores.iter().sum::<f64>()) / a_scores.len() as f64;
        differences.push(diff);
        if a_before_b {
            a_first.push(diff);
        } else {
            b_first.push(diff);
        }
    }
    result.complete_pairs = differences.len();
    result.paired_difference = mean(&differences);
    result.a_first = OrderSummary {
        pairs: a_first.len(),
        mean_difference: mean(&a_first),
    };
    result.b_first = OrderSummary {
        pairs: b_first.len(),
        mean_difference: mean(&b_first),
    };
    if result.complete_pairs == experiment.pair_count as usize {
        if let Some(inference) = crossover::infer(&differences) {
            result.exact_p = Some(inference.exact_p);
            result.exact_interval_95 = Some(inference.exact_interval_95);
            result.paired_block_interval_95 = inference.paired_block_interval_95;
        }
    }
    result
}

fn outcomes(sessions: &[&Session]) -> Outcomes {
    let scores: Vec<_> = sessions
        .iter()
        .filter_map(|session| session.score())
        .collect();
    let resumption: Vec<_> = sessions
        .iter()
        .filter_map(|session| session.resumption_seconds.map(f64::from))
        .collect();
    Outcomes {
        scored_days: scores.len(),
        completions: sessions
            .iter()
            .filter(|row| row.outcome.as_deref() == Some("complete"))
            .count(),
        mean: mean(&scores),
        resumption_observations: resumption.len(),
        mean_resumption_seconds: mean(&resumption),
    }
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}
