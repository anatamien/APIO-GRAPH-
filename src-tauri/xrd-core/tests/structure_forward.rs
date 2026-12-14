use apio_xrd::structure_input::{
    ExplicitStructure, FixedProfileGeometry, FixedProfileRequest, SignedReflection,
};

fn source() -> ExplicitStructure {
    ExplicitStructure::read(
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
C1 0 0 0
loop_
_space_group_symop_operation_xyz
'x,y,z'
",
    )
    .unwrap()
}
const GEOMETRY: FixedProfileGeometry = FixedProfileGeometry {
    wavelength_a: 1.540593,
    gaussian_fwhm_deg: 0.1,
    lorentzian_fwhm_deg: 0.,
};

#[test]
fn candidate_factors_form_a_profile_without_implicit_friedel_multiplicity() {
    let source = source();
    let t = (GEOMETRY.wavelength_a / 16.).asin().to_degrees() * 2.;
    let x = [t - 0.05, t, t + 0.05];
    let one = SignedReflection {
        hkl: [1, 0, 0],
        lorentz_polarization: 2.,
    };
    let other = SignedReflection {
        hkl: [-1, 0, 0],
        ..one
    };
    let run = |signed_reflections: &[SignedReflection]| {
        source.evaluate_profile(FixedProfileRequest {
            source_sha256: source.source_sha256(),
            operation_sha256: source.operation_sha256(),
            edits: &[],
            two_theta_deg: &x,
            geometry: GEOMETRY,
            signed_reflections,
        })
    };
    let single = run(&[one]).unwrap();
    let double = run(&[one, other]).unwrap();
    // Independently computed neutral-carbon factor at 1/(4 d²) = 1/256.
    let f0 = 5.617129220639585_f64;
    let sigma = 0.1 / (8. * std::f64::consts::LN_2).sqrt();
    let p0 = 2. * f0 * f0 / ((2. * std::f64::consts::PI).sqrt() * sigma);
    assert!((single[1] - p0).abs() < 5e-10);
    for i in [0, 2] {
        assert!((single[i] - p0 / 2.).abs() < 5e-10);
    }
    for i in 0..3 {
        assert!((double[i] - single[i] * 2.).abs() < 5e-10);
    }
    assert!(run(&[one, one]).is_err());
    assert!(
        run(&[SignedReflection {
            lorentz_polarization: f64::NAN,
            ..one
        }])
        .is_err()
    );
}
