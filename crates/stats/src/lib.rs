pub mod association;
pub mod crossover;
pub mod repeatability;
mod trends;

use serde::Serialize;
use std::collections::BTreeMap;

pub use trends::Trend;

/// 95% Wilson score interval for a proportion, reported only once `total`
/// reaches 30 observations (PLAN §5.1).
pub fn wilson_95(successes: u64, total: u64) -> Option<[f64; 2]> {
    if total < 30 || successes > total {
        return None;
    }
    let n = total as f64;
    let p = successes as f64 / n;
    let z = 1.959963984540054_f64;
    let denominator = 1.0 + z * z / n;
    let midpoint = (p + z * z / (2.0 * n)) / denominator;
    let radius = z * ((p * (1.0 - p) + z * z / (4.0 * n)) / n).sqrt() / denominator;
    Some([(midpoint - radius).max(0.0), (midpoint + radius).min(1.0)])
}

const FIT_MINIMUM: usize = 8;
const PLATEAU_WINDOW: usize = 10;
const BASELINE_MINIMUM: usize = 14;
const PLATEAU_CONFIRMATIONS: usize = 3;
const EXPONENTIAL_MINIMUM: usize = 15;

#[derive(Clone, Copy)]
pub enum Improvement {
    Higher,
    Lower,
}

impl Improvement {
    fn sign(self) -> f64 {
        match self {
            Self::Higher => 1.0,
            Self::Lower => -1.0,
        }
    }
}

/// Chronologically ordered valid session. Day is days from the Unix epoch in the user's calendar.
pub struct Observation {
    pub day: i32,
    pub value: f64,
    pub anchor: bool,
    pub halves: Option<[f64; 2]>,
}

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Curve {
    pub model: Model,
    pub initial: f64,
    pub gain: f64,
    pub residual_noise: f64,
}

#[derive(Serialize, Clone, Copy)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Model {
    BoundedExponential { tau: f64 },
    LogLinear,
}

impl Model {
    fn transform(self, session: f64) -> f64 {
        match self {
            Self::BoundedExponential { tau } => -(-session / tau).exp_m1(),
            Self::LogLinear => session.ln_1p(),
        }
    }
}

