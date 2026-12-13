use serde::{Deserialize, Serialize};

pub const SART_TRIALS: usize = 180;
pub const SART_NO_GO: usize = 21;
pub const SART_INTERVAL_MS: f64 = 1150.0;
pub const MIN_SPAN: usize = 2;
pub const MAX_SPAN: usize = 9;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SartTrial {
    pub digit: u8,
    pub onset_ms: f64,
    pub response_ms: Option<f64>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DigitTrial {
    pub digits: String,
    pub response: String,
    pub backward: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "protocol", content = "trials")]
pub enum Trials {
    #[serde(rename = "sart-v1")]
    Sart(Vec<SartTrial>),
    #[serde(rename = "digit-span-v1")]
    DigitSpan(Vec<DigitTrial>),
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "protocol", rename_all_fields = "camelCase")]
pub enum Score {
    #[serde(rename = "sart-v1")]
    Sart {
        commission_errors: usize,
        no_go_trials: usize,
        omission_errors: usize,
        go_trials: usize,
        mean_go_rt_ms: Option<f64>,
        go_rt_cv: Option<f64>,
    },
    #[serde(rename = "digit-span-v1")]
    DigitSpan { forward: Span, backward: Span },
}

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub max_correct_span: Option<usize>,
    pub correct_trials: usize,
    pub total_trials: usize,
}

impl Trials {
    pub fn protocol(&self) -> &'static str {
        match self {
            Self::Sart(_) => "sart-v1",
            Self::DigitSpan(_) => "digit-span-v1",
        }
    }

    pub fn validate(&self, complete: bool) -> bool {
        match self {
            Self::Sart(trials) => valid_sart(trials, complete),
            Self::DigitSpan(trials) => digit_scores(trials, complete).is_some(),
        }
    }

    pub fn score(&self) -> Option<Score> {
        match self {
            Self::Sart(trials) => Some(score_sart(trials)),
            Self::DigitSpan(trials) => {
                let [forward, backward] = digit_scores(trials, true)?;
                Some(Score::DigitSpan { forward, backward })
            }
        }
    }
}

fn valid_sart(trials: &[SartTrial], complete: bool) -> bool {
    if trials.len() > SART_TRIALS || (complete && trials.len() != SART_TRIALS) {
        return false;
    }
    let no_go = trials.iter().filter(|trial| trial.digit == 3).count();
    no_go <= SART_NO_GO
        && (!complete || no_go == SART_NO_GO)
        && trials.iter().enumerate().all(|(index, trial)| {
            let onset = index as f64 * SART_INTERVAL_MS;
            (1..=9).contains(&trial.digit)
                && (onset..=onset + 150.0).contains(&trial.onset_ms)
                && trial.response_ms.is_none_or(|response| {
                    (trial.onset_ms..=onset + SART_INTERVAL_MS).contains(&response)
                })
        })
}

fn score_sart(trials: &[SartTrial]) -> Score {
    let no_go_trials = trials.iter().filter(|trial| trial.digit == 3).count();
    let commission_errors = trials
        .iter()
        .filter(|trial| trial.digit == 3 && trial.response_ms.is_some())
        .count();
    let go_trials = trials.len() - no_go_trials;
    let rts: Vec<f64> = trials
        .iter()
        .filter(|trial| trial.digit != 3)
        .filter_map(|trial| trial.response_ms.map(|response| response - trial.onset_ms))
        .collect();
    let omission_errors = go_trials - rts.len();
    let mean_go_rt_ms = (!rts.is_empty()).then(|| rts.iter().sum::<f64>() / rts.len() as f64);
    let go_rt_cv = mean_go_rt_ms
        .filter(|mean| *mean > 0.0 && rts.len() >= 2)
        .map(|mean| {
            let variance =
                rts.iter().map(|rt| (rt - mean).powi(2)).sum::<f64>() / (rts.len() - 1) as f64;
            variance.sqrt() / mean
        });
    Score::Sart {
        commission_errors,
        no_go_trials,
        omission_errors,
        go_trials,
        mean_go_rt_ms,
        go_rt_cv,
    }
}

