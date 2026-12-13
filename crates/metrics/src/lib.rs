use serde::{Deserialize, Serialize};

pub const SART_TRIALS: usize = 180;
pub const SART_NO_GO: usize = 21;
pub const SART_INTERVAL_MS: f64 = 1150.0;
pub const MIN_SPAN: usize = 2;
pub const MAX_SPAN: usize = 9;
pub const NBACK_N: usize = 2;
pub const NBACK_TRIALS: usize = 62;
pub const NBACK_TARGETS: usize = 20;
pub const NBACK_INTERVAL_MS: f64 = 3000.0;
pub const NBACK_LETTERS: &str = "BFHKMPRT";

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
#[serde(rename_all = "camelCase")]
pub struct NBackTrial {
    pub letter: char,
    pub onset_ms: f64,
    pub response_ms: Option<f64>,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "protocol", content = "trials")]
pub enum Trials {
    #[serde(rename = "sart-v1")]
    Sart(Vec<SartTrial>),
    #[serde(rename = "digit-span-v1")]
    DigitSpan(Vec<DigitTrial>),
    #[serde(rename = "n-back-v1")]
    NBack(Vec<NBackTrial>),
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
    #[serde(rename = "n-back-v1")]
    NBack {
        hits: usize,
        targets: usize,
        false_alarms: usize,
        non_targets: usize,
        d_prime: f64,
        mean_hit_rt_ms: Option<f64>,
    },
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
            Self::NBack(_) => "n-back-v1",
        }
    }

    pub fn validate(&self, complete: bool) -> bool {
        match self {
            Self::Sart(trials) => valid_sart(trials, complete),
            Self::DigitSpan(trials) => digit_scores(trials, complete).is_some(),
            Self::NBack(trials) => valid_nback(trials, complete),
        }
    }

    pub fn score(&self) -> Option<Score> {
        match self {
            Self::Sart(trials) => Some(score_sart(trials)),
            Self::DigitSpan(trials) => {
                let [forward, backward] = digit_scores(trials, true)?;
                Some(Score::DigitSpan { forward, backward })
            }
            Self::NBack(trials) => Some(score_nback(trials)),
        }
    }
}

/// Whether trial `index` repeats the letter shown `NBACK_N` trials earlier.
pub fn nback_target(trials: &[NBackTrial], index: usize) -> bool {
    index >= NBACK_N && trials[index].letter == trials[index - NBACK_N].letter
}

fn valid_nback(trials: &[NBackTrial], complete: bool) -> bool {
    if trials.len() > NBACK_TRIALS || (complete && trials.len() != NBACK_TRIALS) {
        return false;
    }
    let targets = (0..trials.len())
        .filter(|&index| nback_target(trials, index))
        .count();
    targets <= NBACK_TARGETS
        && (!complete || targets == NBACK_TARGETS)
        && trials.iter().enumerate().all(|(index, trial)| {
            let onset = index as f64 * NBACK_INTERVAL_MS;
            NBACK_LETTERS.contains(trial.letter)
                && (onset..=onset + 150.0).contains(&trial.onset_ms)
                && trial.response_ms.is_none_or(|response| {
                    (trial.onset_ms..=onset + NBACK_INTERVAL_MS).contains(&response)
                })
        })
}

/// Signal-detection counts over scorable trials (those after the first `NBACK_N`).
pub fn nback_counts<'a>(trials: impl IntoIterator<Item = (bool, &'a NBackTrial)>) -> [usize; 4] {
    let mut counts = [0; 4];
    for (target, trial) in trials {
        let responded = trial.response_ms.is_some();
        counts[usize::from(!target) * 2 + usize::from(!responded)] += 1;
    }
    // [hits, misses, false alarms, correct rejections]
    counts
}

/// d′ with the log-linear correction (Hautus, 1995), finite at perfect or zero rates.
pub fn d_prime(hits: usize, targets: usize, false_alarms: usize, non_targets: usize) -> f64 {
    let hit_rate = (hits as f64 + 0.5) / (targets as f64 + 1.0);
    let false_alarm_rate = (false_alarms as f64 + 0.5) / (non_targets as f64 + 1.0);
    inverse_normal(hit_rate) - inverse_normal(false_alarm_rate)
}

