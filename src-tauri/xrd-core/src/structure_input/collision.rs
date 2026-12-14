//! Conservative candidate guard, not a bond or chemical plausibility test.
use super::MAX_EXPANDED_ATOMS;
use crate::crystal::Cell;
use anyhow::{Context, Result, ensure};
use nalgebra::Vector3;

const LIMIT_A: f64 = 0.5;
const MAX_CHECKS: u64 = 10_000_000;
const CELL_ERROR: &str = "XRD_STRUCTURE_COLLISION_CELL";

/// One canonical fractional coordinate per *active orbit center*, not one
/// per occupant. Distinct entries at exactly the same point are collisions.
pub(super) fn reject_collisions(cell: Cell, positions: &[[f64; 3]]) -> Result<()> {
    ensure!(
        (1..=MAX_EXPANDED_ATOMS).contains(&positions.len()),
        "XRD_STRUCTURE_COLLISION_LIMIT: {} centers",
        positions.len()
    );
    for (i, p) in positions.iter().enumerate() {
        ensure!(
            p.iter().all(|v| (0.0..1.0).contains(v)),
            "XRD_STRUCTURE_COLLISION_POSITION: center {i}"
        );
    }
    ensure!(
        [cell.a, cell.b, cell.c]
            .iter()
            .all(|&x| x.is_finite() && x > 0.)
            && [cell.alpha, cell.beta, cell.gamma]
                .iter()
                .all(|&x| x > 0. && x < 180.),
        CELL_ERROR
    );
    let g = cell.direct_metric();
    ensure!(g.iter().all(|x| x.is_finite()), CELL_ERROR);
    let inv = g.cholesky().context(CELL_ERROR)?.inverse();
    let condition = g.norm() * inv.norm();
    ensure!(condition.is_finite() && condition <= 1e6, CELL_ERROR);

    // In the G inner product, Cauchy-Schwarz gives
    // |v_i| = |<G^-1 e_i,v>| <= sqrt((G^-1)_ii) ||v||_G.
    // For v = delta + n this bounds every possible integer shift n,
    // including non-neighbor images in an oblique cell. Pad outwards for
    // inverse-metric and fractional subtraction error before rounding.
    let radius = [0, 1, 2].map(|i| {
        LIMIT_A * inv[(i, i)].sqrt() * (1. + 128. * f64::EPSILON * condition) + 32. * f64::EPSILON
    });
    ensure!(
        radius.iter().all(|&r| r <= 64.),
        "XRD_STRUCTURE_COLLISION_LIMIT: image radius {radius:?}"
    );
    // n differs from round(-delta) by at most floor(radius + 1/2).
    // Both factors below are bounded (4096 centers, at most 129^3 images).
    let span = radius.map(|r| (r + 0.5).floor() as i32);
    let images = span.iter().map(|&m| (2 * m + 1) as u64).product::<u64>();
    let count = positions.len() as u64;
    let pairs = 1 + count * (count - 1) / 2;
    ensure!(
        pairs * images <= MAX_CHECKS,
        "XRD_STRUCTURE_COLLISION_LIMIT: {pairs} pairs x {images} images (max {MAX_CHECKS})"
    );

    let check_pair = |i: usize, j: usize| -> Result<()> {
        let a = positions[i];
        let b = positions[j];
        let mut center = [0; 3];
        for axis in 0..3 {
            let delta = b[axis] - a[axis];
            let nearest = (-delta).round();
            if (delta + nearest).abs() > radius[axis] {
                return Ok(());
            }
            center[axis] = nearest as i32;
        }
        let shifts = |k: usize| center[k] - span[k]..=center[k] + span[k];
        for h in shifts(0) {
            for k in shifts(1) {
                for l in shifts(2) {
                    let n = [h, k, l];
                    if i == j && n == [0; 3] {
                        continue;
                    }
                    // Subtract from the cell face first for close wrapped pairs.
                    let v = Vector3::from([0, 1, 2].map(|d| match n[d] {
                        1 => b[d] + (1. - a[d]),
                        -1 => (b[d] - 1.) - a[d],
                        shift => b[d] - a[d] + f64::from(shift),
                    }));
                    let d2 = v.dot(&(g * v));
                    // Bound cancellation in the metric product by the square
                    // of the sum of absolute Cartesian edge contributions.
                    let scale = cell.a * v[0].abs() + cell.b * v[1].abs() + cell.c * v[2].abs();
                    let gap = d2 - LIMIT_A.powi(2);
                    let tol = 128. * f64::EPSILON * (scale * scale + LIMIT_A.powi(2));
                    // Allow equality within roundoff; refuse ambiguous skew
                    // cancellations rather than widening the band past 1e-12 Å².
                    ensure!(
                        d2.is_finite() && tol.is_finite() && (tol <= 1e-12 || gap.abs() > tol),
                        "XRD_STRUCTURE_COLLISION_NUMERIC: centers {i} and {j}, image {n:?}"
                    );
                    ensure!(
                        gap >= -tol,
                        "XRD_STRUCTURE_COLLISION: centers {i} and {j} (0-based), image {n:?}, distance {} Å < {LIMIT_A} Å",
                        d2.sqrt()
                    );
                }
            }
        }
        Ok(())
    };
    // Self-image displacements are identical at every center.
    check_pair(0, 0)?;
    for j in 1..positions.len() {
        for i in 0..j {
            check_pair(i, j)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUBIC: Cell = Cell {
        a: 5.,
        b: 5.,
        c: 5.,
        alpha: 90.,
        beta: 90.,
        gamma: 90.,
    };
    const O: [f64; 3] = [0.; 3];

    fn refusal(cell: Cell, p: &[[f64; 3]], code: &str) -> String {
        let message = reject_collisions(cell, p).unwrap_err().to_string();
        assert!(message.starts_with(code), "{message}");
        message
    }

    #[test]
    fn exact_and_wrapped_coincidences_reject_distinct_centers_not_mixed_occupants() {
        // A mixed site already contributes a single coordinate to this API.
        reject_collisions(CUBIC, &[O]).unwrap();
        let err = refusal(CUBIC, &[O, [0.5; 3], O], "XRD_STRUCTURE_COLLISION:");
        assert!(err.contains("centers 0 and 2"), "{err}");
        refusal(CUBIC, &[[0.99; 3], [0.01; 3]], "XRD_STRUCTURE_COLLISION:");
        refusal(
            CUBIC,
            &[O, [0.09999999, 0., 0.]],
            "XRD_STRUCTURE_COLLISION:",
        );
        reject_collisions(CUBIC, &[O, [0.1, 0., 0.], [0.9, 0., 0.]]).unwrap();
    }

    // Cartesian basis a=(2,0,0), b=(8,t,0), c=(1/4,1/4,3).
    fn skew(t: f64) -> Cell {
        let b = (64. + t * t).sqrt();
        let c = 9.125_f64.sqrt();
        Cell {
            a: 2.,
            b,
            c,
            alpha: ((2. + 0.25 * t) / (b * c)).acos().to_degrees(),
            beta: (0.25 / c).acos().to_degrees(),
            gamma: (8. / b).acos().to_degrees(),
        }
    }

    #[test]
    fn skew_cell_requires_images_beyond_a_neighbor_cube() {
        // delta + (-2,0,0) maps to (-.1875,.3725,.15) Å, norm .4431845.
        // No translation in {-1,0,1}³ brings these sites within .5 Å.
        let cell = skew(0.8);
        let b = [0.1, 0.45, 0.05];
        refusal(cell, &[O, b], "XRD_STRUCTURE_COLLISION:");
        refusal(cell, &[b, O], "XRD_STRUCTURE_COLLISION:");
        reject_collisions(cell, &[O, [0.1, 0.45, 0.2]]).unwrap();
    }

    #[test]
    fn a_single_center_can_collide_with_its_own_nontrivial_image() {
        // b - 4a is shorter than any listed edge.
        let err = refusal(skew(0.4), &[O], "XRD_STRUCTURE_COLLISION:");
        assert!(err.contains("centers 0 and 0"), "{err}");
        refusal(skew(0.5), &[O], "XRD_STRUCTURE_COLLISION_NUMERIC");
        reject_collisions(skew(0.8), &[O]).unwrap();
    }

    #[test]
    fn independent_cartesian_enumeration_checks_skew_pairs() {
        // For each component in (-1,1), |z|<.5 implies |nz|<=1, then
        // |y|<.5 implies |ny|<=1, then |x|<.5 implies |nx|<=5.
        let cell = skew(0.8);
        let a = [0.61, 0.38, 0.72];
        let mut collisions = 0;
        for i in 0..96 {
            let b = [
                (13 * i % 97) as f64 / 97.,
                (41 * i % 97) as f64 / 97.,
                (7 * i % 97) as f64 / 97.,
            ];
            let mut min2 = f64::INFINITY;
            for k in -1..=1 {
                for j in -1..=1 {
                    for h in -5..=5 {
                        let u = b[0] - a[0] + f64::from(h);
                        let v = b[1] - a[1] + f64::from(j);
                        let w = b[2] - a[2] + f64::from(k);
                        let x = 2. * u + 8. * v + 0.25 * w;
                        let y = 0.8 * v + 0.25 * w;
                        min2 = min2.min(x * x + y * y + 9. * w * w);
                    }
                }
            }
            assert!((min2 - 0.25).abs() > 1e-8);
            if min2 < 0.25 {
                refusal(cell, &[a, b], "XRD_STRUCTURE_COLLISION:");
                collisions += 1;
            } else {
                reject_collisions(cell, &[a, b]).unwrap();
            }
        }
        assert_eq!(collisions, 12);
    }

    #[test]
    fn invalid_inputs_and_worst_case_work_are_refused_before_pair_search() {
        for p in [[-0.1, 0., 0.], [0., 1., 0.], [0., 0., f64::NAN]] {
            refusal(CUBIC, &[O, p], "XRD_STRUCTURE_COLLISION_POSITION");
        }
        for cell in [
            Cell {
                gamma: 270.,
                ..CUBIC
            },
            Cell { a: -1., ..CUBIC },
            Cell {
                b: f64::INFINITY,
                ..CUBIC
            },
            Cell {
                alpha: 10.,
                beta: 10.,
                gamma: 150.,
                ..CUBIC
            },
            Cell {
                gamma: 1e-6,
                ..CUBIC
            },
        ] {
            refusal(cell, &[O], "XRD_STRUCTURE_COLLISION_CELL");
        }
        refusal(
            CUBIC,
            &vec![O; MAX_EXPANDED_ATOMS + 1],
            "XRD_STRUCTURE_COLLISION_LIMIT",
        );
        refusal(
            skew(0.8),
            &vec![O; MAX_EXPANDED_ATOMS],
            "XRD_STRUCTURE_COLLISION_LIMIT",
        );
    }
}