fn digit_scores(trials: &[DigitTrial], complete: bool) -> Option<[Span; 2]> {
    let mut scores = [Span::default(), Span::default()];
    let mut phase = 0;
    let mut length = MIN_SPAN;
    let mut attempts = 0;
    let mut any_correct = false;
    for trial in trials {
        if phase > 1
            || trial.backward != (phase == 1)
            || trial.digits.len() != length
            || trial.response.len() > MAX_SPAN
            || !trial.response.bytes().all(|byte| byte.is_ascii_digit())
            || !valid_digits(trial.digits.as_bytes())
        {
            return None;
        }
        let correct = if phase == 1 {
            trial.digits.bytes().rev().eq(trial.response.bytes())
        } else {
            trial.digits == trial.response
        };
        let score = &mut scores[phase];
        score.total_trials += 1;
        if correct {
            score.correct_trials += 1;
            score.max_correct_span = Some(length);
            any_correct = true;
        }
        attempts += 1;
        if attempts == 2 {
            if !any_correct || length == MAX_SPAN {
                phase += 1;
                length = MIN_SPAN;
            } else {
                length += 1;
            }
            attempts = 0;
            any_correct = false;
        }
    }
    (!complete || phase == 2).then_some(scores)
}

fn valid_digits(digits: &[u8]) -> bool {
    digits.iter().all(u8::is_ascii_digit)
        && digits.windows(2).all(|pair| pair[0] != pair[1])
        && digits.windows(3).all(|run| {
            let first = i16::from(run[1]) - i16::from(run[0]);
            let second = i16::from(run[2]) - i16::from(run[1]);
            first != second || first.abs() != 1
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sart_separates_commissions_from_omissions_and_scores_go_rt() {
        let trials = Trials::Sart(
            (0..SART_TRIALS)
                .map(|index| {
                    let onset_ms = index as f64 * SART_INTERVAL_MS;
                    let digit = if index < SART_NO_GO { 3 } else { 4 };
                    SartTrial {
                        digit,
                        onset_ms,
                        response_ms: match index {
                            0 => Some(onset_ms + 120.0),
                            1..=21 => None,
                            _ => Some(onset_ms + 240.0),
                        },
                    }
                })
                .collect(),
        );
        assert!(trials.validate(true));
        let Some(Score::Sart {
            commission_errors,
            omission_errors,
            mean_go_rt_ms,
            go_rt_cv,
            ..
        }) = trials.score()
        else {
            panic!("expected SART score")
        };
        assert_eq!(commission_errors, 1);
        assert_eq!(omission_errors, 1);
        assert_eq!(mean_go_rt_ms, Some(240.0));
        assert_eq!(go_rt_cv, Some(0.0));
    }

    #[test]
    fn span_requires_two_trials_per_level_and_splits_directions() {
        let trial = |digits: &str, response: &str, backward| DigitTrial {
            digits: digits.into(),
            response: response.into(),
            backward,
        };
        let mut trials = vec![
            trial("25", "25", false),
            trial("42", "24", false),
            trial("259", "", false),
            trial("429", "", false),
            trial("81", "18", true),
            trial("47", "74", true),
            trial("593", "", true),
            trial("402", "", true),
        ];
        let Some(Score::DigitSpan { forward, backward }) = Trials::DigitSpan(
            trials
                .iter()
                .map(|item| trial(&item.digits, &item.response, item.backward))
                .collect(),
        )
        .score() else {
            panic!("expected span scores")
        };
        assert_eq!(
            (forward.correct_trials, forward.max_correct_span),
            (1, Some(2))
        );
        assert_eq!(
            (backward.correct_trials, backward.max_correct_span),
            (2, Some(2))
        );
        trials.pop();
        assert!(!Trials::DigitSpan(trials).validate(true));
    }
}
