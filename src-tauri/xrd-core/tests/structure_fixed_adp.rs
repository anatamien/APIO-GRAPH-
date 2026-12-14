use apio_xrd::structure_input::{ExplicitStructure, OccupantEdit, SiteEdit};

fn fixture(pos: &str) -> String {
    format!(
        "data_demo
_cell_length_a 5.5
_cell_length_b 5.5
_cell_length_c 8.7
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 120
loop_
_space_group_symop_operation_xyz
'x,y,z'
'-y,x-y,z'
'y-x,-x,z'
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
C1 C {pos}
loop_
_atom_site_aniso_label
_atom_site_aniso_U_11
_atom_site_aniso_U_22
_atom_site_aniso_U_33
_atom_site_aniso_U_12
_atom_site_aniso_U_13
_atom_site_aniso_U_23
C1 0.018 0.012 0.022 -0.004 0.002 0.003
"
    )
}

#[test]
fn opt_in_requires_real_tensor_and_strict_legacy_still_refuses() {
    let cif = fixture("0.133 0.271 0.333");
    assert!(
        ExplicitStructure::read(&cif)
            .unwrap_err()
            .to_string()
            .contains("ANISOTROPIC_UNSUPPORTED")
    );
    let s = ExplicitStructure::read_with_fixed_adp_v1(&cif).unwrap();
    assert_eq!(s.fixed_anisotropic_count(), 1);
    let s1 = s.source_sha256();
    let s2 = s.operation_sha256();
    let x = s
        .evaluate_candidate(s1, s2, &[], &[[2, -1, 3], [1, 3, -2]])
        .unwrap();
    assert!((x[0].intensity - 3.68534756158116).abs() < 2e-13);
    assert!((x[1].intensity - 1.8810913212852186).abs() < 2e-13);
    let edit = SiteEdit {
        site: 0,
        offsets: None,
        occupants: vec![OccupantEdit {
            index: 0,
            occupancy: None,
            b_iso_a2: Some(1.),
        }],
    };
    assert!(
        s.evaluate_candidate(s1, s2, &[edit], &[[2, -1, 3]])
            .unwrap_err()
            .to_string()
            .contains("ADP_FIXED")
    );
}

#[test]
fn rotated_tensor_on_special_axis_is_refused_before_any_fit() {
    let cif = fixture("0 0 0.333");
    assert!(
        ExplicitStructure::read_with_fixed_adp_v1(&cif)
            .unwrap_err()
            .to_string()
            .contains("ADP_STABILIZER")
    );
}
#[test]
fn dotted_cif_alias_cannot_silently_substitute_equivalent_b() {
    let source = fixture("0.133 0.271 0.333").replace("_atom_site_aniso_", "_atom_site_aniso.");
    assert!(
        ExplicitStructure::read(&source)
            .unwrap_err()
            .to_string()
            .contains("ANISOTROPIC_UNSUPPORTED")
    );
    let fixed = ExplicitStructure::read_with_fixed_adp_v1(&source).unwrap();
    assert_eq!(fixed.fixed_anisotropic_count(), 1);
}
