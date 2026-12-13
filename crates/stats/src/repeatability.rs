use std::collections::BTreeMap;

use serde::Serialize;

use crate::{average, week_start};

const MINIMUM_DAYS: usize = 14;
const MINIMUM_DAILY_PAIRS: usize = 10;
const TRAINING_WEEKS: i32 = 24;
const MINIMUM_TRAINING_PAIRS: usize = 16;
const MINIMUM_HELD_OUT_PAIRS: usize = 20;
const DAYS_PER_WEEK: i32 = 7;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repeatability {
    pub days: usize,
    pub minimum_days: usize,
    pub adjacent_pairs: usize,
    pub daily_spread: Option<f64>,
    pub adjacent_difference_spread: Option<f64>,
    pub mean_adjacent_difference: Option<f64>,
    pub weekly: Option<WeeklyValidation>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeeklyValidation {
    pub status: &'static str,
    pub holdout_start_day: i32,
    pub training_pairs: usize,
    pub minimum_training_pairs: usize,
    pub held_out_pairs: usize,
    pub minimum_held_out_pairs: usize,
    pub outside: Option<usize>,
    pub coverage: Option<f64>,
    pub false_alert_interval_95: Option<[f64; 2]>,
    pub validated_half_width: Option<f64>,
}

// Sorted, unique days from one comparable reference condition.
pub fn measure(daily: &[(i32, f64)], today: i32) -> Repeatability {
    let values: Vec<_> = daily.iter().map(|&(_, value)| value).collect();
    let differences: Vec<_> = daily
        .windows(2)
        .filter(|rows| rows[1].0 - rows[0].0 == 1)
        .map(|rows| rows[1].1 - rows[0].1)
        .collect();
    let daily_spread = spread(&values, MINIMUM_DAYS);
    let adjacent_difference_spread = spread(&differences, MINIMUM_DAILY_PAIRS);
    Repeatability {
        days: values.len(),
        minimum_days: MINIMUM_DAYS,
        adjacent_pairs: differences.len(),
        daily_spread,
        adjacent_difference_spread,
        mean_adjacent_difference: adjacent_difference_spread.map(|_| average(&differences)),
        weekly: weekly_validation(daily, today),
    }
}

fn spread(values: &[f64], minimum: usize) -> Option<f64> {
    if values.len() < minimum {
        return None;
    }
    let center = average(values);
    let variance = values
        .iter()
        .map(|value| (value - center).powi(2))
        .sum::<f64>()
        / (values.len() - 1) as f64;
    Some(variance.sqrt())
}

fn weekly_validation(daily: &[(i32, f64)], today: i32) -> Option<WeeklyValidation> {
    let first_week = week_start(daily.first()?.0);
    let holdout_start = first_week + TRAINING_WEEKS * DAYS_PER_WEEK;
    let current_week = week_start(today);
    let mut sums = BTreeMap::<_, (f64, usize)>::new();
    for &(day, score) in daily {
        let week = week_start(day);
        if week < current_week {
            let entry = sums.entry(week).or_default();
            entry.0 += score;
            entry.1 += 1;
        }
    }
    let means: BTreeMap<_, _> = sums
        .into_iter()
        .filter(|(_, (_, n))| *n >= 4)
        .map(|(week, (sum, n))| (week, sum / n as f64))
        .collect();
    let mut training = Vec::new();
    let mut held_out = Vec::new();
    for (&week, &mean) in &means {
        let next_week = week + DAYS_PER_WEEK;
        let Some(next) = means.get(&next_week) else {
            continue;
        };
        let diff = (*next - mean).abs();
        if next_week < holdout_start {
            training.push(diff);
        } else if week >= holdout_start && (week - holdout_start) % (2 * DAYS_PER_WEEK) == 0 {
            held_out.push((week, diff));
        }
    }
    // The empirical quantile is the limit of repeatedly resampling these adjacent 14-day blocks.
    // Only the training blocks determine the candidate threshold.
    training.sort_unstable_by(f64::total_cmp);
    let candidate = (training.len() >= MINIMUM_TRAINING_PAIRS)
        .then(|| training[((0.95 * training.len() as f64).ceil() as usize) - 1])
        .filter(|width| *width > 0.0);
    let outside = candidate
        .filter(|_| !held_out.is_empty())
        .map(|limit| held_out.iter().filter(|(_, diff)| *diff > limit).count());
    let coverage = outside.map(|count| 1.0 - count as f64 / held_out.len() as f64);
    let false_alert_interval_95 = outside
        .zip(candidate)
        .map(|(count, limit)| uncertainty(count, &held_out, limit));
    let validated = held_out.len() >= MINIMUM_HELD_OUT_PAIRS
        && coverage.is_some_and(|coverage| coverage >= 0.95)
        && false_alert_interval_95.is_some_and(|interval| interval[1] <= 0.15);
    let status = if validated {
        "passed"
    } else if training.len() < MINIMUM_TRAINING_PAIRS {
        "training"
    } else if candidate.is_none() {
        "zeroSpread"
    } else if held_out.len() < MINIMUM_HELD_OUT_PAIRS {
        "collectingHoldout"
    } else {
        "failed"
    };
    Some(WeeklyValidation {
        status,
        holdout_start_day: holdout_start,
        training_pairs: training.len(),
        minimum_training_pairs: MINIMUM_TRAINING_PAIRS,
        held_out_pairs: held_out.len(),
        minimum_held_out_pairs: MINIMUM_HELD_OUT_PAIRS,
        outside,
        coverage,
        false_alert_interval_95,
        validated_half_width: candidate.filter(|_| validated),
    })
}

fn uncertainty(count: usize, pairs: &[(i32, f64)], limit: f64) -> [f64; 2] {
    let mut envelope = wilson_interval(count, pairs.len());
    let mut blocks = Vec::new();
    for run in pairs.chunk_by(|a, b| b.0 - a.0 == 2 * DAYS_PER_WEEK) {
        for block in run.chunks(2) {
            blocks.push((
                block.iter().filter(|(_, diff)| *diff > limit).count(),
                block.len(),
            ));
        }
    }
    if blocks.len() < 2 {
        return envelope;
    }
    let mut seed = 0x4ddc_f5b3_a56f_8bc5;
    let mut rates = [0.0; 500];
    for rate in &mut rates {
        let mut sampled = (0, 0);
        for _ in &blocks {
            let (misses, total) = blocks[crate::sample_index(&mut seed, blocks.len())];
            sampled.0 += misses;
            sampled.1 += total;
        }
        *rate = sampled.0 as f64 / sampled.1 as f64;
    }
    rates.sort_unstable_by(f64::total_cmp);
    let last = (rates.len() - 1) as f64;
    envelope[0] = envelope[0].min(rates[(last * 0.025).floor() as usize]);
    envelope[1] = envelope[1].max(rates[(last * 0.975).ceil() as usize]);
    envelope
}

fn wilson_interval(successes: usize, total: usize) -> [f64; 2] {
    let n = total as f64;
    let p = successes as f64 / n;
    let z = 1.959_963_984_540_054;
    let scale = 1.0 + z * z / n;
    let center = (p + z * z / (2.0 * n)) / scale;
    let radius = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt() / scale;
    [(center - radius).max(0.0), (center + radius).min(1.0)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference(weeks: i32, shifted: bool) -> Vec<(i32, f64)> {
        (0..weeks)
            .flat_map(|week| {
                let level = if week < TRAINING_WEEKS || !shifted {
                    f64::from(week % 3) * 0.25
                } else {
                    f64::from(week % 2) * 2.0
                };
                (0..5).map(move |day| (4 + week * 7 + day, level + f64::from(day) / 16.0))
            })
            .collect()
    }

    #[test]
    fn range_uses_training_only_and_validates_disjoint_holdout_pairs() {
        let stable = reference(80, false);
        let review = measure(&stable, 4 + 80 * 7).weekly.unwrap();
        assert_eq!(review.training_pairs, 23);
        assert_eq!(review.held_out_pairs, 28);
        assert_eq!(review.outside, Some(0));
        assert_eq!(review.coverage, Some(1.0));
        assert_eq!(review.validated_half_width, Some(0.5));
        let moved = measure(&reference(80, true), 4 + 80 * 7).weekly.unwrap();
        assert_eq!(moved.training_pairs, review.training_pairs);
        assert_eq!(moved.held_out_pairs, review.held_out_pairs);
        assert_eq!(moved.outside, Some(28));
        assert_eq!(moved.validated_half_width, None);
    }

    #[test]
    fn incomplete_weeks_and_missing_days_do_not_create_pairs() {
        let mut daily = reference(27, false);
        daily.retain(|(day, _)| !(11..=17).contains(day));
        let result = measure(&daily, 4 + 25 * 7 + 4);
        assert_eq!(result.adjacent_pairs, 26 * 4);
        let weekly = result.weekly.unwrap();
        assert_eq!(weekly.training_pairs, 21);
        assert_eq!(weekly.held_out_pairs, 0);
        assert_eq!(weekly.coverage, None);
        assert_eq!(weekly.validated_half_width, None);
    }
}
