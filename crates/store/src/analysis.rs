use std::collections::BTreeMap;

use chrono::{DateTime, Days, NaiveDate, Timelike, Utc};
use recall_metrics::{Score, Trials};
use recall_stats::{
    Analysis, Improvement, Observation,
    association::{self, Estimate, MINIMUM_DAYS, Pair},
    repeatability::{self, Repeatability},
};
use serde::{Deserialize, Serialize};
use sqlx::{PgPool, types::Json};
use uuid::Uuid;

use crate::{StoreError, health::TestContext};

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Metric {
    pub id: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub split_supported: bool,
    #[serde(skip)]
    direction: Improvement,
}

impl Metric {
    const fn new(
        id: &'static str,
        label: &'static str,
        unit: &'static str,
        direction: Improvement,
        split_supported: bool,
    ) -> Self {
        Self {
            id,
            label,
            unit,
            direction,
            split_supported,
        }
    }
}

const PVT_METRICS: &[Metric] = &[
    Metric::new(
        "speed",
        "Mean reciprocal response time",
        "s⁻¹",
        Improvement::Higher,
        true,
    ),
    Metric::new("lapses", "Lapses", "lapses", Improvement::Lower, true),
    Metric::new(
        "false-starts",
        "False starts",
        "false starts",
        Improvement::Lower,
        false,
    ),
];
const SART_METRICS: &[Metric] = &[
    Metric::new(
        "commission",
        "Commission errors",
        "errors",
        Improvement::Lower,
        true,
    ),
    Metric::new("omission", "Omissions", "errors", Improvement::Lower, true),
    Metric::new(
        "go-rt",
        "Mean Go response time",
        "ms",
        Improvement::Lower,
        true,
    ),
    Metric::new(
        "go-cv",
        "Go response time variation",
        "%",
        Improvement::Lower,
        false,
    ),
];
const SPAN_METRICS: &[Metric] = &[
    Metric::new(
        "forward-span",
        "Longest forward span",
        "digits",
        Improvement::Higher,
        false,
    ),
    Metric::new(
        "forward-correct",
        "Forward trials correct",
        "trials",
        Improvement::Higher,
        true,
    ),
    Metric::new(
        "backward-span",
        "Longest backward span",
        "digits",
        Improvement::Higher,
        false,
    ),
    Metric::new(
        "backward-correct",
        "Backward trials correct",
        "trials",
        Improvement::Higher,
        true,
    ),
];

const NBACK_METRICS: &[Metric] = &[
    Metric::new(
        "d-prime",
        "Sensitivity (d′)",
        "d′",
        Improvement::Higher,
        true,
    ),
    Metric::new(
        "false-alarms",
        "False alarms",
        "responses",
        Improvement::Lower,
        true,
    ),
    Metric::new(
        "hit-rt",
        "Mean response time on matches",
        "ms",
        Improvement::Lower,
        true,
    ),
];

fn metrics(protocol: &str) -> &'static [Metric] {
    match protocol {
        "pvt-b-v1" | "pvt-10-v1" => PVT_METRICS,
        "sart-v1" => SART_METRICS,
        "digit-span-v1" => SPAN_METRICS,
        "n-back-v1" => NBACK_METRICS,
        _ => &[],
    }
}

