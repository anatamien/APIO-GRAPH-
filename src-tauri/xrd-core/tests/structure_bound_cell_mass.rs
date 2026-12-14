//! Unit-cell mass follows the exact expanded structure used by the profile.
use apio_xrd::{
    phase_fraction::{StructuralMixture, fit_synthetic_structural_mixture_v1},
    structure_input::{
        BoundStructuralPhase, ExplicitStructure, FixedProfileGeometry, FixedProfileRequest,
        OccupantEdit, SignedReflection, SiteEdit,
    },
};

fn cif(a: f64, gamma: f64, rows: &str) -> ExplicitStructure {
    ExplicitStructure::read(&format!("data_mass\n_cell_length_a {a}\n_cell_length_b 6\n_cell_length_c 7\n_cell_angle_alpha 90\n_cell_angle_beta 90\n_cell_angle_gamma {gamma}\nloop_\n_space_group_symop_operation_xyz\n'x,y,z'\n'-x,-y,-z'\nloop_\n_atom_site_label\n_atom_site_type_symbol\n_atom_site_fract_x\n_atom_site_fract_y\n_atom_site_fract_z\n_atom_site_occupancy\n{rows}\n")).unwrap()
}

fn request<'a>(
    s: &'a ExplicitStructure,
    x: &'a [f64],
    edits: &'a [SiteEdit],
) -> FixedProfileRequest<'a> {
    const SIGNED: &[SignedReflection] = &[
        SignedReflection {
            hkl: [-1, 0, 0],
            lorentz_polarization: 1.,
        },
        SignedReflection {
            hkl: [1, 0, 0],
            lorentz_polarization: 1.,
        },
    ];
    FixedProfileRequest {
        source_sha256: s.source_sha256(),
        operation_sha256: s.operation_sha256(),
        signed_reflections: SIGNED,
        two_theta_deg: x,
        edits,
        geometry: FixedProfileGeometry {
            wavelength_a: 1.54,
            gaussian_fwhm_deg: 0.27,
            lorentzian_fwhm_deg: 0.,
        },
    }
}

#[test]
fn mass_uses_changed_mixed_occupants_once_per_expanded_position() -> anyhow::Result<()> {
    let source = cif(
        5.,
        60.,
        "C1 C 0 0 0 1\nNi1 Ni .125 .25 .33 .6\nO1 O .125 .25 .33 .25",
    );
    let x = [16., 19., 21., 22.];
    let base = source.evaluate_bound_phase_v1(request(&source, &x, &[]))?;
    assert!((base.cell_mass_u() - (12.0107 + 2. * (0.6 * 58.6934 + 0.25 * 15.9994))).abs() < 1e-12);
    assert!((base.cell_volume_a3() - 105. * 3_f64.sqrt()).abs() < 1e-12);
    let at = source
        .structure()
        .sites
        .iter()
        .position(|s| s.occupants.len() == 2)
        .unwrap();
    let ni = source.structure().sites[at]
        .occupants
        .iter()
        .position(|o| o.element.symbol() == "Ni")
        .unwrap();
    let edits = [SiteEdit {
        site: at,
        offsets: None,
        occupants: vec![OccupantEdit {
            index: ni,
            occupancy: Some(0.5),
            b_iso_a2: None,
        }],
    }];
    let changed = source.evaluate_bound_phase_v1(request(&source, &x, &edits))?;
    assert!(
        (changed.cell_mass_u() - (12.0107 + 2. * (0.5 * 58.6934 + 0.25 * 15.9994))).abs() < 1e-12
    );
    assert_eq!(base.cell_volume_a3(), changed.cell_volume_a3());
    assert_eq!(
        changed.values(),
        source.evaluate_profile(request(&source, &x, &edits))?
    );
    assert_ne!(base.values(), changed.values());
    assert_eq!(source.source_sha256(), changed.source_sha256());
    Ok(())
}

#[test]
fn isotope_mass_is_never_silently_substituted_and_stale_identity_is_rejected() -> anyhow::Result<()>
{
    let source = cif(5., 90., "D1 D 0 0 0 1");
    assert!(
        source
            .evaluate_profile(request(&source, &[17., 18.], &[]))
            .is_ok()
    );
    let err = source
        .evaluate_bound_phase_v1(request(&source, &[17., 18.], &[]))
        .unwrap_err();
    assert!(
        err.to_string().contains("XRD_STRUCTURE_PHASE_MASS_ELEMENT"),
        "{err}"
    );
    let other = cif(5., 90., "O1 O 0 0 0 1");
    let mut stale = request(&other, &[17., 18.], &[]);
    stale.source_sha256 = source.source_sha256();
    assert!(
        other
            .evaluate_bound_phase_v1(stale)
            .unwrap_err()
            .to_string()
            .contains("XRD_STRUCTURE_STALE")
    );
    Ok(())
}

