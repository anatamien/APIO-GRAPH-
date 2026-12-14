//! Fixed-grid stress diagnostic, **not** a correction, fit or acceptance rule.
//!
//! Use the angular dependence of a conventional unpolarized, symmetric powder
//! *area* coefficient A(t) = (1 + cos² t) / (sin²(t/2) cos(t/2)), t = 2θ.
//! Its constant normalization cancels. Evaluating A at each row here is a
//! deliberate perturbation, not a physical pointwise line-shape model.
//! See FullProf manual (2001), Eq. 3.26 (K=1/2, CTHM=1); for the distinction
//! between area and pointwise factors see Dinnebier & Scardi (2023), §7.2.
//!
//! For center t_k and fixed Voigt samples V_ik, set R_ik = A(x_i)/A(t_k).
//! Report B_k = Σ_i w_i V_ik |R_ik − 1| / Σ_i w_i V_ik on each partition.
//! For any fixed nonnegative areas a_k with positive total signal, the
//! triangle inequality bounds the weighted L¹ change of Σ_k a_k V_ik when
//! replacing V_ik by V_ik R_ik by max(B_k) times its original weighted L¹
//! norm. The scale and areas do not refit, and no background is included.
//! This is an identity/inequality for the supplied discrete samples in real
//! arithmetic, not an outward-rounded interval for a continuum, an estimate
//! of bias in fitted parameters, or a test of instrument/sample suitability.

use crate::{
    profile,
    structural_projection::v1::{Geometry, preflight},
    structure_input::FixedProfileGeometry,
};
use anyhow::{Result, ensure};

#[derive(Debug)]
pub struct Variation {
    pub train: Subset,
    /// Absent if no rows were held out. No dummy zero score.
    pub held_out: Option<Subset>,
}

#[derive(Debug)]
pub struct Subset {
    pub rows: usize,
    /// Fractional changes, not percentages. Input order, including ties.
    pub per_center: Vec<f64>,
    /// Number of exact-zero Voigt samples per center in this partition.
    /// The mathematical kernel is positive; these zeros are numerical tails.
    pub underflow_rows: Vec<usize>,
    /// Kernel mass on rows whose linear weights were divided by their maximum.
    pub normalized_kernel_mass: Vec<f64>,
    /// First maximum, zero-based in the input center list.
    pub worst_index: usize,
    pub maximum: f64,
}

struct Row {
    angle: f64,
    weight: f64,
    area: f64,
}

pub(crate) fn coefficient(angle: f64) -> Result<f64> {
    ensure!(angle > 0. && angle < 180., "XRD_LP_VARIATION_ANGLE");
    let s = (0.5 * angle).to_radians().sin();
    // Complementary angle avoids cos(π/2) cancellation near backscattering.
    let c = (0.5 * (180. - angle)).to_radians().sin();
    let area = (1. + angle.to_radians().cos().powi(2)) / (s * s * c);
    ensure!(area.is_finite() && area > 0., "XRD_LP_VARIATION_SINGULAR");
    Ok(area)
}

/// All angles and component FWHMs are in degrees 2θ. The positive linear
/// quadrature is supplied explicitly, never squared or reconstructed after
/// splitting rows. The caller chooses its meaning on irregular/masked grids.
/// Centers need not be sorted or in the sampled window. Their wavelength
/// consistency and completeness are *not* certified here. The fixed geometry
/// undergoes the same preflight as the forward model, including its work cap.
pub fn diagnose(
    two_theta_deg: &[f64],
    centers_deg: &[f64],
    quadrature: &[f64],
    held_out: Option<&[bool]>,
    geometry: FixedProfileGeometry,
) -> Result<Variation> {
    let n = two_theta_deg.len();
    ensure!(
        quadrature.len() == n && held_out.is_none_or(|h| h.len() == n),
        "XRD_LP_VARIATION_SHAPE"
    );
    let g = Geometry {
        wavelength_a: geometry.wavelength_a,
        gaussian_fwhm_deg: geometry.gaussian_fwhm_deg,
        lorentzian_fwhm_deg: geometry.lorentzian_fwhm_deg,
    };
    preflight(two_theta_deg, g, centers_deg.len())
        .map_err(|e| anyhow::anyhow!("XRD_LP_VARIATION_PREFLIGHT: {e:?}"))?;
    let centers = centers_deg
        .iter()
        .map(|&x| Ok((x, coefficient(x)?)))
        .collect::<Result<Vec<_>>>()?;
    let mut train = Vec::new();
    let mut held = Vec::new();
    for (i, (&angle, &weight)) in two_theta_deg.iter().zip(quadrature).enumerate() {
        ensure!(
            weight > 0. && weight.is_finite(),
            "XRD_LP_VARIATION_WEIGHT: row {i}"
        );
        let row = Row {
            angle,
            weight,
            area: coefficient(angle)?,
        };
        if held_out.is_some_and(|h| h[i]) {
            held.push(row);
        } else {
            train.push(row);
        }
    }
    ensure!(!train.is_empty(), "XRD_LP_VARIATION_NO_TRAIN");
    Ok(Variation {
        train: summarize(train, &centers, g, "train")?,
        held_out: if held.is_empty() {
            None
        } else {
            Some(summarize(held, &centers, g, "held")?)
        },
    })
}

