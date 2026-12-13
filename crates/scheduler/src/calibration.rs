use serde::Serialize;

use crate::{FSRSItem, FSRSReview, Scheduler};

pub const INITIAL_REVIEWS: usize = 400;
pub const MONTHLY_REVIEWS: usize = 1000;

pub struct Observation {
    pub reviewed_at: i64,
    pub due: bool,
    pub review: FSRSReview,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bin {
    pub count: usize,
    pub predicted: f64,
    pub observed: f64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Metrics {
    pub log_loss: f32,
    pub rmse_bins: f32,
    pub bins: Vec<Bin>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub cutoff: i64,
    pub train_count: usize,
    pub holdout_count: usize,
    pub candidate_train_loss: f32,
    pub defaults: Metrics,
    pub active: Metrics,
    pub candidate: Metrics,
}

impl Report {
    pub fn improves(&self) -> bool {
        self.candidate.log_loss < self.defaults.log_loss
            && self.candidate.log_loss < self.active.log_loss
    }
}

#[derive(Default)]
struct Prefixes {
    items: Vec<FSRSItem>,
    cards: Vec<i64>,
}

pub fn fit(
    histories: &[Vec<Observation>],
    active: &[f32],
) -> fsrs::Result<Option<(Vec<f32>, Report)>> {
    let mut dates: Vec<_> = histories
        .iter()
        .flat_map(|history| {
            history
                .iter()
                .filter(|row| row.due)
                .map(|row| row.reviewed_at)
        })
        .collect();
    if dates.len() < INITIAL_REVIEWS {
        return Ok(None);
    }
    let split = dates.len() * 4 / 5;
    let (_, cutoff, _) = dates.select_nth_unstable(split);
    let cutoff = *cutoff;
    let mut train = Prefixes::default();
    let mut holdout = Prefixes::default();
    for (id, history) in histories.iter().enumerate() {
        let mut prefix = Vec::new();
        for row in history {
            prefix.push(row.review);
            if !row.due {
                continue;
            }
            let samples = if row.reviewed_at < cutoff {
                &mut train
            } else {
                &mut holdout
            };
            samples.items.push(FSRSItem {
                reviews: prefix.clone(),
            });
            samples.cards.push(id as i64);
        }
    }
    if train.items.len() < 64 || holdout.items.is_empty() {
        return Ok(None);
    }
    let weights = fsrs::compute_parameters(fsrs::ComputeParametersInput {
        train_set: train.items.clone(),
        card_ids: Some(train.cards.clone()),
        ..Default::default()
    })?;
    let candidate = Scheduler::new(&weights)?;
    let train_count = train.items.len();
    let candidate_train =
        candidate
            .model
            .evaluate_with_card_ids(train.items, train.cards, |_| true)?;
    let report = Report {
        cutoff,
        train_count,
        holdout_count: holdout.items.len(),
        candidate_train_loss: candidate_train.log_loss,
        defaults: evaluate(&Scheduler::new(&[])?, histories, &holdout, cutoff)?,
        active: evaluate(&Scheduler::new(active)?, histories, &holdout, cutoff)?,
        candidate: evaluate(&candidate, histories, &holdout, cutoff)?,
    };
    Ok(Some((weights, report)))
}

fn evaluate(
    model: &Scheduler,
    histories: &[Vec<Observation>],
    holdout: &Prefixes,
    cutoff: i64,
) -> fsrs::Result<Metrics> {
    let result =
        model
            .model
            .evaluate_with_card_ids(holdout.items.clone(), holdout.cards.clone(), |_| true)?;
    // The chart uses equal-width probability bins. FSRS's RMSE uses its history-based bins.
    let mut bins = [Bin {
        count: 0,
        predicted: 0.0,
        observed: 0.0,
    }; 10];
    for history in histories.iter().filter(|history| {
        history
            .iter()
            .any(|row| row.due && row.reviewed_at >= cutoff)
    }) {
        let states = model.model.historical_memory_states(
            FSRSItem {
                reviews: history.iter().map(|row| row.review).collect(),
            },
            None,
        )?;
        for (index, row) in history.iter().enumerate().skip(1) {
            if !row.due || row.reviewed_at < cutoff {
                continue;
            }
            let prediction = model.recall(states[index - 1], row.review.delta_t as f32);
            let bin = &mut bins[((prediction * 10.0) as usize).min(9)];
            bin.count += 1;
            bin.predicted += f64::from(prediction);
            bin.observed += f64::from(row.review.rating > 1);
        }
    }
    Ok(Metrics {
        log_loss: result.log_loss,
        rmse_bins: result.rmse_bins,
        bins: bins
            .into_iter()
            .filter(|bin| bin.count > 0)
            .map(|mut bin| {
                bin.predicted /= bin.count as f64;
                bin.observed /= bin.count as f64;
                bin
            })
            .collect(),
    })
}
