use apio_xrd::structure_input::ExplicitStructure;

fn model(point: [f64; 3], operations: &str) -> ExplicitStructure {
    let [x, y, z] = point;
    ExplicitStructure::read(&format!(
        "data_demo
_cell_length_a 8
_cell_length_b 8
_cell_length_c 8
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
loop_
_atom_site_label
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
C1 {x} {y} {z}
loop_
_space_group_symop_operation_xyz
{operations}
"
    ))
    .unwrap()
}

#[test]
fn inversion_origin_is_fixed_but_general_site_is_not() {
    let inversion = "'x,y,z'\n'-x,-y,-z'";
    let m = model([0., 0., 0.], inversion);
    let s = m.site_motion(0).unwrap();
    assert!(s.basis().is_empty());
    assert_eq!(s.position_at(&[]).unwrap(), [0., 0., 0.]);
    let m = model([0.21, 0.3, 0.31], inversion);
    let s = m.site_motion(0).unwrap();
    assert_eq!(s.basis().len(), 3);
    assert_eq!(s.stabilizer_count(), 1);
    assert!(
        s.position_at(&[-0.21, -0.30, -0.31])
            .unwrap_err()
            .to_string()
            .contains("XRD_STRUCTURE_SITE_SYMMETRY_CHANGED")
    );
}

#[test]
fn mixed_fractional_axes_are_linked_by_mirror_and_threefold() {
    let mirror = model([0.2, 0.2, 0.33], "'x,y,z'\n'y,x,z'");
    let s = mirror.site_motion(0).unwrap();
    assert_eq!(s.basis(), &[[1., 1., 0.], [0., 0., 1.]]);
    assert_eq!(s.position_at(&[0.05, 0.17]).unwrap(), [0.25, 0.25, 0.5]);
    let trigonal = model([0.2, 0.2, 0.2], "'z,x,y'\n'x,y,z'\n'y,z,x'");
    let s = trigonal.site_motion(0).unwrap();
    assert_eq!(s.basis(), &[[1., 1., 1.]]);
    assert_eq!(s.stabilizer_count(), 3);
    assert!(s.position_at(&[0., 0.]).is_err());
    assert!(s.position_at(&[f64::NAN]).is_err());
    assert!(s.position_at(&[2.]).is_err());
    assert!(trigonal.site_motion(1).is_err());
}

#[test]
fn checks_for_a_change_in_site_symmetry_even_when_stabilizer_is_initially_identity() {
    let mirror = model([0.2, 0.3, 0.33], "'x,y,z'\n'y,x,z'");
    let s = mirror.site_motion(0).unwrap();
    assert_eq!(s.basis().len(), 3);
    assert!(s.position_at(&[0.1, 0., 0.]).is_err());
    assert!(s.position_at(&[0.1 + 3e-8, 0., 0.]).is_err());
    assert!(s.position_at(&[0.01, 0., 0.]).is_ok());
}
