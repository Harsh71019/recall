pub use fsrs::{FSRSItem, FSRSReview, ItemState, MemoryState};
#[cfg(feature = "optimizer")]
pub mod calibration;

pub struct Scheduler {
    model: fsrs::FSRS,
    decay: f32,
}

impl Scheduler {
    pub fn new(weights: &[f32]) -> fsrs::Result<Self> {
        if !weights.is_empty()
            && (weights.len() != 21 || weights.iter().any(|weight| !weight.is_finite()))
        {
            return Err(fsrs::FSRSError::InvalidParameters);
        }
        Ok(Self {
            model: fsrs::FSRS::new(weights)?,
            decay: weights
                .get(20)
                .copied()
                .unwrap_or(fsrs::DEFAULT_PARAMETERS[20])
                .clamp(0.1, 0.8),
        })
    }

    pub fn rebuild(&self, history: FSRSItem) -> fsrs::Result<MemoryState> {
        self.model.memory_state(history, None)
    }

    pub fn recall(&self, memory: MemoryState, days: f32) -> f32 {
        fsrs::current_retrievability(memory, days, self.decay)
    }

    pub fn retrievability(&self, memory: MemoryState, last_review_at: i64, now: i64) -> f64 {
        let days = now.saturating_sub(last_review_at).max(0) as f32 / DAY_MS as f32;
        f64::from(self.recall(memory, days))
    }
}

pub const DEFAULT_RETENTION_PERCENT: i16 = 90;

pub const MODEL: &str = "FSRS-6";
pub const PARAMETERS: &str = "fsrs-rs-6.6.2-default-portable-v1";

#[derive(Clone, Copy)]
pub enum Grade {
    Again,
    Hard,
    Good,
    Easy,
}

impl TryFrom<i16> for Grade {
    type Error = ();

    fn try_from(value: i16) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::Again),
            2 => Ok(Self::Hard),
            3 => Ok(Self::Good),
            4 => Ok(Self::Easy),
            _ => Err(()),
        }
    }
}

pub fn schedule(
    memory: Option<MemoryState>,
    elapsed_days: u32,
    grade: Grade,
) -> fsrs::Result<ItemState> {
    Scheduler::new(&[])?.schedule_at_target(memory, elapsed_days, grade, DEFAULT_RETENTION_PERCENT)
}

impl Scheduler {
    fn schedule_at_target(
        &self,
        memory: Option<MemoryState>,
        elapsed_days: u32,
        grade: Grade,
        target_percent: i16,
    ) -> fsrs::Result<ItemState> {
        if !(70..=99).contains(&target_percent) {
            return Err(fsrs::FSRSError::InvalidInput);
        }
        let states =
            self.model
                .next_states(memory, f32::from(target_percent) / 100.0, elapsed_days)?;
        Ok(match grade {
            Grade::Again => states.again,
            Grade::Hard => states.hard,
            Grade::Good => states.good,
            Grade::Easy => states.easy,
        })
    }
}

const DAY_MS: i64 = 86_400_000;

pub struct Scheduled {
    pub due_at: i64,
    pub elapsed_days: u32,
    pub memory: MemoryState,
}

pub fn schedule_due(
    memory: Option<MemoryState>,
    last_review_at: Option<i64>,
    reviewed_at: i64,
    grade: Grade,
) -> fsrs::Result<Scheduled> {
    schedule_due_at_target(
        memory,
        last_review_at,
        reviewed_at,
        grade,
        DEFAULT_RETENTION_PERCENT,
    )
}

pub fn schedule_due_at_target(
    memory: Option<MemoryState>,
    last_review_at: Option<i64>,
    reviewed_at: i64,
    grade: Grade,
    target_percent: i16,
) -> fsrs::Result<Scheduled> {
    Scheduler::new(&[])?.schedule_due(memory, last_review_at, reviewed_at, grade, target_percent)
}

impl Scheduler {
    pub fn schedule_due(
        &self,
        memory: Option<MemoryState>,
        last_review_at: Option<i64>,
        reviewed_at: i64,
        grade: Grade,
        target_percent: i16,
    ) -> fsrs::Result<Scheduled> {
        let elapsed_days = last_review_at.map_or(0, |last| {
            (reviewed_at.saturating_sub(last).max(0) / DAY_MS).min(i64::from(u32::MAX)) as u32
        });
        let result = self.schedule_at_target(memory, elapsed_days, grade, target_percent)?;
        let delay = match grade {
            Grade::Again => 10 * 60_000,
            _ => result.interval.round().max(1.0) as i64 * DAY_MS,
        };
        Ok(Scheduled {
            due_at: reviewed_at.saturating_add(delay),
            elapsed_days,
            memory: result.memory,
        })
    }
}

pub fn retrievability(memory: MemoryState, last_review_at: i64, now: i64) -> f64 {
    let days = now.saturating_sub(last_review_at).max(0) as f32 / DAY_MS as f32;
    f64::from(fsrs::current_retrievability(
        memory,
        days,
        fsrs::DEFAULT_PARAMETERS[20],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retrievability_uses_elapsed_time_and_fsrs_stability() {
        let memory = MemoryState {
            stability: 1.0,
            difficulty: 5.0,
        };
        let last = 10 * DAY_MS;

        assert_eq!(retrievability(memory, last, last - 1), 1.0);
        assert!((retrievability(memory, last, last + DAY_MS) - 0.9).abs() < 0.000_001);
        assert!(retrievability(memory, last, last + DAY_MS / 2) > 0.9);
        assert!(retrievability(memory, last, last + 5 * DAY_MS) < 0.8);
    }

    #[test]
    fn rebuilding_personalized_memory_matches_incremental_ratings() {
        let mut weights = fsrs::DEFAULT_PARAMETERS;
        weights[2] = 7.0;
        weights[20] = 0.3;
        let model = Scheduler::new(&weights).unwrap();
        let mut history = FSRSItem::default();
        let mut memory = None;
        let mut last = None;
        let mut now = 100 * DAY_MS;
        for (rating, delay) in [
            (3, 0),
            (1, 10 * DAY_MS),
            (3, 600_000),
            (4, 2 * DAY_MS),
            (2, 50 * DAY_MS),
        ] {
            now += delay;
            let next = model
                .schedule_due(memory, last, now, Grade::try_from(rating).unwrap(), 85)
                .unwrap();
            history.reviews.push(FSRSReview {
                rating: rating as u32,
                delta_t: next.elapsed_days,
            });
            assert_eq!(model.rebuild(history.clone()).unwrap(), next.memory);
            last = Some(now);
            memory = Some(next.memory);
        }
    }
}