impl Curve {
    fn predict(self, index: usize) -> f64 {
        self.initial + self.gain * self.model.transform(index as f64)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Baseline {
    pub center: f64,
    pub standard_deviation: f64,
    pub count: usize,
    pub last_session: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    pub session: usize,
    pub day: i32,
    pub value: f64,
    pub fitted: Option<f64>,
    pub adjusted: Option<f64>,
    pub anchor: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Burst {
    pub start_day: i32,
    pub distinct_days: usize,
    pub mean: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitHalf {
    pub paired_sessions: usize,
    pub correlation: Option<f64>,
    pub spearman_brown: Option<f64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub curve: Option<Curve>,
    pub plateau_session: Option<usize>,
    pub baseline: Option<Baseline>,
    pub baseline_eligible: usize,
    pub anchor_count: usize,
    pub points: Vec<Point>,
    pub bursts: Vec<Burst>,
    pub split_half: SplitHalf,
    pub trend: Option<Trend>,
    pub trend_days: usize,
}

pub fn analyze(history: &[Observation], direction: Improvement) -> Analysis {
    let sign = direction.sign();
    // Excluded anchors still count as exposure to the task.
    let anchors: Vec<_> = history
        .iter()
        .enumerate()
        .filter(|(_, row)| row.anchor)
        .map(|(index, row)| (index, sign * row.value))
        .collect();

    let plateau = find_plateau(&anchors);
    let signed_curve = plateau.map(|(_, curve)| curve).or_else(|| fit(&anchors));
    let plateau_index = plateau.map(|(index, _)| index);
    let curve = signed_curve.map(|curve| Curve {
        initial: curve.initial * sign,
        gain: curve.gain * sign,
        ..curve
    });
    let post_plateau = history
        .iter()
        .enumerate()
        .filter(|(index, row)| row.anchor && plateau_index.is_some_and(|plateau| *index > plateau))
        .collect::<Vec<_>>();
    let baseline_eligible = post_plateau.len();
    let baseline = plateau_index
        .zip(curve)
        .filter(|_| baseline_eligible >= BASELINE_MINIMUM)
        .map(|(plateau, curve)| {
            let origin = curve.predict(plateau);
            let sample = post_plateau[..BASELINE_MINIMUM]
                .iter()
                .map(|(index, row)| row.value - curve.predict(*index) + origin)
                .collect::<Vec<_>>();
            let mean = average(&sample);
            let variance = sample
                .iter()
                .map(|value| (value - mean).powi(2))
                .sum::<f64>()
                / (sample.len() - 1) as f64;
            Baseline {
                center: mean,
                standard_deviation: variance.sqrt(),
                count: sample.len(),
                last_session: post_plateau[BASELINE_MINIMUM - 1].0 + 1,
            }
        });
    let points = history
        .iter()
        .enumerate()
        .map(|(index, row)| Point {
            session: index + 1,
            day: row.day,
            value: row.value,
            fitted: curve.map(|curve| curve.predict(index)),
            adjusted: plateau_index
                .filter(|plateau| index > *plateau)
                .zip(curve)
                .map(|(plateau, curve)| row.value - curve.predict(index) + curve.predict(plateau)),
            anchor: row.anchor,
        })
        .collect();

    let mut daily = BTreeMap::<i32, (f64, usize)>::new();
    if let Some((baseline, (plateau, curve))) = baseline.as_ref().zip(plateau_index.zip(curve)) {
        let origin = curve.predict(plateau);
        for (index, row) in &post_plateau {
            if index + 1 <= baseline.last_session {
                continue;
            }
            let value = row.value - curve.predict(*index) + origin - baseline.center;
            let entry = daily.entry(row.day).or_default();
            entry.0 += value;
            entry.1 += 1;
        }
    }
    let trend_input = daily
        .into_iter()
        .map(|(day, (sum, n))| (day, sum / n as f64))
        .collect::<Vec<_>>();
    let trend_days = trend_input.len();
    let trend = trends::analyze_trend(&trend_input);
    let halves = post_plateau
        .iter()
        .filter_map(|(_, row)| row.halves)
        .collect::<Vec<_>>();
    let split_half = split_half(&halves);

    Analysis {
        curve,
        plateau_session: plateau_index.map(|index| index + 1),
        baseline,
        baseline_eligible,
        anchor_count: anchors.len(),
        points,
        bursts: bursts(history),
        split_half,
        trend,
        trend_days,
    }
}

fn find_plateau(anchors: &[(usize, f64)]) -> Option<(usize, Curve)> {
    let mut consecutive = 0;
    // Once recorded, the first confirmed plateau depends only on the data available by that session.
    // For a long history, check at five-session intervals to bound refitting work.
    for count in EXPONENTIAL_MINIMUM..=anchors.len() {
        if count > 80 && count % 5 != 0 {
            continue;
        }
        let sample = &anchors[..count];
        let current = sample[count - 1].0;
        let previous = sample[count - 1 - PLATEAU_WINDOW].0;
        let curve = fit(sample)?;
        if curve.predict(current) - curve.predict(previous) <= 0.25 * curve.residual_noise + 1e-10 {
            consecutive += 1;
            if consecutive >= PLATEAU_CONFIRMATIONS {
                return Some((current, curve));
            }
        } else {
            consecutive = 0;
        }
    }
    None
}

fn fit(rows: &[(usize, f64)]) -> Option<Curve> {
    if rows.len() < FIT_MINIMUM {
        return None;
    }
    let mut changes = rows
        .windows(2)
        .map(|pair| pair[1].1 - pair[0].1)
        .collect::<Vec<_>>();
    let typical_change = median(&mut changes);
    for value in &mut changes {
        *value = (*value - typical_change).abs();
    }
    // Pairwise differences provide a robust common scale for comparing the candidate time constants.
    let huber_delta = (1.345 * 1.4826 * median(&mut changes) / std::f64::consts::SQRT_2).max(1e-6);
    let (model, initial, gain) = if rows.len() < EXPONENTIAL_MINIMUM {
        let (initial, gain, _) = fit_candidate(rows, Model::LogLinear, huber_delta);
        (Model::LogLinear, initial, gain)
    } else {
        let mut best = (f64::INFINITY, Model::LogLinear, 0.0, 0.0);
        let mut worst = 0.0_f64;
        for tau in 2..=40 {
            let model = Model::BoundedExponential {
                tau: f64::from(tau),
            };
            let (initial, gain, loss) = fit_candidate(rows, model, huber_delta);
            worst = worst.max(loss);
            if loss < best.0 {
                best = (loss, model, initial, gain);
            }
        }
        if worst - best.0 <= (worst * 0.01).max(1e-12) {
            let model = Model::LogLinear;
            let (initial, gain, _) = fit_candidate(rows, model, huber_delta);
            (model, initial, gain)
        } else {
            (best.1, best.2, best.3)
        }
    };
    let mut residuals = rows
        .iter()
        .map(|&(i, value)| value - initial - gain * model.transform(i as f64))
        .collect::<Vec<_>>();
    let center = median(&mut residuals);
    for value in &mut residuals {
        *value = (*value - center).abs();
    }
    let residual_noise = 1.4826 * median(&mut residuals);
    Some(Curve {
        model,
        initial,
        gain,
        residual_noise,
    })
}

fn fit_candidate(rows: &[(usize, f64)], model: Model, delta: f64) -> (f64, f64, f64) {
    let points = rows
        .iter()
        .map(|&(i, y)| (model.transform(i as f64), y))
        .collect::<Vec<_>>();
    let mut ys = points.iter().map(|&(_, y)| y).collect::<Vec<_>>();
    let mut initial = median(&mut ys);
    let mut gain = 0.0;
    for _ in 0..32 {
        let (mut sw, mut sx, mut sy) = (0.0, 0.0, 0.0);
        let weights = points
            .iter()
            .map(|&(x, y)| {
                let weight = delta / (y - initial - gain * x).abs().max(delta);
                sw += weight;
                sx += weight * x;
                sy += weight * y;
                weight
            })
            .collect::<Vec<_>>();
        let (x_bar, y_bar) = (sx / sw, sy / sw);
        let (mut xx, mut xy) = (0.0, 0.0);
        for (&(x, y), w) in points.iter().zip(weights) {
            xx += w * (x - x_bar).powi(2);
            xy += w * (x - x_bar) * (y - y_bar);
        }
        let next_gain = if xx > 0.0 { (xy / xx).max(0.0) } else { 0.0 };
        let next_initial = y_bar - next_gain * x_bar;
        let converged = (next_initial - initial).abs() + (next_gain - gain).abs() <= 1e-8;
        initial = next_initial;
        gain = next_gain;
        if converged {
            break;
        }
    }
    let loss = points
        .into_iter()
        .map(|(x, y)| {
            let residual = (y - initial - gain * x).abs();
            if residual <= delta {
                0.5 * residual.powi(2)
            } else {
                delta * (residual - 0.5 * delta)
            }
        })
        .sum();
    (initial, gain, loss)
}

fn split_half(pairs: &[[f64; 2]]) -> SplitHalf {
    let n = pairs.len();
    let correlation = if n >= BASELINE_MINIMUM {
        let (mut a, mut b) = (0.0, 0.0);
        for [left, right] in pairs {
            a += left;
            b += right;
        }
        a /= n as f64;
        b /= n as f64;
        let (mut aa, mut bb, mut ab) = (0.0, 0.0, 0.0);
        for [left, right] in pairs {
            aa += (left - a).powi(2);
            bb += (right - b).powi(2);
            ab += (left - a) * (right - b);
        }
        (aa > 1e-12 && bb > 1e-12).then(|| (ab / (aa * bb).sqrt()).clamp(-1.0, 1.0))
    } else {
        None
    };
    SplitHalf {
        paired_sessions: n,
        correlation,
        spearman_brown: correlation
            .filter(|r| *r >= 0.0)
            .map(|r| 2.0 * r / (1.0 + r)),
    }
}

fn bursts(history: &[Observation]) -> Vec<Burst> {
    let mut daily = BTreeMap::<i32, (f64, usize)>::new();
    for row in history {
        let entry = daily.entry(row.day).or_default();
        entry.0 += row.value;
        entry.1 += 1;
    }
    let mut weekly = BTreeMap::<i32, (f64, usize)>::new();
    for (day, (sum, count)) in daily {
        let entry = weekly.entry(week_start(day)).or_default();
        entry.0 += sum / count as f64;
        entry.1 += 1;
    }
    weekly
        .into_iter()
        .map(|(start_day, (sum, distinct_days))| Burst {
            start_day,
            distinct_days,
            mean: (distinct_days >= 4).then(|| sum / distinct_days as f64),
        })
        .collect()
}

fn week_start(day: i32) -> i32 {
    // 1970-01-01 was Thursday.
    day - (day + 3).rem_euclid(7)
}

fn sample_index(seed: &mut u64, count: usize) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed % count as u64) as usize
}

fn average(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn median(values: &mut [f64]) -> f64 {
    let even = values.len() % 2 == 0;
    let mid = values.len() / 2;
    let (lower, center, _) = values.select_nth_unstable_by(mid, f64::total_cmp);
    if even {
        (*lower
            .iter()
            .max_by(|a, b| a.total_cmp(b))
            .expect("even nonempty sample")
            + *center)
            * 0.5
    } else {
        *center
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(day: i32, value: f64) -> Observation {
        Observation {
            day,
            value,
            anchor: true,
            halves: None,
        }
    }

    #[test]
    fn practice_curve_ignores_sleep_outlier_and_recovers_bounded_tau() {
        let mut history = (0..25)
            .map(|index| row(index, 2.0 + 1.5 * -(-f64::from(index) / 7.0).exp_m1()))
            .collect::<Vec<_>>();
        history[0].value = -40.0;
        history[0].anchor = false;
        let result = analyze(&history, Improvement::Higher);
        let curve = result.curve.unwrap();
        let Model::BoundedExponential { tau } = curve.model else {
            panic!("expected the bounded exponential");
        };
        assert!((2.0..=40.0).contains(&tau));
        assert_eq!(tau, 7.0);
        assert!((curve.initial - 2.0).abs() < 1e-6);
        assert_eq!(result.anchor_count, 24);
        assert!(!result.points[0].anchor);
        assert!(result.baseline.is_none());
    }

    #[test]
    fn stable_baseline_uses_only_fits_confirmed_on_earlier_data() {
        let history = (0..55).map(|index| row(index, 5.0)).collect::<Vec<_>>();
        let early = analyze(&history[..30], Improvement::Lower);
        assert!(early.plateau_session.is_some());
        assert!(early.baseline.is_none());
        let established = analyze(&history, Improvement::Lower);
        assert_eq!(established.plateau_session, early.plateau_session);
        let baseline = established.baseline.unwrap();
        assert_eq!(baseline.count, 14);
        assert!((baseline.center - 5.0).abs() < 1e-9);
        assert!(baseline.standard_deviation < 1e-9);
        assert!(established.points[0].adjusted.is_none());
    }

    #[test]
    fn weekly_bursts_weight_days_equally_and_require_four_dates() {
        let history = vec![
            row(4, 2.0),
            row(4, 4.0),
            row(4, 6.0),
            row(4, 8.0),
            row(11, 10.0),
            row(11, 14.0),
            row(12, 4.0),
            row(13, 8.0),
            row(14, 12.0),
        ];
        let weekly = bursts(&history);
        assert_eq!(weekly.len(), 2);
        assert_eq!(weekly[0].distinct_days, 1);
        assert_eq!(weekly[0].mean, None);
        assert_eq!(weekly[1].distinct_days, 4);
        assert_eq!(weekly[1].mean, Some(9.0));
    }

    #[test]
    fn reliable_half_estimate_needs_paired_sessions_and_variation() {
        assert!(split_half(&[[1.0, 2.0]; 14]).correlation.is_none());
        let varied = (0..14)
            .map(|i| [f64::from(i), f64::from(i) * 2.0])
            .collect::<Vec<_>>();
        assert_eq!(split_half(&varied).correlation, Some(1.0));
        assert_eq!(split_half(&varied).spearman_brown, Some(1.0));
        assert!(split_half(&varied[..13]).correlation.is_none());
    }
}
