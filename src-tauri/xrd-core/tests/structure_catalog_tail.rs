//! Fixed Lorentzian omitted reflection reference from direct analytic sums.
use apio_xrd::structure_input::{
    CatalogTailRequest, CenterSupport, ExplicitStructure, FixedProfileGeometry, SignedReflection,
    SiteEdit,
};

const CIF: &str = r#"data_tail
_cell_length_a 5
_cell_length_b 6
_cell_length_c 7
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
loop_
_space_group_symop_operation_xyz
'x,y,z'
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
C1 C 0 0 0
"#;

fn inspect(
    reference_bounds: [f64; 2],
    defect: Option<&str>,
) -> anyhow::Result<apio_xrd::structure_input::CatalogTailAudit> {
    let source = ExplicitStructure::read(CIF)?;
    let source_sha256 = source.source_sha256();
    let operation_sha256 = source.operation_sha256();
    let lower = source.reflection_catalog_v1(source_sha256, operation_sha256, 17., 21., 1.54)?;
    let upper = source.reflection_catalog_v1(
        source_sha256,
        operation_sha256,
        reference_bounds[0],
        reference_bounds[1],
        1.54,
    )?;
    let mut corrections = upper
        .reflections
        .iter()
        .map(|r| SignedReflection {
            hkl: r.hkl,
            lorentz_polarization: 1.,
        })
        .collect::<Vec<_>>();
    if defect == Some("missing") {
        corrections.pop();
    } else if defect == Some("unchanged-invalid-lp") {
        // [1,0,0] is part of the narrow set, not just the added shell.
        corrections
            .iter_mut()
            .find(|r| r.hkl == [1, 0, 0])
            .unwrap()
            .lorentz_polarization = f64::NAN;
    }
    let bad = [SiteEdit {
        site: 9,
        offsets: None,
        occupants: vec![],
    }];
    source.audit_catalog_tail_v1(CatalogTailRequest {
        source_sha256,
        operation_sha256,
        edits: if defect == Some("edit") { &bad } else { &[] },
        geometry: FixedProfileGeometry {
            wavelength_a: 1.54,
            gaussian_fwhm_deg: 0.,
            lorentzian_fwhm_deg: 0.35,
        },
        analysis: CenterSupport {
            min_deg: 17.,
            max_deg: 21.,
            sha256: &lower.sha256,
        },
        reference: CenterSupport {
            min_deg: reference_bounds[0],
            max_deg: reference_bounds[1],
            sha256: if defect == Some("stale") {
                &lower.sha256
            } else {
                &upper.sha256
            },
        },
        reference_reflections: &corrections,
        two_theta_deg: &[17.4, 18., 19.5, 20.8],
        sigma: &[1., 2., 3., if defect == Some("sigma") { 0. } else { 4. }],
        held_out: &[false, true, true, false],
        fixed_scale: if defect == Some("underflow") {
            f64::from_bits(1)
        } else {
            2.
        },
    })
}

#[test]
fn compares_added_lorentzian_tails_at_a_shared_candidate_and_scale() -> anyhow::Result<()> {
    let out = inspect([14., 22.], None)?;
    assert_eq!(out.added_signed_centers, 6);
    // Reference: +/- (0,1,0) and all four +/- (1,0,1); point
    // contributions 2*sum(IT92_C(q2)^2*.175/(pi*((x-2theta)^2+.175^2)))/sigma.
    assert!((out.all.rms_sigma - 1.4723581286331806).abs() < 1e-10);
    assert!((out.train.rms_sigma - 1.9681413817377944).abs() < 1e-10);
    assert!((out.held_out.rms_sigma - 0.6797767423173939).abs() < 1e-10);
    assert_eq!(out.all.max_point_index, Some(3));
    assert_eq!(out.held_out.max_point_index, Some(2));
    Ok(())
}

#[test]
fn empty_added_shell_is_exact_zero_not_physically_certified() -> anyhow::Result<()> {
    let out = inspect([16.95, 21.1], None)?;
    assert_eq!(out.added_signed_centers, 0);
    assert_eq!(out.all.rms_sigma, 0.);
    assert_eq!(out.all.max_sigma, 0.);
    assert_eq!(out.all.max_point_index, None);
    Ok(())
}

#[test]
fn cannot_compute_with_unbound_catalog_correction_or_sigma() {
    for (bounds, defect, expected) in [
        ([14., 22.], Some("stale"), "XRD_STRUCTURE_TAIL_STALE"),
        (
            [14., 22.],
            Some("missing"),
            "XRD_STRUCTURE_TAIL_REFLECTIONS",
        ),
        (
            [14., 22.],
            Some("unchanged-invalid-lp"),
            "XRD_STRUCTURE_TAIL_REFLECTIONS",
        ),
        ([14., 22.], Some("sigma"), "XRD_STRUCTURE_TAIL_GRID"),
        ([17.2, 22.], None, "XRD_STRUCTURE_TAIL_SUPPORT"),
    ] {
        let got = inspect(bounds, defect).unwrap_err().to_string();
        assert!(got.contains(expected), "{got}");
    }
}

#[test]
fn empty_added_shell_does_not_bypass_candidate_validation() {
    let got = inspect([16.95, 21.1], Some("edit"))
        .unwrap_err()
        .to_string();
    assert!(got.contains("XRD_STRUCTURE_SITE_INDEX"), "{got}");
}

#[test]
fn underflow_does_not_report_spurious_zero_for_added_centers() {
    let got = inspect([14., 22.], Some("underflow"))
        .unwrap_err()
        .to_string();
    assert!(got.contains("XRD_STRUCTURE_TAIL_NUMERIC"), "{got}");
}