fn tier(hz: f32) -> i32 {
    const TIERS: &[i32] = &[
        24, 25, 30, 40, 45, 48, 50, 60, 72, 75, 80, 85, 90, 96, 100, 110, 120, 144, 165, 180, 200,
        240, 300, 360, 480,
    ];
    TIERS
        .iter()
        .copied()
        .min_by(|left, right| {
            (*left as f32 - hz)
                .abs()
                .total_cmp(&(*right as f32 - hz).abs())
        })
        .filter(|value| (*value as f32 - hz).abs() <= (hz * 0.03).max(1.0))
        .unwrap_or_else(|| hz.round() as i32)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cohort {
    pub protocol: String,
    pub device_id: Uuid,
    pub refresh_tier: i32,
    pub valid_sessions: usize,
    pub reference_sessions: usize,
    pub interruptions: usize,
    pub metrics: &'static [Metric],
}

#[derive(sqlx::FromRow)]
struct Capture {
    protocol: String,
    device_id: Uuid,
    measured_hz: f32,
    valid: bool,
    reference: bool,
}

pub async fn cohorts(pool: &PgPool) -> Result<Vec<Cohort>, StoreError> {
    let readings: Vec<Capture> = sqlx::query_as(
        "SELECT protocol,device_id,measured_hz,invalid_reason IS NULL AS valid,
                coalesce(context->>'stableReference'='true',false) AS reference FROM attention_session
         UNION ALL SELECT protocol,device_id,measured_hz,invalid_reason IS NULL,
                          coalesce(context->>'stableReference'='true',false) FROM battery_assessment",
    ).fetch_all(pool).await?;
    let mut groups = BTreeMap::<_, Cohort>::new();
    for row in readings {
        let hz = tier(row.measured_hz);
        let group = groups
            .entry((row.protocol.clone(), row.device_id, hz))
            .or_insert_with(|| Cohort {
                metrics: metrics(&row.protocol),
                protocol: row.protocol,
                device_id: row.device_id,
                refresh_tier: hz,
                valid_sessions: 0,
                reference_sessions: 0,
                interruptions: 0,
            });
        if row.valid && row.reference {
            group.reference_sessions += 1;
        } else if row.valid {
            group.valid_sessions += 1;
        } else {
            group.interruptions += 1;
        }
    }
    Ok(groups.into_values().collect())
}

#[derive(sqlx::FromRow)]
struct PvtRow {
    measured_hz: f32,
    recorded_at: i64,
    context: Option<Json<TestContext>>,
    mean_inverse_rt: Option<f64>,
    lapses: i32,
    false_starts: i32,
    raw: Option<Json<Vec<PvtTrial>>>,
}

#[derive(Deserialize)]
struct PvtTrial {
    stimulus: f64,
    response: Option<f64>,
}

#[derive(sqlx::FromRow)]
struct BatteryRow {
    measured_hz: f32,
    recorded_at: i64,
    context: Option<Json<TestContext>>,
    score: Json<Score>,
    raw: Option<Json<Trials>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Series {
    pub algorithm: &'static str,
    pub metric: Metric,
    pub analysis: Analysis,
    pub learning_association: LearningAssociation,
    pub reference: ReferenceSummary,
}

pub struct Inputs {
    metric: Metric,
    observations: Vec<Observation>,
    contexts: Vec<Option<Covariates>>,
    effort: BTreeMap<i32, f64>,
    references: Vec<(Observation, Option<bool>)>,
}

struct Covariates {
    sleep_minutes: f64,
    caffeine: bool,
    local_hour: f64,
    exercise_minutes: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LearningAssociation {
    state: &'static str,
    minimum_days: usize,
    tested_days: usize,
    paired_days: usize,
    missing_context: usize,
    missing_learning: usize,
    estimate: Option<Estimate>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceSummary {
    captures: usize,
    baseline_ready: bool,
    excluded: usize,
    conditions: Vec<ReferenceCondition>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReferenceCondition {
    caffeine: bool,
    results: Repeatability,
}

enum CaptureKind {
    Routine(Option<Covariates>),
    Reference(Option<bool>),
}

impl Inputs {
    pub fn analyze(self, today: NaiveDate) -> Series {
        let analysis = recall_stats::analyze(&self.observations, self.metric.direction);
        let learning_association = learning_association(&analysis, &self.contexts, &self.effort);
        let reference = reference_summary(
            &analysis,
            &self.references,
            day_number(today).expect("valid epoch day"),
        );
        Series {
            algorithm: "practice-huber-v1",
            metric: self.metric,
            analysis,
            learning_association,
            reference,
        }
    }
}

pub async fn inputs(
    pool: &PgPool,
    protocol: &str,
    device: Uuid,
    hz: i32,
    metric: &str,
    study_zone: &str,
) -> Result<Inputs, StoreError> {
    let metric = *metrics(protocol)
        .iter()
        .find(|item| item.id == metric)
        .ok_or(StoreError::Missing)?;
    let rows: Vec<_> = if matches!(protocol, "pvt-b-v1" | "pvt-10-v1") {
        let rows: Vec<PvtRow> = sqlx::query_as(
            "SELECT s.measured_hz,s.recorded_at,s.context,s.mean_inverse_rt,s.lapses,s.false_starts,
                CASE WHEN $3 AND coalesce(s.context->>'stableReference','false') <> 'true' THEN (
                    SELECT jsonb_agg(jsonb_build_object('stimulus',t.stimulus_at_ms,'response',t.response_at_ms) ORDER BY t.seq)
                    FROM attention_trial t WHERE t.session_id=s.id AND t.stimulus_at_ms IS NOT NULL
                ) END AS raw
             FROM attention_session s WHERE s.protocol=$1 AND s.device_id=$2 AND s.invalid_reason IS NULL
             ORDER BY COALESCE((s.context->>'startedAt')::timestamptz,to_timestamp(s.recorded_at::double precision/1000)),s.id",
        ).bind(protocol).bind(device).bind(metric.split_supported).fetch_all(pool).await?;
        let threshold = if protocol == "pvt-b-v1" { 355.0 } else { 500.0 };
        rows.into_iter()
            .filter(|row| tier(row.measured_hz) == hz)
            .filter_map(|row| {
                let value = match metric.id {
                    "speed" => row.mean_inverse_rt?,
                    "lapses" => f64::from(row.lapses),
                    _ => f64::from(row.false_starts),
                };
                let halves = row
                    .raw
                    .as_ref()
                    .and_then(|raw| pvt_halves(&raw.0, metric.id, threshold));
                observation(row.recorded_at, row.context.as_deref(), value, halves)
            })
            .collect()
    } else {
        let rows: Vec<BatteryRow> = sqlx::query_as(
            "SELECT measured_hz,recorded_at,context,score,CASE WHEN $3 AND coalesce(context->>'stableReference','false') <> 'true' THEN trial_log END AS raw
             FROM battery_assessment WHERE protocol=$1 AND device_id=$2 AND invalid_reason IS NULL
             ORDER BY COALESCE((context->>'startedAt')::timestamptz,to_timestamp(recorded_at::double precision/1000)),id",
        ).bind(protocol).bind(device).bind(metric.split_supported).fetch_all(pool).await?;
        rows.into_iter()
            .filter(|row| tier(row.measured_hz) == hz)
            .filter_map(|row| {
                let value = battery_value(&row.score.0, metric.id)?;
                let halves = row
                    .raw
                    .as_ref()
                    .and_then(|raw| battery_halves(&raw.0, metric.id));
                observation(row.recorded_at, row.context.as_deref(), value, halves)
            })
            .collect()
    };
    let (mut observations, mut contexts, mut references) = (Vec::new(), Vec::new(), Vec::new());
    for (observation, kind) in rows {
        match kind {
            CaptureKind::Routine(context) => {
                observations.push(observation);
                contexts.push(context);
            }
            CaptureKind::Reference(caffeine) => references.push((observation, caffeine)),
        }
    }
    let effort = if !observations.is_empty() {
        let first = observations
            .iter()
            .map(|row| row.day)
            .min()
            .and_then(naive_day);
        let last = observations
            .iter()
            .map(|row| row.day)
            .max()
            .and_then(naive_day);
        if let Some((first, last)) = first.zip(last) {
            logged_effort(pool, first - Days::new(1), last - Days::new(1), study_zone).await?
        } else {
            BTreeMap::new()
        }
    } else {
        BTreeMap::new()
    };
    Ok(Inputs {
        metric,
        observations,
        contexts,
        effort,
        references,
    })
}

fn observation(
    recorded_at: i64,
    context: Option<&TestContext>,
    value: f64,
    halves: Option<[f64; 2]>,
) -> Option<(Observation, CaptureKind)> {
    if !value.is_finite() {
        return None;
    }
    let day = context.map(|context| context.day).or_else(|| {
        DateTime::<Utc>::from_timestamp_millis(recorded_at).map(|time| time.date_naive())
    })?;
    let day = day_number(day)?;
    let anchor = context.is_none_or(|context| {
        !context.sleep_minutes.is_some_and(|minutes| minutes < 360.0)
            && !context
                .wake_at
                .is_some_and(|wake| (context.started_at - wake).num_seconds() < 1200)
    });
    let observation = Observation {
        day,
        value,
        anchor,
        halves,
    };
    if let Some(context) = context.filter(|context| context.stable_reference) {
        let caffeine = context.caffeine_before_test.filter(|_| {
            context
                .sleep_minutes
                .is_some_and(|minutes| minutes >= 360.0)
                && context.wake_at.is_some_and(|wake| {
                    (1800..=5400).contains(&(context.started_at - wake).num_seconds())
                })
        });
        return Some((observation, CaptureKind::Reference(caffeine)));
    }
    let covariates = context.and_then(|context| {
        let local = context.started_at
            + chrono::Duration::minutes(i64::from(context.local_offset_minutes?));
        Some(Covariates {
            sleep_minutes: context.sleep_minutes?,
            caffeine: context.caffeine_before_test?,
            local_hour: f64::from(local.num_seconds_from_midnight()) / 3600.0,
            exercise_minutes: context.exercise_minutes?,
        })
    });
    Some((observation, CaptureKind::Routine(covariates)))
}

fn pvt_halves(raw: &[PvtTrial], metric: &str, lapse_threshold: f64) -> Option<[f64; 2]> {
    let mut halves = [(0.0, 0_usize); 2];
    for (index, trial) in raw.iter().enumerate() {
        let rt = trial.response.map(|response| response - trial.stimulus);
        let sample = match metric {
            "speed" => rt.filter(|ms| *ms >= 100.0).map(|ms| 1000.0 / ms),
            "lapses" => match rt {
                None => Some(1.0),
                Some(ms) if ms >= 100.0 => Some(f64::from(ms >= lapse_threshold)),
                _ => None,
            },
            _ => None,
        };
        if let Some(value) = sample {
            halves[index % 2].0 += value;
            halves[index % 2].1 += 1;
        }
    }
    rate_halves(halves)
}

fn battery_value(score: &Score, metric: &str) -> Option<f64> {
    match (score, metric) {
        (
            Score::Sart {
                commission_errors, ..
            },
            "commission",
        ) => Some(*commission_errors as f64),
        (
            Score::Sart {
                omission_errors, ..
            },
            "omission",
        ) => Some(*omission_errors as f64),
        (Score::Sart { mean_go_rt_ms, .. }, "go-rt") => *mean_go_rt_ms,
        (Score::Sart { go_rt_cv, .. }, "go-cv") => go_rt_cv.map(|value| value * 100.0),
        (Score::DigitSpan { forward, .. }, "forward-span") => {
            Some(forward.max_correct_span.unwrap_or(0) as f64)
        }
        (Score::DigitSpan { backward, .. }, "backward-span") => {
            Some(backward.max_correct_span.unwrap_or(0) as f64)
        }
        (Score::DigitSpan { forward, .. }, "forward-correct") => {
            Some(forward.correct_trials as f64)
        }
        (Score::DigitSpan { backward, .. }, "backward-correct") => {
            Some(backward.correct_trials as f64)
        }
        (Score::NBack { d_prime, .. }, "d-prime") => Some(*d_prime),
        (Score::NBack { false_alarms, .. }, "false-alarms") => Some(*false_alarms as f64),
        (Score::NBack { mean_hit_rt_ms, .. }, "hit-rt") => *mean_hit_rt_ms,
        _ => None,
    }
}

fn battery_halves(raw: &Trials, metric: &str) -> Option<[f64; 2]> {
    match raw {
        Trials::Sart(trials) => {
            let mut halves = [(0.0, 0); 2];
            let mut index = 0;
            for trial in trials
                .iter()
                .filter(|trial| (trial.digit == 3) == (metric == "commission"))
            {
                let value = match metric {
                    "commission" => Some(f64::from(trial.response_ms.is_some())),
                    "omission" => Some(f64::from(trial.response_ms.is_none())),
                    "go-rt" => trial.response_ms.map(|response| response - trial.onset_ms),
                    _ => None,
                };
                if let Some(value) = value {
                    halves[index % 2].0 += value;
                    halves[index % 2].1 += 1;
                }
                index += 1;
            }
            rate_halves(halves)
        }
        Trials::DigitSpan(trials) => {
            let backward = metric == "backward-correct";
            let mut halves = [(0.0, 0); 2];
            for (index, trial) in trials
                .iter()
                .filter(|trial| trial.backward == backward)
                .enumerate()
            {
                let correct = if backward {
                    trial.digits.bytes().rev().eq(trial.response.bytes())
                } else {
                    trial.digits == trial.response
                };
                halves[index % 2].0 += f64::from(correct);
                halves[index % 2].1 += 1;
            }
            rate_halves(halves)
        }
        Trials::NBack(trials) => nback_halves(trials, metric),
    }
}

/// Odd/even halves over scorable 2-back trials. False alarms are scaled to the
/// full non-target count so each half estimates the whole-session value.
fn nback_halves(trials: &[recall_metrics::NBackTrial], metric: &str) -> Option<[f64; 2]> {
    let scorable: Vec<_> = (recall_metrics::NBACK_N..trials.len())
        .map(|index| (recall_metrics::nback_target(trials, index), &trials[index]))
        .collect();
    let half = |parity: usize| -> Option<f64> {
        let items = scorable
            .iter()
            .enumerate()
            .filter(|(index, _)| index % 2 == parity)
            .map(|(_, item)| *item);
        let [hits, misses, false_alarms, rejections] = recall_metrics::nback_counts(items.clone());
        match metric {
            "d-prime" => (hits + misses > 0 && false_alarms + rejections > 0).then(|| {
                recall_metrics::d_prime(
                    hits,
                    hits + misses,
                    false_alarms,
                    false_alarms + rejections,
                )
            }),
            "false-alarms" => (false_alarms + rejections > 0).then(|| false_alarms as f64 * 2.0),
            "hit-rt" => {
                let rts: Vec<f64> = items
                    .filter(|(target, _)| *target)
                    .filter_map(|(_, trial)| {
                        trial.response_ms.map(|response| response - trial.onset_ms)
                    })
                    .collect();
                (!rts.is_empty()).then(|| rts.iter().sum::<f64>() / rts.len() as f64)
            }
            _ => None,
        }
    };
    Some([half(0)?, half(1)?])
}

fn rate_halves([(a, na), (b, nb)]: [(f64, usize); 2]) -> Option<[f64; 2]> {
    (na > 0 && nb > 0).then(|| [a / na as f64, b / nb as f64])
}

fn day_number(day: NaiveDate) -> Option<i32> {
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).expect("valid Unix epoch");
    i32::try_from((day - epoch).num_days()).ok()
}

fn naive_day(day: i32) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(1970, 1, 1)?.checked_add_signed(chrono::Duration::days(i64::from(day)))
}

async fn logged_effort(
    pool: &PgPool,
    first: NaiveDate,
    last: NaiveDate,
    zone: &str,
) -> Result<BTreeMap<i32, f64>, StoreError> {
    let rows: Vec<(NaiveDate, f64)> = sqlx::query_as(
        "WITH bounds AS (
           SELECT (extract(epoch FROM ($1::date::timestamp AT TIME ZONE $3))*1000)::bigint AS start,
                  (extract(epoch FROM (($2::date+1)::timestamp AT TIME ZONE $3))*1000)::bigint AS finish
         ), study AS (
           SELECT (to_timestamp(s.recorded_at::double precision/1000) AT TIME ZONE $3)::date AS day,
                  sum(s.minutes)::double precision AS minutes
           FROM study_session s CROSS JOIN bounds b
           WHERE s.minutes IS NOT NULL AND s.recorded_at>=b.start AND s.recorded_at<b.finish
           GROUP BY 1
         ), focus AS (
           SELECT (to_timestamp(coalesce(f.finished_at,f.ends_at)::double precision/1000) AT TIME ZONE $3)::date AS day,
                  sum(a.seconds)::double precision/60 AS minutes
           FROM practice_attempt a JOIN focus_block f ON f.id=a.block_id CROSS JOIN bounds b
           WHERE coalesce(f.finished_at,f.ends_at)>=b.start AND coalesce(f.finished_at,f.ends_at)<b.finish
           GROUP BY 1
         ), manual AS (
           SELECT day,(data->>'learningMinutes')::double precision AS minutes
           FROM lever_log WHERE day BETWEEN $1 AND $2 AND jsonb_typeof(data->'learningMinutes')='number'
         )
         SELECT day,coalesce(manual.minutes,study.minutes,focus.minutes) AS minutes
         FROM manual FULL JOIN study USING(day) FULL JOIN focus USING(day)",
    ).bind(first).bind(last).bind(zone).fetch_all(pool).await?;
    Ok(rows
        .into_iter()
        .filter_map(|(date, value)| {
            (0.0..=1440.0)
                .contains(&value)
                .then_some(day_number(date).map(|day| (day, value)))
                .flatten()
        })
        .collect())
}

fn learning_association(
    analysis: &Analysis,
    contexts: &[Option<Covariates>],
    effort: &BTreeMap<i32, f64>,
) -> LearningAssociation {
    let mut summary = LearningAssociation {
        state: "baselinePending",
        minimum_days: MINIMUM_DAYS,
        tested_days: 0,
        paired_days: 0,
        missing_context: 0,
        missing_learning: 0,
        estimate: None,
    };
    let Some(baseline) = analysis.baseline.as_ref() else {
        return summary;
    };
    let baseline_day = analysis.points[baseline.last_session - 1].day;
    let mut days = BTreeMap::new();
    for (row, context) in analysis.points.iter().zip(contexts) {
        if row.day > baseline_day && row.session > baseline.last_session {
            days.entry(row.day).or_insert((row, context));
        }
    }
    summary.tested_days = days.len();
    let mut pairs = Vec::new();
    for (day, (row, context)) in days {
        let learning = effort.get(&(day - 1));
        summary.missing_context += usize::from(context.is_none());
        summary.missing_learning += usize::from(learning.is_none());
        if let (Some(score), Some(context), Some(learning)) = (row.adjusted, context, learning) {
            pairs.push(Pair {
                day,
                score,
                learning_minutes: *learning,
                sleep_minutes: context.sleep_minutes,
                caffeine: context.caffeine,
                local_hour: context.local_hour,
                exercise_minutes: context.exercise_minutes,
            });
        }
    }
    summary.paired_days = pairs.len();
    if pairs.len() < MINIMUM_DAYS {
        summary.state = "collecting";
        return summary;
    }
    summary.estimate = association::estimate(&pairs);
    summary.state = if summary.estimate.is_some() {
        "estimated"
    } else {
        "insufficientVariation"
    };
    summary
}

fn reference_summary(
    analysis: &Analysis,
    references: &[(Observation, Option<bool>)],
    today: i32,
) -> ReferenceSummary {
    let mut summary = ReferenceSummary {
        captures: references.len(),
        baseline_ready: false,
        excluded: 0,
        conditions: Vec::new(),
    };
    let Some(baseline) = &analysis.baseline else {
        return summary;
    };
    summary.baseline_ready = true;
    let baseline_day = analysis.points[baseline.last_session - 1].day;
    let mut groups = BTreeMap::<bool, BTreeMap<i32, f64>>::new();
    for (row, caffeine) in references {
        if let Some(caffeine) = caffeine.filter(|_| row.day > baseline_day && row.day <= today) {
            groups
                .entry(caffeine)
                .or_default()
                .entry(row.day)
                .or_insert(row.value);
        } else {
            summary.excluded += 1;
        }
    }
    summary.conditions = groups
        .into_iter()
        .map(|(caffeine, values)| ReferenceCondition {
            caffeine,
            results: repeatability::measure(&values.into_iter().collect::<Vec<_>>(), today),
        })
        .collect();
    summary
}
