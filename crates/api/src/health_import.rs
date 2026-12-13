//! Normalize the supported fields from a Shortcut or a daily Health Auto Export summary.
use std::collections::BTreeMap;

use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use recall_store::health::{Observation, Workout};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(untagged)]
pub enum Input {
    Shortcut(Shortcut),
    Export(Envelope),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shortcut {
    #[serde(default)]
    days: Vec<Daily>,
    #[serde(default)]
    workouts: Vec<ExportWorkout>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Daily {
    date: NaiveDate,
    observed_at: DateTime<FixedOffset>,
    wake_at: Option<DateTime<FixedOffset>>,
    sleep_minutes: Option<f64>,
    in_bed_minutes: Option<f64>,
    rem_minutes: Option<f64>,
    core_minutes: Option<f64>,
    deep_minutes: Option<f64>,
    awake_minutes: Option<f64>,
    exercise_minutes: Option<f64>,
    mindful_minutes: Option<f64>,
    resting_heart_rate_bpm: Option<f64>,
    hrv_sdnn_ms: Option<f64>,
}

#[derive(Deserialize)]
pub struct Envelope {
    data: Export,
}

#[derive(Deserialize)]
struct Export {
    #[serde(default)]
    metrics: Vec<ExportMetric>,
    #[serde(default)]
    workouts: Vec<ExportWorkout>,
}

#[derive(Deserialize)]
struct ExportMetric {
    name: String,
    units: String,
    data: Vec<Value>,
}

#[derive(Deserialize)]
struct ExportWorkout {
    id: Uuid,
    name: String,
    start: String,
    end: String,
    duration: f64,
}

pub struct Batch {
    pub source: &'static str,
    pub metrics: Vec<Observation>,
    pub workouts: Vec<Workout>,
}

type Rows = BTreeMap<(NaiveDate, &'static str), Observation>;
type Invalid = &'static str;

pub fn normalize(input: Input, now: DateTime<Utc>) -> Result<Batch, Invalid> {
    let mut rows = Rows::new();
    let (source, raw_workouts) = match input {
        Input::Shortcut(input) => {
            if input.days.len() > 366 {
                return Err("Send at most 366 daily records per import.");
            }
            for record in input.days {
                normalize_daily(&mut rows, record, now)?;
            }
            ("apple-health", input.workouts)
        }
        Input::Export(Envelope { data }) => {
            for metric in data.metrics {
                normalize_export_metric(&mut rows, metric, now)?;
            }
            ("health-auto-export", data.workouts)
        }
    };
    if raw_workouts.len() > 1000 || rows.len() > 4100 {
        return Err("The Health import contains too many records.");
    }
    let mut workouts = BTreeMap::new();
    for item in raw_workouts {
        let start = timestamp(&item.start)?;
        let end = timestamp(&item.end)?;
        let seconds = (end - start).num_milliseconds() as f64 / 1000.0;
        let kind = item.name.trim();
        if !valid_time(end.with_timezone(&Utc), now)
            || !(0.001..=86400.0).contains(&item.duration)
            || item.duration > seconds + 1.0
            || seconds <= 0.0
            || kind.is_empty()
            || kind.chars().count() > 100
            || kind.contains('\0')
        {
            return Err("Invalid workout duration, date, or name.");
        }
        workouts.insert(
            item.id,
            Workout {
                id: item.id,
                day: start.date_naive(),
                kind: kind.to_owned(),
                started_at: start.with_timezone(&Utc),
                ended_at: end.with_timezone(&Utc),
                duration_seconds: item.duration,
            },
        );
    }
    if rows.is_empty() && workouts.is_empty() {
        return Err("No supported daily health metrics or workouts were found.");
    }
    Ok(Batch {
        source,
        metrics: rows.into_values().collect(),
        workouts: workouts.into_values().collect(),
    })
}

fn normalize_daily(rows: &mut Rows, row: Daily, now: DateTime<Utc>) -> Result<(), Invalid> {
    let observed = row.observed_at.with_timezone(&Utc);
    if !valid_time(observed, now)
        || row.date > row.observed_at.date_naive()
        || row
            .wake_at
            .is_some_and(|wake| wake.date_naive() != row.date || wake > row.observed_at)
    {
        return Err("Use the local day and a valid observation and wake timestamp.");
    }

    for (name, value, max) in [
        ("sleepMinutes", row.sleep_minutes, 1440.0),
        ("inBedMinutes", row.in_bed_minutes, 1440.0),
        ("remMinutes", row.rem_minutes, 1440.0),
        ("coreMinutes", row.core_minutes, 1440.0),
        ("deepMinutes", row.deep_minutes, 1440.0),
        ("awakeMinutes", row.awake_minutes, 1440.0),
        ("exerciseMinutes", row.exercise_minutes, 1440.0),
        ("mindfulMinutes", row.mindful_minutes, 1440.0),
        ("restingHeartRateBpm", row.resting_heart_rate_bpm, 300.0),
        ("hrvSdnnMs", row.hrv_sdnn_ms, 2000.0),
    ] {
        if let Some(value) = value {
            put_quantity(rows, row.date, name, value, max, observed)?;
        }
    }
    if let Some(wake) = row.wake_at {
        put(
            rows,
            row.date,
            "wakeAt",
            json!(wake.with_timezone(&Utc)),
            observed,
        )?;
    }
    Ok(())
}

fn normalize_export_metric(
    rows: &mut Rows,
    metric: ExportMetric,
    now: DateTime<Utc>,
) -> Result<(), Invalid> {
    let (name, max, factor) = match metric.name.as_str() {
        "sleep_analysis" => {
            let factor = match metric.units.as_str() {
                "hr" | "h" | "hours" => 60.0,
                _ => return Err("Use hours for summarized sleep data."),
            };
            for row in metric.data {
                export_sleep(rows, row, factor, now)?;
            }
            return Ok(());
        }
        "apple_exercise_time" => ("exerciseMinutes", 1440.0, duration_factor(&metric.units)?),
        "mindful_minutes" => ("mindfulMinutes", 1440.0, duration_factor(&metric.units)?),
        "resting_heart_rate" if matches!(metric.units.as_str(), "count/min" | "bpm") => {
            ("restingHeartRateBpm", 300.0, 1.0)
        }
        "heart_rate_variability" if metric.units == "ms" => ("hrvSdnnMs", 2000.0, 1.0),
        "resting_heart_rate" | "heart_rate_variability" => {
            return Err("Use bpm for resting heart rate and ms for HRV.");
        }
        _ => return Ok(()),
    };
    let mut days = std::collections::BTreeSet::new();
    for row in metric.data {
        let sample = timestamp(string(&row, "date")?)?;
        let observed = sample.with_timezone(&Utc);
        if !valid_time(observed, now) || !days.insert(sample.date_naive()) {
            return Err("Select summarized Health metrics grouped by day.");
        }
        let quantity = number(&row, "qty")?
            .or(number(&row, "Avg")?)
            .ok_or("A summarized metric is missing its quantity.")?;
        put_quantity(
            rows,
            sample.date_naive(),
            name,
            quantity * factor,
            max,
            observed,
        )?;
    }
    Ok(())
}

fn export_sleep(
    rows: &mut Rows,
    row: Value,
    factor: f64,
    now: DateTime<Utc>,
) -> Result<(), Invalid> {
    if row.get("value").is_some() {
        return Err("Enable Summarize Data for sleep exports.");
    }
    let timestamp_text = match row.get("sleepEnd") {
        Some(Value::String(text)) => text,
        Some(value) if !value.is_null() => return Err("Invalid sleep end."),
        _ => string(&row, "date")?,
    };
    let end = timestamp(timestamp_text)?;
    let observed = end.with_timezone(&Utc);
    if !valid_time(observed, now) {
        return Err("Invalid sleep date.");
    }
    let stages = [
        number(&row, "asleep")?,
        number(&row, "rem")?,
        number(&row, "core")?,
        number(&row, "deep")?,
    ];
    let total = number(&row, "totalSleep")?.or_else(|| {
        stages
            .iter()
            .any(Option::is_some)
            .then(|| stages.iter().flatten().sum())
    });
    for (key, quantity) in [
        ("sleepMinutes", total),
        ("inBedMinutes", number(&row, "inBed")?),
        ("remMinutes", stages[1]),
        ("coreMinutes", stages[2]),
        ("deepMinutes", stages[3]),
        ("awakeMinutes", number(&row, "awake")?),
    ] {
        if let Some(quantity) = quantity {
            put_quantity(
                rows,
                end.date_naive(),
                key,
                quantity * factor,
                1440.0,
                observed,
            )?;
        }
    }
    if row.get("sleepEnd").is_some_and(|value| !value.is_null()) {
        put(rows, end.date_naive(), "wakeAt", json!(observed), observed)?;
    }
    Ok(())
}

fn valid_time(time: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    time.timestamp() >= 0 && time <= now + chrono::Duration::minutes(10)
}

fn put_quantity(
    rows: &mut Rows,
    day: NaiveDate,
    metric: &'static str,
    value: f64,
    max: f64,
    observed_at: DateTime<Utc>,
) -> Result<(), Invalid> {
    if !(0.0..=max).contains(&value) || (metric == "restingHeartRateBpm" && value == 0.0) {
        return Err("A health quantity falls outside the supported range.");
    }
    put(rows, day, metric, json!(value), observed_at)
}

fn put(
    rows: &mut Rows,
    day: NaiveDate,
    metric: &'static str,
    value: Value,
    observed_at: DateTime<Utc>,
) -> Result<(), Invalid> {
    if let Some(old) = rows.get(&(day, metric)) {
        if old.observed_at > observed_at {
            return Ok(());
        }
        if old.observed_at == observed_at && old.value != value {
            return Err("The import contains conflicting values for a daily metric.");
        }
    }
    rows.insert(
        (day, metric),
        Observation {
            day,
            metric,
            value,
            observed_at,
        },
    );
    Ok(())
}

fn timestamp(value: &str) -> Result<DateTime<FixedOffset>, Invalid> {
    DateTime::parse_from_rfc3339(value)
        .or_else(|_| DateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S %z"))
        .map_err(|_| "Use a timestamp with a timezone offset.")
}

fn duration_factor(units: &str) -> Result<f64, Invalid> {
    match units {
        "min" | "minutes" => Ok(1.0),
        "s" | "sec" => Ok(1.0 / 60.0),
        "hr" | "h" | "hours" => Ok(60.0),
        _ => Err("Unsupported time unit in Health export."),
    }
}

fn string<'a>(row: &'a Value, key: &str) -> Result<&'a str, Invalid> {
    row.get(key)
        .and_then(Value::as_str)
        .ok_or("A Health export timestamp is missing.")
}

fn number(row: &Value, key: &str) -> Result<Option<f64>, Invalid> {
    match row.get(key) {
        Some(value) if !value.is_null() => value
            .as_f64()
            .map(Some)
            .ok_or("Invalid numeric field in Health export."),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_sleep_uses_wake_day_and_excludes_awake_time() {
        let input = serde_json::from_value(json!({"data":{"metrics":[{
            "name":"sleep_analysis","units":"hr","data":[{
                "date":"2026-12-11 00:00:00 -0500","sleepEnd":"2026-12-12 06:30:00 -0500",
                "asleep":1.0,"core":4.0,"deep":1.0,"rem":1.5,"awake":0.5
            }]
        }]}}))
        .unwrap();
        let now = "2026-12-12T15:00:00Z".parse().unwrap();
        let batch = normalize(input, now).ok().unwrap();
        let sleep = batch
            .metrics
            .iter()
            .find(|row| row.metric == "sleepMinutes")
            .unwrap();
        assert_eq!(sleep.value, json!(450.0));
        assert_eq!(sleep.day.to_string(), "2026-12-12");
        let wake = batch
            .metrics
            .iter()
            .find(|row| row.metric == "wakeAt")
            .unwrap();
        assert_eq!(wake.value, json!("2026-12-12T11:30:00Z"));
    }

    #[test]
    fn rejects_ambiguous_duplicate_daily_metric_samples() {
        let input = serde_json::from_value(json!({"data":{"metrics":[{
            "name":"mindful_minutes","units":"min","data":[
                {"date":"2026-12-12 08:00:00 +0530","qty":5},
                {"date":"2026-12-12 09:00:00 +0530","qty":8}
            ]
        }]}}))
        .unwrap();
        assert!(normalize(input, "2026-12-12T15:00:00Z".parse().unwrap()).is_err());
    }
}
