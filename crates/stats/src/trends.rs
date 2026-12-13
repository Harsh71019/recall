use serde::Serialize;
use std::collections::BTreeMap;

use super::{median, week_start};

const MINIMUM_DAYS: usize = 28;
const MINIMUM_WEEKS: usize = 6;
const MAXIMUM_DAYS: usize = 180;
const REPLICATES: usize = 500;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trend {
    pub slope_per_week: f64,
    pub interval_95: [f64; 2],
    pub days: usize,
    pub weeks: usize,
}

pub(crate) fn analyze_trend(daily: &[(i32, f64)]) -> Option<Trend> {
    let latest = &daily[daily.len().saturating_sub(MAXIMUM_DAYS)..];
    if latest.len() < MINIMUM_DAYS {
        return None;
    }
    let mut weeks = BTreeMap::<i32, Vec<_>>::new();
    for &(day, value) in latest {
        weeks.entry(week_start(day)).or_default().push((day, value));
    }
    let blocks = weeks.into_values().collect::<Vec<_>>();
    if blocks.len() < MINIMUM_WEEKS {
        return None;
    }
    let slope_per_week = theil_sen(latest)?;
    let mut sampled = Vec::with_capacity(latest.len());
    let mut intervals = Vec::with_capacity(REPLICATES);
    // Deterministic resampling makes an unchanged dataset report the same interval on refresh.
    let mut seed = 0xa2b7_0f13_c94d_4c63_u64;
    for _ in 0..REPLICATES {
        sampled.clear();
        for _ in &blocks {
            sampled.extend_from_slice(&blocks[crate::sample_index(&mut seed, blocks.len())]);
        }
        if let Some(slope) = theil_sen(&sampled) {
            intervals.push(slope);
        }
    }
    if intervals.len() < REPLICATES * 9 / 10 {
        return None;
    }
    intervals.sort_unstable_by(f64::total_cmp);
    let last = (intervals.len() - 1) as f64;
    let interval_95 = [
        intervals[(last * 0.025).floor() as usize],
        intervals[(last * 0.975).ceil() as usize],
    ];
    Some(Trend {
        slope_per_week,
        interval_95,
        days: latest.len(),
        weeks: blocks.len(),
    })
}

fn theil_sen(points: &[(i32, f64)]) -> Option<f64> {
    let mut slopes =
        Vec::with_capacity(points.len().saturating_mul(points.len().saturating_sub(1)) / 2);
    for (index, &(day, value)) in points.iter().enumerate() {
        for &(other_day, other_value) in &points[index + 1..] {
            if day != other_day {
                slopes.push((other_value - value) * 7.0 / f64::from(other_day - day));
            }
        }
    }
    (!slopes.is_empty()).then(|| median(&mut slopes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_linear_weekly_slope_and_minimum_data() {
        let days = (0..42)
            .map(|day| (day, f64::from(day) * 2.0))
            .collect::<Vec<_>>();
        assert!(analyze_trend(&days[..20]).is_none());
        let trend = analyze_trend(&days).unwrap();
        assert_eq!(trend.slope_per_week, 14.0);
        assert_eq!(trend.interval_95, [14.0, 14.0]);
    }
}
