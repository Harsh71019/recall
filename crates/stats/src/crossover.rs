use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inference {
    pub exact_p: f64,
    pub exact_interval_95: [Option<f64>; 2],
    pub paired_block_interval_95: Option<[f64; 2]>,
}

pub fn infer(differences: &[f64]) -> Option<Inference> {
    let n = differences.len();
    if !(2..=16).contains(&n) || differences.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let total: f64 = differences.iter().sum();
    let assignments = 1 << n;
    let mut lower = Vec::with_capacity(assignments - 2);
    let mut upper = Vec::with_capacity(assignments - 2);
    // The all-positive and all-negative assignments tie the observed absolute statistic.
    let mut extreme = 2;
    let tolerance = differences.iter().map(|value| value.abs()).sum::<f64>() * 1e-12;
    // Each nontrivial sign subset is as extreme as the observed assignment exactly
    // between the two subset means. Every such interval contains the observed mean.
    for mask in 1..assignments - 1 {
        let mut plus = (0, 0.0);
        let mut minus = (0, 0.0);
        for (index, &value) in differences.iter().enumerate() {
            let group = if mask & (1 << index) == 0 {
                &mut plus
            } else {
                &mut minus
            };
            group.0 += 1;
            group.1 += value;
        }
        let a = plus.1 / f64::from(plus.0);
        let b = minus.1 / f64::from(minus.0);
        lower.push(a.min(b));
        upper.push(a.max(b));
        if (plus.1 - minus.1).abs() + tolerance >= total.abs() {
            extreme += 1;
        }
    }
    let exact_p = extreme as f64 / assignments as f64;
    let required = assignments / 20 + 1;
    let exact_interval_95 = if required <= 2 {
        [None, None]
    } else {
        let index = required - 3;
        let (_, low, _) = lower.select_nth_unstable_by(index, f64::total_cmp);
        let from_top = upper.len() - 1 - index;
        let (_, high, _) = upper.select_nth_unstable_by(from_top, f64::total_cmp);
        [Some(*low), Some(*high)]
    };
    Some(Inference {
        exact_p,
        exact_interval_95,
        paired_block_interval_95: (n >= 6).then(|| block_interval(differences)),
    })
}

fn block_interval(differences: &[f64]) -> [f64; 2] {
    let mut averages = [0.0; 1000];
    let mut seed = 0x190b_ea11_2c04_f175;
    for value in &mut averages {
        let mut sum = 0.0;
        let mut remaining = differences.len();
        while remaining > 0 {
            let index = crate::sample_index(&mut seed, differences.len());
            sum += differences[index];
            if remaining > 1 {
                sum += differences[(index + 1) % differences.len()];
            }
            remaining = remaining.saturating_sub(2);
        }
        *value = sum / differences.len() as f64;
    }
    averages.sort_unstable_by(f64::total_cmp);
    [averages[24], averages[975]]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_inversion_accounts_for_small_assignment_spaces() {
        let short = infer(&[1.0; 5]).unwrap();
        assert_eq!(short.exact_p, 2.0 / 32.0);
        assert_eq!(short.exact_interval_95, [None, None]);
        let strong = infer(&[1.0; 6]).unwrap();
        assert_eq!(strong.exact_p, 2.0 / 64.0);
        assert_eq!(strong.exact_interval_95, [Some(1.0), Some(1.0)]);
        assert_eq!(strong.paired_block_interval_95, Some([1.0, 1.0]));
    }
    #[test]
    fn shifted_null_endpoints_match_explicit_enumeration() {
        let differences = [1.25, 2.0, 0.25, 4.0, 2.5, 3.0, 1.0, 0.5];
        let inference = infer(&differences).unwrap();
        let [low, high] = inference.exact_interval_95.map(Option::unwrap);
        for (shift, accepted) in [
            (low - 1e-6, false),
            (low, true),
            ((low + high) / 2.0, true),
            (high, true),
            (high + 1e-6, false),
        ] {
            let shifted = differences.map(|value| value - shift);
            assert_eq!(infer(&shifted).unwrap().exact_p > 0.05, accepted);
        }
    }
}
