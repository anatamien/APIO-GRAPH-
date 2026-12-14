use super::{
    adp::*,
    factors::{ExpandedAtom, evaluate, evaluate_with_adp},
};
use crate::crystal::Cell;

fn hex() -> Cell {
    Cell::from_values([5.5, 5.5, 8.7, 90., 90., 120.])
}

#[test]
fn cif_tensor_matches_independent_hexagonal_cartesian_oracle_and_needs_rotation() {
    // Independent 70-digit mpmath Cartesian ±120° rotation from review.
    let cell = hex();
    let raw = [0.018, 0.012, 0.022, -0.004, 0.002, 0.003];
    let u = from_cif_u(cell, raw).unwrap();
    let rotations = [
        [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
        [[0, -1, 0], [1, -1, 0], [0, 0, 1]],
        [[-1, 1, 0], [-1, 0, 0], [0, 0, 1]],
    ];
    let xyz = [
        [0.133, 0.271, 0.333],
        [0.729, 0.862, 0.333],
        [0.138, 0.867, 0.333],
    ];
    let atoms: Vec<_> = xyz
        .into_iter()
        .map(|point| ExpandedAtom {
            element: "C",
            fractional: point,
            occupancy: 1.,
            b_iso_a2: 0.,
        })
        .collect();
    let tensors: Vec<_> = rotations.map(|rot| Some(rotate(u, rot).unwrap())).into();
    let f = evaluate_with_adp(cell, &atoms, &[[2, -1, 3], [1, 3, -2]], Some(&tensors)).unwrap();
    for (a, (re, im, intensity)) in f.iter().zip([
        (
            -1.9028595299817543,
            -0.2539156764336877,
            3.685_347_561_581_16,
        ),
        (0.18043930239236408, 1.3596076564352584, 1.8810913212852186),
    ]) {
        assert!(
            (a.real - re).abs() < 2e-13 && (a.imag - im).abs() < 2e-13,
            "{a:?}"
        );
        assert!((a.intensity - intensity).abs() < 2e-13, "{a:?}");
    }
}

#[test]
fn proper_cartesian_isotropic_tensor_matches_scalar_in_nonorthogonal_cell() {
    let c = hex();
    let u = 0.012;
    let a = ExpandedAtom {
        element: "C",
        fractional: [0.13, 0.28, 0.37],
        occupancy: 1.,
        b_iso_a2: u * 8. * std::f64::consts::PI.powi(2),
    };
    let indices = &[[1, -2, 3], [-1, 3, 7], [2, 1, -1]];
    let scalar = evaluate(c, &[a], indices).unwrap();
    let tensor = from_cif_u(c, [u, u, u, u / 2., 0., 0.]).unwrap();
    assert!(coincident(
        tensor,
        rotate(tensor, [[0, -1, 0], [1, -1, 0], [0, 0, 1]]).unwrap()
    ));
    let other = evaluate_with_adp(c, &[a], indices, Some(&[Some(tensor)])).unwrap();
    for (x, y) in scalar.iter().zip(other) {
        assert!((x.intensity - y.intensity).abs() < 1e-12);
    }
}

#[test]
fn nonphysical_and_stabilizer_inconsistent_tensors_do_not_pass() {
    let c = hex();
    for raw in [
        [0., 0., 0., 0., 0., 0.],
        [1., 1., 1., 2., 0., 0.],
        [f64::NAN, 1., 1., 0., 0., 0.],
    ] {
        assert!(from_cif_u(c, raw).is_err());
    }
    let raw = [0.018, 0.012, 0.022, -0.004, 0.002, 0.003];
    let u = from_cif_u(c, raw).unwrap();
    assert!(!coincident(
        u,
        rotate(u, [[0, -1, 0], [1, -1, 0], [0, 0, 1]]).unwrap()
    ));
    assert!(coincident(
        u,
        rotate(u, [[-1, 0, 0], [0, -1, 0], [0, 0, -1]]).unwrap()
    ));
}
