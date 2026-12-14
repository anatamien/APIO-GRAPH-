use anyhow::{Context, Result, ensure};
use nalgebra::{DMatrix, DVector};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub two_theta_deg: f64,
    pub level: f64,
    pub tolerance: f64,
}

impl Anchor {
    pub fn new(two_theta_deg: f64, level: f64, tolerance: f64) -> Self {
        Self {
            two_theta_deg,
            level,
            tolerance,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnchorSet {
    pub anchors: Vec<Anchor>,
    #[serde(default)]
    pub reviewed: bool,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub independent_of_profile: bool,
}

#[derive(Serialize)]
pub struct Diagnostics {
    pub method: &'static str,
    pub source: String,
    pub reviewed: bool,
    pub anchors: Vec<Anchor>,
    pub maximum_initial_support_error_in_tolerances: f64,
    pub maximum_refined_shift_in_tolerances: f64,
    pub maximum_refined_support_error_in_tolerances: f64,
    pub restraints_are_hard_bounds: bool,
    pub relative_restraint_scale_pct: f64,
}

impl Diagnostics {
    pub fn requires_review(&self) -> bool {
        self.maximum_initial_support_error_in_tolerances > 2.0
            || self.maximum_refined_shift_in_tolerances > 2.0
            || self.maximum_refined_support_error_in_tolerances > 2.0
    }
}

#[derive(Deserialize)]
struct Entry {
    input: String,
    #[serde(flatten)]
    set: AnchorSet,
}

#[derive(Deserialize)]
struct Manifest {
    profiles: Vec<Entry>,
}

pub fn path_key(path: &Path) -> String {
    path.to_string_lossy()
        .trim_start_matches(r"\\?\")
        .replace('\\', "/")
        .to_lowercase()
}

pub fn read_manifest(path: &Path) -> Result<BTreeMap<String, AnchorSet>> {
    let manifest: Manifest = serde_json::from_slice(&fs::read(path)?)?;
    let mut out = BTreeMap::new();
    for e in manifest.profiles {
        validate(&e.set.anchors)?;
        let path =
            fs::canonicalize(&e.input).with_context(|| format!("anchor input {}", e.input))?;
        ensure!(
            out.insert(path_key(&path), e.set).is_none(),
            "duplicate anchor input {}",
            e.input
        );
    }
    ensure!(!out.is_empty(), "empty anchor manifest");
    Ok(out)
}

pub fn validate(points: &[Anchor]) -> Result<()> {
    ensure!(
        (4..=64).contains(&points.len()),
        "background needs 4..64 ordered supports"
    );
    ensure!(
        points.iter().all(|p| p.two_theta_deg.is_finite()
            && (-180.0..=180.0).contains(&p.two_theta_deg)
            && p.level.is_finite()
            && p.level >= 0.0
            && p.tolerance.is_finite()
            && p.tolerance > 0.0),
        "invalid background support level or tolerance"
    );
    ensure!(
        points
            .windows(2)
            .all(|p| p[1].two_theta_deg > p[0].two_theta_deg),
        "background support angles must increase"
    );
    Ok(())
}

pub fn require_independent_background(set: Option<&AnchorSet>, anchored: bool) -> Result<()> {
    ensure!(
        !anchored || set.is_none_or(|s| s.independent_of_profile),
        "held-out validation requires independent background supports; reviewed supports derived from this same profile cannot be reused as independent training data"
    );
    Ok(())
}

pub struct Plan {
    pub knots: Vec<f64>,
    pub coefficients: Vec<f64>,
    pub anchors: Vec<Anchor>,
}

pub fn basis(x: f64, knots: &[f64]) -> Vec<f64> {
    let last = knots.len() - 1;
    if x >= knots[last] {
        let mut out = vec![0.0; last - 3];
        *out.last_mut().unwrap() = 1.0;
        return out;
    }
    let mut b: Vec<f64> = knots
        .windows(2)
        .map(|k| if k[0] <= x && x < k[1] { 1.0 } else { 0.0 })
        .collect();
    for degree in 1..=3 {
        for i in 0..last - degree {
            let l = knots[i + degree] - knots[i];
            let r = knots[i + degree + 1] - knots[i + 1];
            b[i] = (if l > 0.0 {
                (x - knots[i]) / l * b[i]
            } else {
                0.0
            }) + (if r > 0.0 {
                (knots[i + degree + 1] - x) / r * b[i + 1]
            } else {
                0.0
            });
        }
    }
    b.truncate(last - 3);
    b
}

impl Plan {
    pub fn new(lo: f64, hi: f64, anchors: &[Anchor], step: f64) -> Result<Self> {
        validate(anchors)?;
        ensure!(
            lo < hi && (2.0..=40.0).contains(&step),
            "invalid background range or step"
        );
        ensure!(
            anchors[0].two_theta_deg <= lo + 1e-6
                && anchors.last().unwrap().two_theta_deg >= hi - 1e-6,
            "background supports must cover the fitted range"
        );
        // Preserve the coordinate system of supplied supports for subrange fits.
        let lo = anchors[0].two_theta_deg;
        let hi = anchors.last().unwrap().two_theta_deg;
        let mut knots = vec![lo; 4];
        let mut x = lo + step;
        while x < hi - 0.3 * step {
            knots.push(x);
            x += step;
        }
        knots.extend([hi; 4]);
        let n = knots.len() - 4;
        let mut h = DMatrix::<f64>::zeros(n, n);
        let mut g = DVector::<f64>::zeros(n);
        for a in anchors {
            let b = basis(a.two_theta_deg.clamp(lo, hi), &knots);
            let w = 1.0 / a.tolerance.powi(2);
            for i in 0..n {
                g[i] += w * b[i] * a.level;
                for j in 0..n {
                    h[(i, j)] += w * b[i] * b[j];
                }
            }
        }
        let mut plan = Self {
            knots,
            coefficients: vec![],
            anchors: anchors.to_vec(),
        };
        for row in plan.curvature_rows(step) {
            for i in 0..n {
                for j in 0..n {
                    h[(i, j)] += row[i] * row[j];
                }
            }
        }
        let ridge = h.diagonal().iter().copied().fold(0.0, f64::max) * 1e-12;
        for i in 0..n {
            h[(i, i)] += ridge.max(1e-20);
        }
        let mut c = vec![anchors.iter().map(|a| a.level).sum::<f64>() / anchors.len() as f64; n];
        for _ in 0..6000 {
            let mut change: f64 = 0.0;
            for i in 0..n {
                let r = g[i]
                    - (0..n)
                        .filter(|&j| j != i)
                        .map(|j| h[(i, j)] * c[j])
                        .sum::<f64>();
                let v = (r / h[(i, i)]).max(0.0);
                change = change.max((v - c[i]).abs());
                c[i] = v;
            }
            if change < 1e-10 * c.iter().copied().fold(1.0, f64::max) {
                break;
            }
        }
        plan.coefficients = c;
        Ok(plan)
    }

    pub fn value(&self, x: f64) -> f64 {
        basis(
            x.clamp(self.knots[0], *self.knots.last().unwrap()),
            &self.knots,
        )
        .iter()
        .zip(&self.coefficients)
        .map(|(a, b)| a * b)
        .sum()
    }

    pub fn curvature_rows(&self, step: f64) -> Vec<Vec<f64>> {
        let lo = self.knots[0];
        let hi = *self.knots.last().unwrap();
        let dx = 0.5_f64.min(step / 8.0);
        let mean_w = self
            .anchors
            .iter()
            .map(|a| 1.0 / a.tolerance.powi(2))
            .sum::<f64>()
            / self.anchors.len() as f64;
        let strength = (0.05 * mean_w * step.powi(3) * dx).sqrt() / dx.powi(2);
        let mut rows = Vec::new();
        let mut x = lo + dx;
        while x < hi - dx {
            let a = basis(x - dx, &self.knots);
            let b = basis(x, &self.knots);
            let c = basis(x + dx, &self.knots);
            rows.push(
                a.iter()
                    .zip(b)
                    .zip(c)
                    .map(|((a, b), c)| strength * (a - 2.0 * b + c))
                    .collect(),
            );
            x += dx;
        }
        rows
    }
}

pub fn initial_curve(x: &[f64], anchors: &[Anchor], step: f64) -> Result<Vec<f64>> {
    ensure!(x.len() >= 2, "not enough background coordinates");
    let plan = Plan::new(x[0], *x.last().unwrap(), anchors, step)?;
    Ok(x.iter().map(|&x| plan.value(x)).collect())
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

pub fn estimate_anchors(
    x: &[f64],
    y: &[f64],
    w: &[f64],
    holdout: Option<[f64; 2]>,
) -> Result<Vec<Anchor>> {
    ensure!(
        x.len() == y.len() && x.len() == w.len() && x.len() >= 40,
        "invalid auto-background data"
    );
    let valid = |i: usize| w[i] > 0.0 && !holdout.is_some_and(|[a, b]| (a..=b).contains(&x[i]));
    let mut differences: Vec<f64> = (1..x.len() - 1)
        .filter(|&i| valid(i - 1) && valid(i) && valid(i + 1))
        .map(|i| (y[i - 1] - 2.0 * y[i] + y[i + 1]).abs())
        .collect();
    ensure!(
        !differences.is_empty(),
        "no background training observations"
    );
    let noise = median(&mut differences) / (6.0_f64.sqrt() * 0.67448975);
    let lo = x[0];
    let hi = *x.last().unwrap();
    let bins = ((hi - lo) / 6.0).round().clamp(5.0, 16.0) as usize;
    let width = (hi - lo) / bins as f64;
    let mut points = Vec::new();
    for j in 0..bins {
        let a = lo + j as f64 * width;
        let b = if j + 1 == bins { hi + 1e-8 } else { a + width };
        let mut samples: Vec<usize> = (0..x.len())
            .filter(|&i| valid(i) && x[i] >= a && x[i] < b)
            .collect();
        if samples.len() < 6 {
            continue;
        }
        samples.sort_by(|&a, &b| y[a].total_cmp(&y[b]));
        let low = samples.len() * 15 / 100;
        let high = (samples.len() * 35 / 100).max(low + 1);
        let samples = &samples[low..high];
        let xx = samples.iter().map(|&i| x[i]).sum::<f64>() / samples.len() as f64;
        let level = (samples.iter().map(|&i| y[i]).sum::<f64>() / samples.len() as f64
            + 0.67448975 * noise)
            .max(0.0);
        points.push(Anchor::new(
            xx,
            level,
            (noise * 1.5).max(0.005 * level).max(0.1),
        ));
    }
    ensure!(
        points.len() >= 4,
        "not enough unmasked background support intervals"
    );
    let endpoint = |x: f64, a: &Anchor, b: &Anchor| {
        Anchor::new(
            x,
            (a.level
                + (x - a.two_theta_deg) * (b.level - a.level)
                    / (b.two_theta_deg - a.two_theta_deg))
                .max(0.0),
            a.tolerance.max(b.tolerance),
        )
    };
    let first = endpoint(lo, &points[0], &points[1]);
    let n = points.len();
    let last = endpoint(hi, &points[n - 2], &points[n - 1]);
    points.insert(0, first);
    points.push(last);
    validate(&points)?;
    Ok(points)
}

pub(crate) struct FixedBackgroundFloor {
    pub rwp_pct: f64,
    pub first_degree_exceeded: usize,
    pub first_degree_included: usize,
}

// For each observed point, every proposed nonnegative peak contribution
// only increases a background value if it already exceeds the observation.
pub(crate) fn fixed_floor(
    x: &[f64],
    observed: &[f64],
    baseline: &[f64],
    weights: &[f64],
) -> Option<FixedBackgroundFloor> {
    let edge = x.first()? + 1.;
    let (mut forced, mut signal) = (0_f64, 0_f64);
    let (mut first_degree_exceeded, mut first_degree_included) = (0, 0);
    for (((&angle, &y), &b), &w) in x.iter().zip(observed).zip(baseline).zip(weights) {
        if w <= 0. {
            continue;
        }
        let root_weight = w.sqrt();
        let overshoot = (b - y).max(0.);
        forced = forced.hypot(root_weight * overshoot);
        signal = signal.hypot(root_weight * y);
        if angle < edge {
            first_degree_included += 1;
            first_degree_exceeded += usize::from(overshoot > 1e-12 * b.abs().max(y.abs()));
        }
    }
    let lower_bound = forced / signal;
    if !lower_bound.is_finite() || lower_bound <= 1e-12 {
        return None;
    }
    Some(FixedBackgroundFloor {
        rwp_pct: 100. * lower_bound,
        first_degree_exceeded,
        first_degree_included,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_background_floor_ignores_masked_points_and_cannot_be_removed_by_peaks() {
        let x = [5., 5.2, 5.6, 6., 6.4];
        let counts: [f64; 5] = [10.; 5];
        let baseline = [12., 1e10, 14., 7., 8.];
        let weights = [1., 0., 4., 1., 4.];
        let floor = fixed_floor(&x, &counts, &baseline, &weights).unwrap();
        let wanted = 100. * (68_f64 / 1000.).sqrt();
        assert!((floor.rwp_pct - wanted).abs() < 1e-12);
        assert_eq!(
            (floor.first_degree_exceeded, floor.first_degree_included),
            (2, 2)
        );
        for peaks in [[0.; 5], [0., 5., 0., 3., 2.], [1., 10., 50., 4., 2.]] {
            let mismatch = (0..5)
                .map(|i| (counts[i] - (baseline[i] + peaks[i])).powi(2) * weights[i])
                .sum::<f64>();
            assert!(100. * (mismatch / 1000.).sqrt() >= wanted);
        }
        assert!(fixed_floor(&x, &counts, &[9.; 5], &weights).is_none());
        assert!(fixed_floor(&x, &counts, &[10. + 2e-15; 5], &weights).is_none());
    }

    // A false implementation that follows the broad peak instead of the supplied
    // baseline supports must fail this test. The expected baseline is independent.
    #[test]
    fn supplied_supports_preserve_a_broad_signal_and_reject_invalid_coordinates() {
        let points = [
            Anchor::new(5.0, 105.0, 0.3),
            Anchor::new(20.0, 120.0, 0.3),
            Anchor::new(40.0, 140.0, 0.3),
            Anchor::new(60.0, 160.0, 0.3),
            Anchor::new(75.0, 175.0, 0.3),
        ];
        let x: Vec<f64> = (0..701).map(|i| 5.0 + 0.1 * i as f64).collect();
        let curve = initial_curve(&x, &points, 10.0).unwrap();
        for (&x, &b) in x.iter().zip(&curve) {
            assert!((b - (100.0 + x)).abs() < 0.8);
            assert!(b >= 0.0);
        }
        let mut invalid = points.to_vec();
        invalid[2].two_theta_deg = 19.0;
        assert!(initial_curve(&x, &invalid, 10.0).is_err());
        invalid = points.to_vec();
        invalid[2].tolerance = 0.0;
        assert!(initial_curve(&x, &invalid, 10.0).is_err());
    }

    #[test]
    fn auto_supports_ignore_held_out_observations() {
        let x: Vec<f64> = (0..701).map(|i| 5.0 + 0.1 * i as f64).collect();
        let mut y: Vec<f64> = x.iter().map(|v| 200.0 + v).collect();
        let mut w = vec![1.0; x.len()];
        let before = estimate_anchors(&x, &y, &w, Some([22.0, 25.0])).unwrap();
        for (i, &a) in x.iter().enumerate() {
            if (22.0..=25.0).contains(&a) {
                y[i] = 1e9;
                w[i] = 1e9;
            }
        }
        let after = estimate_anchors(&x, &y, &w, Some([22.0, 25.0])).unwrap();
        assert_eq!(before, after);
        assert!(
            before
                .iter()
                .all(|a| !(22.0..=25.0).contains(&a.two_theta_deg))
        );
    }

    #[test]
    fn narrowing_fit_range_does_not_move_external_supports_to_its_endpoints() {
        let anchors = [5.0, 15.0, 30.0, 50.0, 75.0].map(|x| Anchor::new(x, 100.0 + x, 0.3));
        let x: Vec<f64> = (0..401).map(|i| 20.0 + 0.1 * i as f64).collect();
        let b = initial_curve(&x, &anchors, 10.0).unwrap();
        assert!((b[0] - 120.0).abs() < 0.8, "left={}", b[0]);
        assert!((b[400] - 160.0).abs() < 0.8, "right={}", b[400]);
    }

    #[test]
    fn manifest_rejects_duplicate_input_paths_instead_of_overwriting_supports() {
        let dir = std::env::temp_dir();
        let stem = format!("xrd-anchor-test-{}", std::process::id());
        let input = dir.join(format!("{stem}.txt"));
        let manifest = dir.join(format!("{stem}.json"));
        std::fs::write(&input, "5 10\n6 11\n").unwrap();
        let points = [5.0, 20.0, 40.0, 75.0].map(|x| Anchor::new(x, 10.0, 0.5));
        let entry =
            serde_json::json!({"input":input,"anchors":points,"reviewed":true,"source":"test"});
        std::fs::write(
            &manifest,
            serde_json::to_vec(&serde_json::json!({"profiles":[entry.clone(),entry]})).unwrap(),
        )
        .unwrap();
        let error = read_manifest(&manifest).unwrap_err().to_string();
        assert!(error.contains("duplicate anchor input"));
        std::fs::remove_file(input).unwrap();
        std::fs::remove_file(manifest).unwrap();
    }
}
