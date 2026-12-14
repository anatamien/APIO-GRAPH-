use apio_xrd::structure_input::{ExplicitStructure, OccupantEdit, SiteEdit};

fn fixture(a: f64, rows: &str, ops: &str) -> ExplicitStructure {
    ExplicitStructure::read(&format!(
        "data_demo
_cell_length_a {a}
_cell_length_b {a}
_cell_length_c {a}
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_occupancy
_atom_site_B_iso_or_equiv
{rows}
loop_
_space_group_symop_operation_xyz
{ops}
"
    ))
    .unwrap()
}

const H: [i32; 3] = [1, 0, 0];
fn mirror() -> ExplicitStructure {
    fixture(
        8.,
        "C1 C 0.125 0.125 0.2 1 0",
        "'x,y,z'\n'y,x,z'\n'x,y,-z'\n'y,x,-z'",
    )
}

#[test]
fn allowed_site_motion_reexpands_the_orbit_and_recomputes_factors() {
    let source = mirror();
    let before = source
        .evaluate_candidate(source.source_sha256(), source.operation_sha256(), &[], &[H])
        .unwrap();
    let edit = SiteEdit {
        site: 0,
        offsets: Some(vec![0.125, 0.]),
        occupants: vec![OccupantEdit {
            index: 0,
            occupancy: Some(0.75),
            b_iso_a2: Some(1.25),
        }],
    };
    let hkls = [H, [-1, 0, 0], H];
    let actual = source
        .evaluate_candidate(
            source.source_sha256(),
            source.operation_sha256(),
            &[edit],
            &hkls,
        )
        .unwrap();
    assert_eq!(actual.iter().map(|f| f.hkl).collect::<Vec<_>>(), hkls);
    assert_eq!(actual[0], actual[2]);
    assert!((actual[0].q2 - 1. / 64.).abs() < 1e-14);
    assert_eq!(actual[0].real, 0.);
    // The z mirror gives two atoms of the same phase at h=100, F=2*0.75*f_C*exp(-1.25/256)*i.
    assert!((actual[0].imag - 8.384653026617342).abs() < 2e-12);
    assert!((actual[0].intensity - 70.30240637676335).abs() < 2e-11);
    assert_eq!(actual[0].imag, -actual[1].imag);
    assert!(before[0].real > 7.);
    assert_eq!(source.structure().sites[0].position, [0.125, 0.125, 0.2]);
    assert_eq!(source.structure().sites[0].occupants[0].occupancy, 1.);
    assert_eq!(
        before,
        source
            .evaluate_candidate(source.source_sha256(), source.operation_sha256(), &[], &[H])
            .unwrap()
    );
}

#[test]
fn no_profile_cutoff_removes_the_weak_allowed_reflection() {
    let source = fixture(5., "C1 C 0 0 0 1 0\nC2 C 0.5 0.5 0.5 1 0", "'x,y,z'");
    let before = source
        .evaluate_candidate(source.source_sha256(), source.operation_sha256(), &[], &[H])
        .unwrap();
    assert_eq!(before[0].intensity, 0.);
    let edit = SiteEdit {
        site: 1,
        offsets: None,
        occupants: vec![OccupantEdit {
            index: 0,
            occupancy: Some(0.999),
            b_iso_a2: None,
        }],
    };
    let out = source
        .evaluate_candidate(
            source.source_sha256(),
            source.operation_sha256(),
            &[edit],
            &[H],
        )
        .unwrap();
    assert!((out[0].intensity - 2.608802957834168e-5).abs() < 1e-16);
}

#[test]
fn fails_changed_snapshot_bad_coordinates_and_repeated_edits() {
    let s = mirror();
    let src = s.source_sha256();
    let ops = s.operation_sha256();
    let edit = SiteEdit {
        site: 0,
        offsets: Some(vec![0.125, -0.2]),
        occupants: vec![],
    };
    for (a, b, edits, code) in [
        ("other", ops, vec![], "XRD_STRUCTURE_STALE"),
        (src, "other", vec![], "XRD_STRUCTURE_STALE"),
        (src, ops, vec![edit], "XRD_STRUCTURE_SITE_SYMMETRY_CHANGED"),
        (
            src,
            ops,
            vec![
                SiteEdit {
                    site: 0,
                    offsets: None,
                    occupants: vec![]
                };
                2
            ],
            "XRD_STRUCTURE_DUPLICATE_SITE",
        ),
        (
            src,
            ops,
            vec![SiteEdit {
                site: 5,
                offsets: None,
                occupants: vec![],
            }],
            "XRD_STRUCTURE_SITE_INDEX",
        ),
    ] {
        assert!(
            s.evaluate_candidate(a, b, &edits, &[H])
                .unwrap_err()
                .to_string()
                .contains(code),
            "expected {code}"
        );
    }
}

#[test]
fn mixed_site_retains_species_but_refuses_overfill_or_negative_displacement() {
    let s = fixture(5., "C1 C 0 0 0 0.4 0\nO1 O 0 0 0 0.6 0", "'x,y,z'");
    assert_eq!(s.structure().sites.len(), 1);
    let at = |occ, b| SiteEdit {
        site: 0,
        offsets: None,
        occupants: vec![OccupantEdit {
            index: 0,
            occupancy: occ,
            b_iso_a2: b,
        }],
    };
    for (edit, code) in [
        (at(Some(0.6), None), "XRD_STRUCTURE_OCCUPANCY"),
        (at(None, Some(-0.1)), "XRD_STRUCTURE_DISPLACEMENT"),
    ] {
        assert!(
            s.evaluate_candidate(s.source_sha256(), s.operation_sha256(), &[edit], &[H])
                .unwrap_err()
                .to_string()
                .contains(code)
        );
    }
    assert!(
        s.evaluate_candidate(
            s.source_sha256(),
            s.operation_sha256(),
            &[at(Some(0.3), Some(0.4))],
            &[H]
        )
        .is_ok()
    );
}

#[test]
fn rejects_new_periodic_collision_between_distinct_site_centers() {
    let source = fixture(
        8.,
        "C1 C 0.02 0.2 0.3 1 0\nO1 O 0.70 0.2 0.3 1 0",
        "'x,y,z'",
    );
    let edit = SiteEdit {
        site: 1,
        offsets: Some(vec![0.28, 0., 0.]),
        occupants: vec![],
    };
    let bad = source.evaluate_candidate(
        source.source_sha256(),
        source.operation_sha256(),
        &[edit],
        &[H],
    );
    assert!(
        bad.unwrap_err()
            .to_string()
            .contains("XRD_STRUCTURE_COLLISION")
    );
    let good = SiteEdit {
        site: 1,
        offsets: Some(vec![0.2, 0., 0.]),
        occupants: vec![],
    };
    assert!(
        source
            .evaluate_candidate(
                source.source_sha256(),
                source.operation_sha256(),
                &[good],
                &[H]
            )
            .is_ok()
    );
}