#[test]
fn bound_mass_adapter_is_raw_only_and_refuses_same_length_wrong_grid_or_geometry()
-> anyhow::Result<()> {
    let c = cif(5., 90., "C1 C 0 0 0 1");
    let o = cif(7., 90., "O1 O 0 0 0 1");
    let x = [11., 12., 12.6, 12.7, 13., 16., 17.7, 17.8, 18., 20.];
    let p = c.evaluate_bound_phase_v1(request(&c, &x, &[]))?;
    let q = o.evaluate_bound_phase_v1(request(&o, &x, &[]))?;
    let bg = [11.; 10];
    let y: Vec<_> = p
        .values()
        .iter()
        .zip(q.values())
        .map(|(&a, &b)| 11. + a * 30. / (12.0107 * 210.) + b * 70. / (15.9994 * 294.))
        .collect();
    let solve = |a: &BoundStructuralPhase, b: &BoundStructuralPhase, d: &[f64]| {
        fit_synthetic_structural_mixture_v1(StructuralMixture {
            phases: &[a, b],
            two_theta_deg: d,
            intensity: &y,
            fixed_background: &bg,
            sigma: &[1.; 10],
            held_out: &[
                false, false, false, true, false, false, true, false, false, false,
            ],
        })
    };
    let r = solve(&p, &q, &x)?;
    assert!((r.relative_weight_pct[0] - 30.).abs() < 1e-8);
    assert!((r.relative_weight_pct[1] - 70.).abs() < 1e-8);
    let mut x_mismatch = x;
    x_mismatch[4] = x_mismatch[4].next_up();
    assert!(
        solve(&p, &q, &x_mismatch)
            .unwrap_err()
            .to_string()
            .contains("XRD_QPA_PHASE_GRID")
    );
    let mut g = request(&o, &x, &[]);
    g.geometry.gaussian_fwhm_deg = g.geometry.gaussian_fwhm_deg.next_up();
    let bad = o.evaluate_bound_phase_v1(g)?;
    assert!(
        solve(&p, &bad, &x)
            .unwrap_err()
            .to_string()
            .contains("XRD_QPA_PHASE_GEOMETRY")
    );
    Ok(())
}

#[test]
fn raw_structural_fraction_is_invariant_to_a_doubled_cell_with_the_same_scattering()
-> anyhow::Result<()> {
    let c = cif(5., 90., "C1 C 0 0 0 1");
    let doubled = cif(10., 90., "C1 C 0 0 0 1\nC2 C .5 0 0 1");
    let o = cif(7., 90., "O1 O 0 0 0 1");
    let x = [11., 12., 12.6, 12.7, 13., 16., 17.7, 17.8, 18., 20.];
    let p = c.evaluate_bound_phase_v1(request(&c, &x, &[]))?;
    let q = o.evaluate_bound_phase_v1(request(&o, &x, &[]))?;
    let harmonics = [-2, 2].map(|h| SignedReflection {
        hkl: [h, 0, 0],
        lorentz_polarization: 1.,
    });
    let mut doubled_request = request(&doubled, &x, &[]);
    doubled_request.signed_reflections = &harmonics;
    let supercell = doubled.evaluate_bound_phase_v1(doubled_request)?;
    assert!((supercell.cell_mass_u() / p.cell_mass_u() - 2.).abs() < 1e-12);
    assert!((supercell.cell_volume_a3() / p.cell_volume_a3() - 2.).abs() < 1e-12);
    for (&a, &b) in p.values().iter().zip(supercell.values()) {
        assert!((b - 4. * a).abs() < 4e-11);
    }
    let bg = [11.; 10];
    let y: Vec<_> = p
        .values()
        .iter()
        .zip(q.values())
        .map(|(&a, &b)| 11. + a * 30. / (12.0107 * 210.) + b * 70. / (15.9994 * 294.))
        .collect();
    let solve = |a: &BoundStructuralPhase| {
        fit_synthetic_structural_mixture_v1(StructuralMixture {
            phases: &[a, &q],
            two_theta_deg: &x,
            intensity: &y,
            fixed_background: &bg,
            sigma: &[1.; 10],
            held_out: &[
                false, false, false, true, false, false, true, false, false, false,
            ],
        })
    };
    let r = solve(&p)?;
    let expanded = solve(&supercell)?;
    assert!((r.phase_scales[0] / expanded.phase_scales[0] - 4.).abs() < 1e-10);
    for (a, b) in r
        .relative_weight_pct
        .iter()
        .zip(expanded.relative_weight_pct)
    {
        assert!((a - b).abs() < 1e-9);
    }
    Ok(())
}
