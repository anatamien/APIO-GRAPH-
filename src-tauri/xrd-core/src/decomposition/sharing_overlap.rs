//! Exact equality of supported columns in the discrete sharing problem.
//! This is an additive ambiguity flag, not a rank or uncertainty estimate.
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub(super) struct Overlap {
    pub exact_groups: Vec<bool>,
    pub unsupported_count: usize,
}

pub(super) fn analyze(
    columns: &[Vec<f64>],
    weights: &[f64],
    dx: &[f64],
    active: &[usize],
) -> Overlap {
    let rows: Vec<_> = weights
        .iter()
        .zip(dx)
        .enumerate()
        .filter_map(|(i, (&w, &d))| (w * d > 0.).then_some(i))
        .collect();
    let mut exact_groups = vec![false; columns.len()];
    let mut unsupported_count = 0;
    let mut representatives: BTreeMap<[u8; 32], Vec<usize>> = BTreeMap::new();
    for &j in active {
        let c = &columns[j];
        let mut h = Sha256::new();
        let mut supported = false;
        for &i in &rows {
            let v = c[i];
            supported |= v > 0.;
            h.update(if v == 0. { [0; 8] } else { v.to_le_bytes() });
        }
        if !supported {
            unsupported_count += 1;
            continue;
        }
        let bucket = representatives.entry(h.finalize().into()).or_default();
        // Confirm exact numeric equality; a digest alone never establishes it.
        if let Some(&k) = bucket
            .iter()
            .find(|&&k| rows.iter().all(|&i| c[i] == columns[k][i]))
        {
            exact_groups[j] = true;
            exact_groups[k] = true;
        } else {
            bucket.push(j);
        }
    }
    Overlap {
        exact_groups,
        unsupported_count,
    }
}

pub(super) fn terminal_note(step: Option<(f64, f64)>, area_tolerance: f64) -> String {
    const PROFILE_SMALL: f64 = 1e-7;
    let Some((area, profile)) = step else {
        return "Fixed sharing terminal diagnostics unavailable.".into();
    };
    let area_label = if area <= area_tolerance {
        "area iteration tolerance met"
    } else {
        "area iteration tolerance not met"
    };
    let curve = if !profile.is_finite() {
        "profile step undefined"
    } else if profile <= PROFILE_SMALL {
        "profile step small"
    } else {
        "profile step above small-step threshold"
    };
    let shown = if profile.is_finite() {
        format!("{profile:.3e}")
    } else {
        "undefined".into()
    };
    format!(
        "Fixed sharing terminal diagnostics: {curve}; {area_label}. Relative weighted profile step {shown} (small-step reference {PROFILE_SMALL:.1e}); maximum scaled area step {area:.3e} (solver tolerance {area_tolerance:.1e}). This describes only the last step; it does not certify individual intensities."
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_columns_use_only_effective_rows_and_do_not_claim_near_or_zero_matches() {
        let c = vec![
            vec![1., 0., 99., 0.],
            vec![1., -0., 7., 0.],
            vec![1_f64.next_up(), 0., 0., 0.],
            vec![0., 0., 4., 0.],
            vec![1., 0., 0., 0.],
        ];
        let a = analyze(&c, &[1., 2., 0., 1.], &[1.; 4], &[0, 1, 2, 3]);
        assert_eq!(a.exact_groups, vec![true, true, false, false, false]);
        assert_eq!(a.unsupported_count, 1);
        let b = analyze(&c, &[1.; 4], &[1.; 4], &[0, 1, 2, 3]);
        assert_eq!(b.exact_groups, vec![false; 5]);
        assert_eq!(b.unsupported_count, 0);
    }
    #[test]
    fn terminal_labels_do_not_turn_a_small_profile_step_into_intensity_convergence() {
        let note = terminal_note(Some((2e-3, 4e-8)), 1e-8);
        assert!(note.contains("profile step small; area iteration tolerance not met"));
        assert!(note.contains("does not certify individual intensities"));
    }
}