fn score_nback(trials: &[NBackTrial]) -> Score {
    let scorable =
        || (NBACK_N..trials.len()).map(|index| (nback_target(trials, index), &trials[index]));
    let [hits, misses, false_alarms, rejections] = nback_counts(scorable());
    let rts: Vec<f64> = scorable()
        .filter(|(target, _)| *target)
        .filter_map(|(_, trial)| trial.response_ms.map(|response| response - trial.onset_ms))
        .collect();
    Score::NBack {
        hits,
        targets: hits + misses,
        false_alarms,
        non_targets: false_alarms + rejections,
        d_prime: d_prime(hits, hits + misses, false_alarms, false_alarms + rejections),
        mean_hit_rt_ms: (!rts.is_empty()).then(|| rts.iter().sum::<f64>() / rts.len() as f64),
    }
}

/// Inverse standard normal CDF (Acklam's rational approximation, relative error < 1.2e-9).
pub fn inverse_normal(p: f64) -> f64 {
    const A: [f64; 6] = [
        -3.969683028665376e1,
        2.209460984245205e2,
        -2.759285104469687e2,
        1.383577518672690e2,
        -3.066479806614716e1,
        2.506628277459239,
    ];
    const B: [f64; 5] = [
        -5.447609879822406e1,
        1.615858368580409e2,
        -1.556989798598866e2,
        6.680131188771972e1,
        -1.328068155288572e1,
    ];
    const C: [f64; 6] = [
        -7.784894002430293e-3,
        -3.223964580411365e-1,
        -2.400758277161838,
        -2.549732539343734,
        4.374664141464968,
        2.938163982698783,
    ];
    const D: [f64; 4] = [
        7.784695709041462e-3,
        3.224671290700398e-1,
        2.445134137142996,
        3.754408661907416,
    ];
    let tail = |q: f64| {
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    };
    if p < 0.02425 {
        tail((-2.0 * p.ln()).sqrt())
    } else if p > 1.0 - 0.02425 {
        -tail((-2.0 * (1.0 - p).ln()).sqrt())
    } else {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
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

    fn nback(letters: &str, responses: &[usize]) -> Vec<NBackTrial> {
        letters
            .chars()
            .enumerate()
            .map(|(index, letter)| {
                let onset_ms = index as f64 * NBACK_INTERVAL_MS + 5.0;
                NBackTrial {
                    letter,
                    onset_ms,
                    response_ms: responses.contains(&index).then_some(onset_ms + 600.0),
                }
            })
            .collect()
    }

    fn nback_letters() -> String {
        // 20 targets among 60 scorable trials, no accidental repeats.
        let base = "BFHKMPRT".as_bytes();
        let mut letters: Vec<u8> = vec![b'B', b'F'];
        for index in 2..NBACK_TRIALS {
            let target = (index - 2) % 3 == 0;
            let back = letters[index - 2];
            let letter = if target {
                back
            } else {
                *base
                    .iter()
                    .find(|&&c| {
                        c != back
                            && c != letters[index - 1]
                            && Some(&c) != letters.get(index.wrapping_sub(3))
                    })
                    .unwrap()
            };
            letters.push(letter);
        }
        String::from_utf8(letters).unwrap()
    }

    #[test]
    fn nback_scores_hits_false_alarms_and_d_prime() {
        let letters = nback_letters();
        let probe = nback(&letters, &[]);
        let targets: Vec<usize> = (0..NBACK_TRIALS)
            .filter(|&index| nback_target(&probe, index))
            .collect();
        assert_eq!(targets.len(), NBACK_TARGETS);
        let non_target = (NBACK_N..NBACK_TRIALS)
            .find(|index| !targets.contains(index))
            .unwrap();
        let mut responses = targets[..15].to_vec();
        responses.push(non_target);
        let trials = Trials::NBack(nback(&letters, &responses));
        assert!(trials.validate(true));
        let Some(Score::NBack {
            hits,
            targets,
            false_alarms,
            non_targets,
            d_prime: d,
            mean_hit_rt_ms,
        }) = trials.score()
        else {
            panic!()
        };
        assert_eq!((hits, targets, false_alarms, non_targets), (15, 20, 1, 40));
        assert!((d - (inverse_normal(15.5 / 21.0) - inverse_normal(1.5 / 41.0))).abs() < 1e-12);
        assert_eq!(mean_hit_rt_ms, Some(600.0));
        assert!(!Trials::NBack(nback(&letters[..40], &[])).validate(true));
        assert!(Trials::NBack(nback(&letters[..40], &[])).validate(false));
        assert!(!Trials::NBack(nback(&letters.replace('B', "A"), &[])).validate(false));
    }

    #[test]
    fn inverse_normal_matches_reference_quantiles() {
        for (p, z) in [
            (0.5, 0.0),
            (0.975, 1.959963984540054),
            (0.01, -2.326347874040841),
            (0.8413447460685429, 1.0),
        ] {
            assert!((inverse_normal(p) - z).abs() < 1e-8, "{p}");
        }
    }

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
