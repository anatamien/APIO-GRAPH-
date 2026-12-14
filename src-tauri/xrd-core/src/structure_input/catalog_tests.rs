use super::*;

fn structure(cell: [f64; 6]) -> ExplicitStructure {
    let [a, b, c, alpha, beta, gamma] = cell;
    ExplicitStructure::read(&format!(
        "data_demo
_cell_length_a {a}
_cell_length_b {b}
_cell_length_c {c}
_cell_angle_alpha {alpha}
_cell_angle_beta {beta}
_cell_angle_gamma {gamma}
loop_
_space_group_symop_operation_xyz
'x,y,z'
'x+1/2,y+1/2,z+1/2'
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
C1 C 0.123 0.234 0.31
"
    ))
    .unwrap()
}

fn run(
    s: &ExplicitStructure,
    lo: f64,
    hi: f64,
    wavelength: f64,
) -> anyhow::Result<ReflectionCatalog> {
    s.reflection_catalog_v1(s.source_sha256(), s.operation_sha256(), lo, hi, wavelength)
}

#[test]
fn cubic_keeps_each_signed_center_even_if_extinct() {
    let s = structure([5., 5., 5., 90., 90., 90.]);
    let c = run(&s, 2., 19., 1.54).unwrap();
    let indices: Vec<_> = c.reflections.iter().map(|r| r.hkl).collect();
    assert_eq!(
        indices,
        vec![
            [-1, 0, 0],
            [0, -1, 0],
            [0, 0, -1],
            [0, 0, 1],
            [0, 1, 0],
            [1, 0, 0]
        ]
    );
    for r in c.reflections {
        assert!((r.q2 - 0.04).abs() < 1e-14);
        assert!((r.two_theta_deg - (1.54_f64 / 10.).asin().to_degrees() * 2.).abs() < 1e-12);
    }
}

#[test]
fn exact_edge_and_its_roundoff_neighborhood_fail_closed() {
    let s = structure([5., 5., 5., 90., 90., 90.]);
    let edge = (1.54_f64 / 10.).asin().to_degrees() * 2.;
    for (lo, hi) in [(0., edge), (0., edge + 1e-10), (edge - 1e-10, 25.)] {
        assert!(
            run(&s, lo, hi, 1.54)
                .unwrap_err()
                .to_string()
                .contains("AMBIGUOUS_EDGE")
        );
    }
    assert!(run(&s, 0., edge + 1e-4, 1.54).is_ok());
    assert!(
        run(&s, 0., edge - 1e-4, 1.54)
            .unwrap()
            .reflections
            .is_empty()
    );
}

#[test]
fn search_limits_and_stale_selection_refuse_whole_catalog() {
    let s = structure([5., 5., 5., 90., 90., 90.]);
    assert!(
        s.reflection_catalog_v1("not-source", s.operation_sha256(), 2., 19., 1.54)
            .unwrap_err()
            .to_string()
            .contains("STALE")
    );
    assert!(run(&s, 0., 19., 0.).is_err());
    assert!(run(&s, 0., 180., 1.54).is_err());
    assert!(run(&s, 19., 19., 1.54).is_err());
    assert!(run(&s, 0., 20., 0.01).is_err());
    for (a, code) in [
        (200., "INDEX_LIMIT"),
        (110., "BOX_LIMIT"),
        (32., "COUNT_LIMIT"),
    ] {
        let large = structure([a, a, a, 90., 90., 90.]);
        assert!(
            run(&large, 0., 80., 1.54)
                .unwrap_err()
                .to_string()
                .contains(code),
            "{a}"
        );
    }
}

#[test]
fn digest_pins_exact_support_even_when_indices_are_unchanged() {
    let s = structure([5., 5., 5., 90., 90., 90.]);
    let a = run(&s, 0., 19., 1.54).unwrap();
    let b = run(&s, 0., f64::from_bits(19_f64.to_bits() + 1), 1.54).unwrap();
    assert_eq!(a.reflections, b.reflections);
    assert_ne!(a.sha256, b.sha256);
    assert_eq!(a.sha256, run(&s, 0., 19., 1.54).unwrap().sha256);
}

#[test]
fn triclinic_signed_pattern_matches_independent_gemmi_oracle() {
    // Gemmi 0.7.5 UnitCell.calculate_d on a separate exhaustive [-5,5]^3 grid.
    let s = structure([7., 8., 9., 62., 77., 43.]);
    let c = run(&s, 21., 26., 1.54).unwrap();
    let expected = [
        ([-1, -2, -2], 24.820176264),
        ([-1, -2, -1], 22.870610149),
        ([-1, -1, -2], 22.276811241),
        ([-1, 0, -1], 23.998115353),
        ([0, -1, -2], 21.715082315),
        ([0, -1, 1], 25.685229834),
        ([0, 0, -2], 22.799560646),
        ([0, 0, 2], 22.799560646),
        ([0, 1, -1], 25.685229834),
        ([0, 1, 2], 21.715082315),
        ([1, 0, 1], 23.998115353),
        ([1, 1, 2], 22.276811241),
        ([1, 2, 1], 22.870610149),
        ([1, 2, 2], 24.820176264),
    ];
    assert_eq!(c.reflections.len(), expected.len());
    for (r, (hkl, two_theta)) in c.reflections.iter().zip(expected) {
        assert_eq!(r.hkl, hkl);
        assert!((r.two_theta_deg - two_theta).abs() < 5.1e-10);
    }
}
