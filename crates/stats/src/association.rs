use std::collections::BTreeMap;

use nalgebra::{DMatrix, DVector};
use serde::Serialize;

use crate::week_start;

pub const MINIMUM_DAYS: usize = 84;
const LAG_DAYS: i32 = 7;
const REPLICATES: usize = 500;
const TERMS: usize = 7;
const CONTROLS: [(&str, &[usize]); 4] = [
    ("sleep", &[2]),
    ("caffeine", &[3]),
    ("timeOfDay", &[4, 5]),
    ("exercise", &[6]),
];

#[derive(Clone, Copy)]
pub struct Pair {
    pub day: i32,
    pub score: f64,
    pub learning_minutes: f64,
    pub sleep_minutes: f64,
    pub caffeine: bool,
    pub local_hour: f64,
    pub exercise_minutes: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Estimate {
    pub per_thirty_minutes: f64,
    pub interval_95: [f64; 2],
    pub newey_west_se: f64,
    pub lag_days: i32,
    pub weeks: usize,
    pub valid_resamples: usize,
    pub adjusted_for: Vec<&'static str>,
    pub held_constant: Vec<&'static str>,
}

#[derive(Clone, Copy)]
struct Row {
    day: i32,
    score: f64,
    terms: [f64; TERMS],
}

impl From<Pair> for Row {
    fn from(pair: Pair) -> Self {
        let angle = pair.local_hour * std::f64::consts::TAU / 24.0;
        Self {
            day: pair.day,
            score: pair.score,
            terms: [
                pair.learning_minutes / 30.0,
                f64::from(pair.day),
                pair.sleep_minutes / 60.0,
                f64::from(pair.caffeine),
                angle.sin(),
                angle.cos(),
                pair.exercise_minutes / 30.0,
            ],
        }
    }
}

pub fn estimate(pairs: &[Pair]) -> Option<Estimate> {
    if pairs.len() < MINIMUM_DAYS || !pairs.windows(2).all(|window| window[0].day < window[1].day) {
        return None;
    }
    let rows: Vec<_> = pairs.iter().copied().map(Row::from).collect();
    if rows
        .iter()
        .any(|row| !row.score.is_finite() || row.terms.iter().any(|term| !term.is_finite()))
        || !rows
            .iter()
            .any(|row| (row.score - rows[0].score).abs() > 1e-12)
    {
        return None;
    }
    let active: Vec<_> = (0..TERMS)
        .filter(|&column| {
            column < 2
                || rows
                    .iter()
                    .any(|row| (row.terms[column] - rows[0].terms[column]).abs() > 1e-8)
        })
        .collect();
    let fit = fit(&rows, &active)?;
    let newey_west_se = fit.newey_west(&rows)?;
    let mut blocks = BTreeMap::<_, Vec<_>>::new();
    for row in &rows {
        blocks.entry(week_start(row.day)).or_default().push(*row);
    }
    let weeks: Vec<_> = blocks.into_values().collect();
    let mut sample = Vec::with_capacity(rows.len());
    let mut slopes = Vec::with_capacity(REPLICATES);
    let mut seed = 0x14ab_a4e4_60d1_fc81_u64;
    for _ in 0..REPLICATES {
        sample.clear();
        for _ in &weeks {
            sample.extend_from_slice(&weeks[crate::sample_index(&mut seed, weeks.len())]);
        }
        if let Some(coefficient) = fit_coefficient(&sample, &active) {
            slopes.push(coefficient);
        }
    }
    if slopes.len() < REPLICATES * 9 / 10 {
        return None;
    }
    slopes.sort_unstable_by(f64::total_cmp);
    let max_index = (slopes.len() - 1) as f64;
    let interval_95 = [
        slopes[(max_index * 0.025).floor() as usize],
        slopes[(max_index * 0.975).ceil() as usize],
    ];
    let (adjusted, constant): (Vec<_>, Vec<_>) = CONTROLS
        .into_iter()
        .partition(|(_, columns)| columns.iter().any(|column| active.contains(column)));
    Some(Estimate {
        per_thirty_minutes: fit.coefficient,
        interval_95,
        newey_west_se,
        lag_days: LAG_DAYS,
        weeks: weeks.len(),
        valid_resamples: slopes.len(),
        adjusted_for: adjusted.into_iter().map(|(name, _)| name).collect(),
        held_constant: constant.into_iter().map(|(name, _)| name).collect(),
    })
}

struct Fit {
    coefficient: f64,
    influence: Vec<f64>,
    columns: usize,
}

impl Fit {
    fn newey_west(&self, rows: &[Row]) -> Option<f64> {
        let values: BTreeMap<_, _> = rows
            .iter()
            .zip(&self.influence)
            .map(|(row, score)| (row.day, *score))
            .collect();
        let mut variance = self
            .influence
            .iter()
            .map(|score| score * score)
            .sum::<f64>();
        for lag in 1..=LAG_DAYS {
            let weight = 1.0 - f64::from(lag) / f64::from(LAG_DAYS + 1);
            let covariance: f64 = values
                .iter()
                .map(|(day, value)| value * values.get(&(day - lag)).copied().unwrap_or_default())
                .sum();
            variance += 2.0 * weight * covariance;
        }
        let corrected = variance.max(0.0) * rows.len() as f64 / (rows.len() - self.columns) as f64;
        corrected.is_finite().then(|| corrected.sqrt())
    }
}

struct Design {
    matrix: DMatrix<f64>,
    response: DVector<f64>,
    learning_scale: f64,
}

impl Design {
    fn new(rows: &[Row], columns: &[usize]) -> Option<Self> {
        let n = rows.len();
        if n <= columns.len() + 1 {
            return None;
        }
        let mean = |column: usize| rows.iter().map(|row| row.terms[column]).sum::<f64>() / n as f64;
        let day_center = mean(1);
        let learning_center = mean(0);
        let day_variation: f64 = rows
            .iter()
            .map(|row| (row.terms[1] - day_center).powi(2))
            .sum();
        if day_variation <= 1e-12 {
            return None;
        }
        let slope = rows
            .iter()
            .map(|row| (row.terms[1] - day_center) * (row.terms[0] - learning_center))
            .sum::<f64>()
            / day_variation;
        let detrended = |row: &Row, column: usize| {
            if column == 0 {
                row.terms[0] - slope * (row.terms[1] - day_center)
            } else {
                row.terms[column]
            }
        };
        let mut scaling = Vec::with_capacity(columns.len());
        for &column in columns {
            let center = mean(column);
            let sd = (rows
                .iter()
                .map(|row| (detrended(row, column) - center).powi(2))
                .sum::<f64>()
                / n as f64)
                .sqrt();
            if sd <= 1e-8 {
                return None;
            }
            scaling.push((center, sd));
        }
        let matrix = DMatrix::from_fn(n, columns.len() + 1, |i, j| {
            if j == 0 {
                return 1.0;
            }
            let (center, sd) = scaling[j - 1];
            (detrended(&rows[i], columns[j - 1]) - center) / sd
        });
        Some(Self {
            matrix,
            response: DVector::from_iterator(n, rows.iter().map(|row| row.score)),
            learning_scale: scaling[0].1,
        })
    }
}

fn fit(rows: &[Row], columns: &[usize]) -> Option<Fit> {
    let design = Design::new(rows, columns)?;
    let (coefficient, inverse) = solve(&design)?;
    let residuals = &design.response - &design.matrix * (&inverse * &design.response);
    let influence = residuals
        .iter()
        .zip(inverse.row(1).iter())
        .map(|(residual, weight)| residual * weight / design.learning_scale)
        .collect();
    Some(Fit {
        coefficient,
        influence,
        columns: design.matrix.ncols(),
    })
}

fn fit_coefficient(rows: &[Row], columns: &[usize]) -> Option<f64> {
    let design = Design::new(rows, columns)?;
    solve(&design).map(|(coefficient, _)| coefficient)
}

fn solve(design: &Design) -> Option<(f64, DMatrix<f64>)> {
    let svd = design.matrix.clone().svd(true, true);
    let cutoff = svd.singular_values.max() * 1e-8;
    if svd.rank(cutoff) != design.matrix.ncols() {
        return None;
    }
    let inverse = svd.pseudo_inverse(cutoff).ok()?;
    let beta = inverse.row(1).transpose().dot(&design.response) / design.learning_scale;
    beta.is_finite().then_some((beta, inverse))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn specimen() -> Vec<Pair> {
        (0..116)
            .filter(|i| i % 13 != 3)
            .map(|i| {
                let learning_minutes = 24.0 + f64::from(i) * 0.55 + f64::from((i * 11) % 37);
                let sleep_minutes = 390.0 + f64::from((i * 59) % 130);
                let caffeine = i % 5 < 2;
                let local_hour = 7.0 + f64::from((i * 17) % 48) / 4.0;
                let exercise_minutes = f64::from((i * 19) % 71);
                let angle = local_hour * std::f64::consts::TAU / 24.0;
                let noise = f64::from(((i / 4) * 13) % 19 - 9) * 0.025;
                let score = 1.8 * learning_minutes / 30.0 + 0.021 * sleep_minutes
                    - 0.4 * f64::from(caffeine)
                    + angle.sin() * 1.6
                    + angle.cos() * 0.7
                    - 0.012 * exercise_minutes
                    + noise
                    - f64::from(i) * 0.007;
                Pair {
                    day: 15_000 + i,
                    score,
                    learning_minutes,
                    sleep_minutes,
                    caffeine,
                    local_hour,
                    exercise_minutes,
                }
            })
            .collect()
    }

    #[test]
    fn calendar_gap_hac_and_weekly_interval_match_numpy_reference() {
        let result = estimate(&specimen()).unwrap();
        let close = |actual: f64, expected: f64| {
            assert!(
                (actual - expected).abs() < 1e-9,
                "{actual} versus {expected}"
            )
        };
        close(result.per_thirty_minutes, 1.8276509757053663);
        close(result.newey_west_se, 0.02186602029487582);
        close(result.interval_95[0], 1.7904948861505985);
        close(result.interval_95[1], 1.8590347943834398);
        assert_eq!(result.weeks, 17);
        assert_eq!(result.valid_resamples, 500);
        assert_eq!(
            result.adjusted_for,
            ["sleep", "caffeine", "timeOfDay", "exercise"]
        );
    }

    #[test]
    fn association_rejects_underfilled_and_collinear_samples() {
        let mut rows = specimen();
        assert!(estimate(&rows[..83]).is_none());
        for row in &mut rows {
            row.exercise_minutes = row.sleep_minutes / 2.0;
        }
        assert!(estimate(&rows).is_none());
    }
}
