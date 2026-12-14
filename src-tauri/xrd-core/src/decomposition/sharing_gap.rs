//! Diagnostic of the final fixed-geometry sharing iterate, never a stop rule.
//! For the supplied f64 columns and areas interpreted as reals, let μ=C a,
//! z=max(target,0), m=w dx and F=Σ m (μ−z log μ), with 0 log 0 = 0.
//!
//! For r >= max(1, max_j Σ m C_j z/μ / Σ m C_j), the tangent at r μ
//! has slope u=1−z/(r μ) (use 1 when z=0). Cᵀ M u >= 0, including columns
//! with a_j=0. Thus the tangent's intercept is a global lower bound on
//! the nonnegative cone. Subtraction gives F(a)−inf F <= Σ m (μ−z+z log r).
//! This does not bound Rwp or errors in individual areas.
//!
//! Guard each side outwards for ordinary IEEE binary64, gradual underflow,
//! round-to-nearest and no reassociation. This concerns the discrete inputs,
//! not error in generating columns, subtracting background or measuring data.

const NUMERIC: &str = "insufficient numeric range";
const INPUT: &str = "invalid sharing inputs";

#[derive(Debug)]
struct Gap {
    upper: f64,
    per_target_mass: Option<f64>,
    ratio: f64,
}

pub(super) fn note(
    columns: &[Vec<f64>],
    areas: &[f64],
    target: &[f64],
    weights: &[f64],
    dx: &[f64],
) -> String {
    let details = match estimate(columns, areas, target, weights, dx) {
        Ok(gap) => {
            // One more upward step before shortest round-trip decimal rendering.
            let show = |v: f64| format!("{:e}", if v == 0. { 0. } else { v.next_up() });
            format!(
                "upper={}; upper_per_target_mass={}; ratio_ceiling={}",
                show(gap.upper),
                gap.per_target_mass.map_or_else(|| "undefined".into(), show),
                show(gap.ratio)
            )
        }
        Err(reason) => format!("unavailable: {reason}"),
    };
    format!(
        "Fixed sharing objective gap: {details}. Clipped target, weight times angular step; not a convergence test or a bound on Rwp or individual intensities."
    )
}

// All product arguments are nonnegative. Preserve structural zeros, but widen
// a positive product that rounded to zero rather than erasing its support.
fn mul_up(a: f64, b: f64) -> f64 {
    if a == 0. || b == 0. {
        0.
    } else {
        (a * b).next_up()
    }
}
fn mul_down(a: f64, b: f64) -> f64 {
    (a * b).next_down().max(0.)
}

// Compensate nonnegative sums by accumulating FastTwoSum's signed residual
// outwards. Only the small correction, not the running total, widens per add.
#[derive(Clone, Copy, Default)]
struct Sum<const UPPER: bool> {
    total: f64,
    correction: f64,
}
impl<const UPPER: bool> Sum<UPPER> {
    fn outward(t: f64) -> f64 {
        if UPPER { t.next_up() } else { t.next_down() }
    }

    fn add(&mut self, x: f64) {
        let s = self.total + x;
        let error = if self.total >= x {
            (self.total - s) + x
        } else {
            (x - s) + self.total
        };
        if error != 0. {
            self.correction = Self::outward(self.correction + error);
        }
        self.total = s;
    }

    fn value(self) -> Result<f64, &'static str> {
        let v = if self.correction == 0. {
            self.total
        } else {
            Self::outward(self.total + self.correction)
        };
        if self.total.is_finite() && v.is_finite() && v >= 0. {
            Ok(v)
        } else {
            Err(NUMERIC)
        }
    }
}