#[derive(Default)]
struct Sum {
    total: f64,
    correction: f64,
}

impl Sum {
    fn add(&mut self, value: f64) {
        let term = value - self.correction;
        let next = self.total + term;
        self.correction = (next - self.total) - term;
        self.total = next;
    }
}

fn summarize(
    mut rows: Vec<Row>,
    centers: &[(f64, f64)],
    g: Geometry,
    label: &str,
) -> Result<Subset> {
    // Scale each partition independently: neither absolute units nor a
    // held-out weight can change the relative precision of training weights.
    let peak = rows.iter().map(|r| r.weight).fold(0., f64::max);
    for row in &mut rows {
        row.weight /= peak;
        ensure!(
            row.weight.is_normal(),
            "XRD_LP_VARIATION_WEIGHT_RANGE: {label}"
        );
    }
    let mut report = Subset {
        rows: rows.len(),
        per_center: Vec::with_capacity(centers.len()),
        underflow_rows: Vec::with_capacity(centers.len()),
        normalized_kernel_mass: Vec::with_capacity(centers.len()),
        worst_index: 0,
        maximum: 0.,
    };
    for (k, &(center, area)) in centers.iter().enumerate() {
        let mut mass = Sum::default();
        let mut change = Sum::default();
        let mut underflow = 0;
        let mut nonzero = false;
        for row in &rows {
            let v = profile::voigt(
                row.angle - center,
                g.gaussian_fwhm_deg,
                g.lorentzian_fwhm_deg,
            )?;
            if v == 0. {
                underflow += 1;
                continue;
            }
            let term = row.weight * v;
            let stress = (row.area - area).abs() / area;
            ensure!(
                term > 0. && stress.is_finite(),
                "XRD_LP_VARIATION_NUMERIC: {label} center {k}"
            );
            nonzero |= stress > 0.;
            mass.add(term);
            change.add(term * stress);
        }
        // No resolved denominator on even one requested column is a refusal,
        // never a zero score or an excuse to drop that reflection.
        ensure!(
            mass.total.is_normal() && mass.total > 0.,
            "XRD_LP_VARIATION_UNRESOLVED: {label} center {k}"
        );
        let value = change.total / mass.total;
        ensure!(
            !nonzero || (change.total.is_normal() && value.is_normal() && value > 0.),
            "XRD_LP_VARIATION_NUMERIC: {label} center {k}"
        );
        report.per_center.push(value);
        report.underflow_rows.push(underflow);
        report.normalized_kernel_mass.push(mass.total);
        if value > report.maximum {
            report.maximum = value;
            report.worst_index = k;
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: FixedProfileGeometry = FixedProfileGeometry {
        wavelength_a: 1.540593,
        gaussian_fwhm_deg: 0.,
        lorentzian_fwhm_deg: 12.,
    };

    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() <= 2e-12 * expected.abs().max(1.),
            "{actual} != {expected}"
        );
    }

    #[test]
    fn exact_three_angle_ratios_use_linear_weights_and_independent_partitions() {
        // A(60,90,120) = (10/sqrt(3), 2sqrt(2), 10/3). A Cauchy with HWHM 6
        // at distance 60 has exactly 1/101 of the central density.
        let x = [60., 90., 120.];
        let centers = [60., 120., 60.]; // coincident signed partners, no dedup
        let held = [false, true, false];
        for k in [1., 1e-200, 1e200] {
            let weights = [k, 2. * k, 4. * k];
            let out = diagnose(&x, &centers, &weights, Some(&held), L).unwrap();
            let train = out.train;
            assert_eq!(train.rows, 2);
            let root3 = 3_f64.sqrt();
            close(train.per_center[0], (1. - 1. / root3) * 4. / 105.);
            close(train.per_center[1], (root3 - 1.) / 405.);
            assert_eq!(train.per_center[2], train.per_center[0]);
            assert_eq!(train.worst_index, 0);
            assert_eq!(train.maximum, train.per_center[0]);
            let test = out.held_out.unwrap();
            assert_eq!(test.rows, 1);
            close(test.per_center[0], 1. - 6_f64.sqrt() / 5.);
            close(test.per_center[1], 1. - 3. * 2_f64.sqrt() / 5.);
            assert_eq!(test.worst_index, 0);
            assert_eq!(test.maximum, test.per_center[0]);
        }
    }

    #[test]
    fn equal_fwhm_does_not_bound_grid_stress_by_itself() {
        // Independent scipy.special.voigt_profile, W=0.2 degrees in all three
        // cases (mixed G root solves V(.1)=V(0)/2), full trapezoidal grid.
        let x: Vec<_> = (0..=12100).map(|i| 5. + f64::from(i) * 0.01).collect();
        let mut weights = vec![1.; x.len()];
        weights[0] = 0.5;
        *weights.last_mut().unwrap() = 0.5;
        for (g, l, at_10, at_60) in [
            (0.2, 0., 0.01366055267533959, 0.0025236687859400936),
            (
                0.17174806462184627,
                0.05,
                0.025701003900921372,
                0.008151674643639365,
            ),
            (0., 0.2, 0.05924414758769442, 0.024538323049703128),
        ] {
            let geometry = FixedProfileGeometry {
                gaussian_fwhm_deg: g,
                lorentzian_fwhm_deg: l,
                ..L
            };
            let out = diagnose(&x, &[60., 10.], &weights, None, geometry).unwrap();
            assert!(out.held_out.is_none());
            assert_eq!(out.train.rows, x.len());
            assert_eq!(out.train.worst_index, 1);
            close(out.train.per_center[0], at_60);
            close(out.train.maximum, at_10);
        }
    }

    #[test]
    fn nonnegative_mixture_on_irregular_grid_obeys_the_reported_bound() {
        let x = [17., 19., 23., 28., 90., 130.];
        let centers = [24., 65., 140.]; // tails outside the grid contribute too
        let q = [1., 3., 4.5, 33.5, 51., 20.];
        let out = diagnose(&x, &centers, &q, Some(&[false; 6]), L).unwrap();
        assert!(out.held_out.is_none());
        let a = |x: f64| {
            let t = x.to_radians();
            2. * (1. + t.cos().powi(2)) / ((0.5 * t).sin() * t.sin())
        };
        let mut baseline = 0.;
        let mut difference = 0.;
        for (&angle, &weight) in x.iter().zip(&q) {
            let mut raw = 0.;
            let mut perturbed = 0.;
            for (&t, area) in centers.iter().zip([0.1, 200., 13.]) {
                let v = area / (36. + (t - angle).powi(2));
                raw += v;
                perturbed += v * a(angle) / a(t);
            }
            baseline += weight * raw;
            difference += weight * (perturbed - raw).abs();
        }
        let measured = difference / baseline;
        assert!(measured > 0. && measured <= out.train.maximum);
    }

    #[test]
    fn malformed_or_singular_inputs_and_excess_work_are_rejected() {
        let run = |x: &[f64], c: &[f64], w: &[f64], h: Option<&[bool]>| {
            diagnose(x, c, w, h, L).unwrap_err().to_string()
        };
        let x = [5., 8.];
        let w = [1., 1.];
        for angle in [0., f64::NAN, -5., 180., f64::INFINITY, 1e-200] {
            run(&x, &[angle], &w, None);
            run(&[angle, 8.], &[7.], &w, None);
        }
        for weight in [0., -1., f64::NAN, f64::INFINITY] {
            run(&x, &[7.], &[1., weight], None);
        }
        run(&x, &[7.], &[1.], None);
        run(&x, &[], &w, None);
        run(&x, &[7.], &w, Some(&[true]));
        run(&x, &[7.], &w, Some(&[true, true]));
        run(&[5., 5.], &[7.], &w, None);
        run(&x, &[7.], &[f64::MAX, f64::MIN_POSITIVE], None);
        assert!(
            diagnose(
                &x,
                &[7.],
                &w,
                None,
                FixedProfileGeometry {
                    lorentzian_fwhm_deg: 0.,
                    ..L
                }
            )
            .is_err()
        );
        let grid: Vec<_> = (1..=4_001).map(|i| f64::from(i) * 0.01).collect();
        assert!(run(&grid, &vec![7.; 2_000], &vec![1.; grid.len()], None).contains("Limit"));
    }

    #[test]
    fn no_representable_profile_mass_is_not_evidence_of_zero_stress() {
        let g = FixedProfileGeometry {
            gaussian_fwhm_deg: 0.1,
            lorentzian_fwhm_deg: 0.,
            ..L
        };
        let error = diagnose(&[5., 80.], &[5.], &[1., 1.], Some(&[false, true]), g).unwrap_err();
        assert!(error.to_string().contains("UNRESOLVED"));
        let out = diagnose(&[5., 80.], &[5.], &[1., 1.], None, g).unwrap();
        assert_eq!(out.train.maximum, 0.);
        assert_eq!(out.train.underflow_rows, [1]);
        let error = diagnose(&[5., 80.], &[5., 120.], &[1., 1.], None, g).unwrap_err();
        assert!(error.to_string().contains("center 1"));
    }
}
