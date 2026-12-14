//! Inclusive, bounded observation exclusions. Source arrays are never changed.
use anyhow::{Result, ensure};
use serde::Serialize;

pub const MAX_INTERVALS: usize = 64;

#[derive(Clone, Debug, Serialize)]
pub struct ExclusionSummary {
    pub ranges: Vec<[f64; 2]>,
    pub included_count: usize,
    pub excluded_count: usize,
}

pub fn validate_ranges(ranges: &[[f64; 2]]) -> Result<()> {
    ensure!(ranges.len() <= MAX_INTERVALS, "XRD_EXCLUSION_LIMIT");
    for (i, &[lo, hi]) in ranges.iter().enumerate() {
        ensure!(
            lo.is_finite() && hi.is_finite() && lo >= 0. && lo < hi && hi <= 170.,
            "XRD_EXCLUSION_RANGE"
        );
        ensure!(i == 0 || lo > ranges[i - 1][1], "XRD_EXCLUSION_ORDER");
    }
    Ok(())
}

pub fn contains(ranges: &[[f64; 2]], x: f64) -> bool {
    let at = ranges.partition_point(|r| r[1] < x);
    at < ranges.len() && x >= ranges[at][0]
}

/// One linear sweep over increasing coordinates and canonical disjoint ranges.
pub fn apply_weights(x: &[f64], weights: &mut [f64], ranges: &[[f64; 2]]) -> Result<usize> {
    validate_ranges(ranges)?;
    ensure!(
        x.len() == weights.len()
            && x.windows(2).all(|p| p[0] < p[1])
            && x.iter().all(|v| v.is_finite()),
        "XRD_EXCLUSION_GRID"
    );
    let mut at = 0;
    let mut excluded = 0;
    for (&x, w) in x.iter().zip(weights) {
        while at < ranges.len() && ranges[at][1] < x {
            at += 1;
        }
        if at < ranges.len() && x >= ranges[at][0] {
            *w = 0.;
            excluded += 1;
        }
    }
    Ok(excluded)
}