// r=2^k t, 1<=t<2. log(t)=2 atanh(y), y=(t−1)/(t+1) <= 1/3.
// Sum powers through y^31, bound the rest by 2 y^33 / (33 (1−y²)).
// Avoid relying on an implementation-specific rounding bound for libm log.
fn log_up(r: f64) -> f64 {
    if r == 1. {
        return 0.;
    }
    let exponent = r.to_bits() >> 52;
    let k = (exponent - 1023) as f64;
    let t = r / f64::from_bits(exponent << 52);
    let y = ((t - 1.) / (t + 1.).next_down()).next_up();
    let square = mul_up(y, y);
    let mut p = (1. / mul_down(33., (1. - square).next_down())).next_up();
    for j in (0..16).rev() {
        let term = (1. / f64::from(2 * j + 1)).next_up();
        p = (term + mul_up(square, p)).next_up();
    }
    (mul_up(k, std::f64::consts::LN_2.next_up()) + mul_up(2. * y, p)).next_up()
}

#[derive(Default, Clone, Copy)]
struct Model {
    lower: Sum<false>,
    upper: Sum<true>,
}

struct Row {
    i: usize,
    m_lo: f64,
    m_hi: f64,
    z_over_mu_hi: f64,
}

fn estimate(
    columns: &[Vec<f64>],
    areas: &[f64],
    target: &[f64],
    weights: &[f64],
    dx: &[f64],
) -> Result<Gap, &'static str> {
    let n = target.len();
    super::require_long_sharing_budget(n, columns.len()).map_err(|_| INPUT)?;
    if columns.len() != areas.len()
        || weights.len() != n
        || dx.len() != n
        || !target.iter().all(|v| v.is_finite())
        || !weights
            .iter()
            .chain(areas)
            .all(|&v| v.is_finite() && v >= 0.)
        || !dx.iter().all(|&v| v.is_finite() && v > 0.)
    {
        return Err(INPUT);
    }

    // The sweep's scratch buffer describes the *previous* iterate. Recompute
    // both sides of μ for the final areas without touching solver arithmetic.
    let mut model = vec![Model::default(); n];
    for (column, &a) in columns.iter().zip(areas) {
        if column.len() != n {
            return Err(INPUT);
        }
        for ((mu, &c), &w) in model.iter_mut().zip(column).zip(weights) {
            if !c.is_finite() || c < 0. {
                return Err(INPUT);
            }
            if w > 0. && a > 0. && c > 0. {
                mu.lower.add(mul_down(a, c));
                mu.upper.add(mul_up(a, c));
            }
        }
    }

    let mut rows = Vec::with_capacity(n);
    let mut fitted = Sum::<true>::default();
    let mut observed_hi = Sum::<true>::default();
    let mut observed_lo = Sum::<false>::default();
    for (i, mu) in model.iter().enumerate() {
        if weights[i] == 0. {
            continue;
        }
        let m_lo = mul_down(weights[i], dx[i]);
        let m_hi = mul_up(weights[i], dx[i]);
        if !m_lo.is_normal() || !m_hi.is_finite() {
            return Err(NUMERIC);
        }
        let z = target[i].max(0.);
        let mu_hi = mu.upper.value()?;
        let mu_lo = mu.lower.value()?;
        let z_over_mu_hi = if z == 0. {
            0.
        } else if mu_hi == 0. {
            return Err("included positive target outside final model support");
        } else if !mu_lo.is_normal() {
            return Err(NUMERIC);
        } else {
            (z / mu_lo).next_up()
        };
        if !z_over_mu_hi.is_finite() {
            return Err(NUMERIC);
        }
        fitted.add(mul_up(m_hi, mu_hi));
        observed_hi.add(mul_up(m_hi, z));
        observed_lo.add(mul_down(m_lo, z));
        rows.push(Row {
            i,
            m_lo,
            m_hi,
            z_over_mu_hi,
        });
    }
    if rows.is_empty() {
        return Err(INPUT);
    }

    let mut ratio = 1_f64;
    for column in columns {
        let mut numerator = Sum::<true>::default();
        let mut denominator = Sum::<false>::default();
        let mut supported = false;
        for row in &rows {
            let c = column[row.i];
            if c == 0. {
                continue;
            }
            supported = true;
            denominator.add(mul_down(row.m_lo, c));
            numerator.add(mul_up(mul_up(row.m_hi, c), row.z_over_mu_hi));
        }
        if supported {
            let d = denominator.value()?;
            if !d.is_normal() {
                return Err(NUMERIC);
            }
            ratio = ratio.max((numerator.value()? / d).next_up());
        }
    }
    if !ratio.next_up().is_finite() {
        return Err(NUMERIC);
    }

    let u = fitted.value()?;
    let z_lo = observed_lo.value()?;
    let z_hi = observed_hi.value()?;
    let upper = if z_hi == 0. {
        u
    } else {
        if !z_lo.is_normal() {
            return Err(NUMERIC);
        }
        ((u - z_lo).next_up() + mul_up(z_hi, log_up(ratio))).next_up()
    };
    let per_target_mass = (z_hi > 0.).then(|| (upper / z_lo).next_up());
    if upper < 0.
        || !upper.next_up().is_finite()
        || per_target_mass.is_some_and(|v| !v.next_up().is_finite())
    {
        return Err(NUMERIC);
    }
    Ok(Gap {
        upper,
        per_target_mass,
        ratio,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_optimum_including_masked_and_unsupported_zero_target_is_tight() {
        let c = vec![vec![1., 0., 0., 1.], vec![0., 2., 0., 0.], vec![0.; 4]];
        let out = estimate(
            &c,
            &[2., 3., 0.],
            &[2., 6., -4., 1e100],
            &[1., 3., 1., 0.],
            &[1.; 4],
        )
        .unwrap();
        assert!((0. ..=1e-12).contains(&out.upper));
        assert!((1. ..=1. + 1e-13).contains(&out.ratio));
        let no_signal = estimate(&[vec![1.]], &[2.], &[-1.], &[1.], &[3.]).unwrap();
        assert!(no_signal.upper >= 6. && no_signal.upper < 6. + 1e-12);
        assert!(no_signal.per_target_mass.is_none());
    }

    #[test]
    fn a_zero_area_column_can_violate_dual_feasibility() {
        // Candidate predicts [2,2], target [1,3]. The first column's mean ratio
        // is exactly one, but the currently inactive second column has r=1.5.
        let c = vec![vec![1., 1.], vec![0., 1.]];
        let out = estimate(&c, &[2., 0.], &[1., 3.], &[1.; 2], &[1.; 2]).unwrap();
        assert!(out.ratio >= 1.5 && out.ratio < 1.5 + 1e-13);
        assert!(out.upper >= 4. * 1.5_f64.ln() && out.upper < 4. * 1.5_f64.ln() + 1e-12);
    }

    #[test]
    fn near_coincident_profiles_hide_a_large_area_swap() {
        // scipy.special.voigt_profile: sigma=.07, HWHM=.015, 501 rows,
        // centers 25 and 25.00005. The planted objective minimum is known.
        let x: Vec<_> = (0..=500).map(|i| 24. + 0.004 * f64::from(i)).collect();
        let g = 0.07 * (8. * std::f64::consts::LN_2).sqrt();
        let c: Vec<Vec<_>> = [25., 25.00005]
            .iter()
            .map(|t| {
                x.iter()
                    .map(|v| crate::profile::voigt(v - t, g, 0.03).unwrap())
                    .collect()
            })
            .collect();
        let z: Vec<_> = c[0]
            .iter()
            .zip(&c[1])
            .map(|(a, b)| 20. * a + 80. * b)
            .collect();
        let w: Vec<_> = x
            .iter()
            .enumerate()
            .map(|(i, x)| if i < 51 { 0. } else { 1. + 0.2 * x.sin() })
            .collect();
        let dx = vec![0.004; x.len()];
        let shifted = estimate(&c, &[80., 20.], &z, &w, &dx).unwrap();
        // Independent objective gap 5.89654854e-6; dual value is only an upper bound.
        assert!(shifted.upper >= 5.89654854e-6);
        assert!(
            (shifted.upper - 1.5721083871956195e-5).abs() < 1e-10,
            "{shifted:?}"
        );
        let optimum = estimate(&c, &[20., 80.], &z, &w, &dx).unwrap();
        assert!(optimum.upper >= 0. && optimum.upper < 1e-10);
    }

    #[test]
    fn irregular_grid_clipping_masks_and_weight_units_match_an_independent_boundary_solve() {
        let columns = [
            vec![1., 0.2, 2., 0., 0.3, 1.2],
            vec![0.4, 1., 0.3, 0.6, 0.7, 0.9],
        ];
        let z = [7., 3., 5., 8., -3., 1e80];
        let dx = [0.1, 0.15, 0.25, 0.45, 0.6, 0.35];
        for factor in [1., 1e-200, 1e200] {
            let w = [0.5, 2., 0.25, 4., 1., 0.].map(|v| v * factor);
            let out = estimate(&columns, &[1., 2.], &z, &w, &dx).unwrap();
            // Independent SciPy L-BFGS-B: optimum [0,15.9625/1.83875];
            // objective difference 10.73525935505. Negative residual contributes
            // model mass, excluded high target does not enter the calculation.
            assert!(out.upper / factor >= 10.73525935505);
            assert!(
                (out.upper / factor - 11.037901296835898).abs() < 1e-11,
                "{out:?}"
            );
            assert!((out.per_target_mass.unwrap() - 0.6914895095903459).abs() < 1e-12);
            let optimum = estimate(&columns, &[0., 15.9625 / 1.83875], &z, &w, &dx).unwrap();
            assert!(optimum.upper / factor < 1e-11);
        }
    }

    #[test]
    fn unsupported_signal_and_numeric_risks_never_get_a_gap() {
        let c = [vec![1., 0.]];
        let z = [1., 5.];
        let ones = [1., 1.];
        assert!(
            estimate(&c, &[1.], &z, &ones, &ones)
                .unwrap_err()
                .contains("positive")
        );
        assert!(estimate(&c, &[1.], &z, &[1., 0.], &ones).is_ok());
        assert!(estimate(&c, &[0.], &z, &[1., 0.], &ones).is_err());
        assert!(estimate(&c, &[1.], &z, &[0.; 2], &ones).is_err());
        assert!(estimate(&c, &[], &z, &ones, &ones).is_err());
        assert!(estimate(&[vec![1.]], &[1.], &z, &ones, &ones).is_err());
        for v in [-1., f64::NAN, f64::INFINITY] {
            assert!(estimate(&[vec![v]], &[1.], &[1.], &[1.], &[1.]).is_err());
            assert!(estimate(&[vec![1.]], &[v], &[1.], &[1.], &[1.]).is_err());
            assert!(estimate(&[vec![1.]], &[1.], &[1.], &[v], &[1.]).is_err());
            assert!(estimate(&[vec![1.]], &[1.], &[1.], &[1.], &[v]).is_err());
        }
        assert!(estimate(&[vec![1.]], &[1.], &[1.], &[1.], &[0.]).is_err());
        assert!(estimate(&[vec![1.]], &[1.], &[f64::NAN], &[1.], &[1.]).is_err());
        assert!(estimate(&[vec![1.]], &[1.], &[1.], &[1e-270], &[1e-200]).is_err());
        assert!(estimate(&[vec![1e300]], &[1e300], &[1.], &[1.], &[1.]).is_err());
        assert!(estimate(&[vec![1e-300]], &[1e-300], &[1.], &[1.], &[1.]).is_err());
    }

    #[test]
    fn log_enclosure_is_tight_near_one_and_across_binary_exponents() {
        assert_eq!(log_up(1.), 0.);
        for r in [
            1_f64.next_up(),
            1.0625,
            2_f64.next_down(),
            2.,
            3.99,
            4.,
            1e16,
            1e300,
        ] {
            let top = log_up(r);
            assert!(top >= r.ln() && top <= r.ln() * (1. + 3e-14), "{r}: {top}");
        }
    }
}
