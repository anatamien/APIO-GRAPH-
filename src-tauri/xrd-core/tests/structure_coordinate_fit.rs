use apio_xrd::structure_input::{
    CoordinateFitRequest, CoordinateFitStatus, CoordinateParameter, ExplicitStructure,
    FixedProfileGeometry, FixedProfileRequest, SignedReflection, SiteEdit,
};

fn structure() -> ExplicitStructure {
    ExplicitStructure::read(
        "data_demo
_cell_length_a 6.9
_cell_length_b 6.9
_cell_length_c 8.2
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
C1 C 0.32 0.32 0.14 1 0.3
O1 O 0.182 0.182 0.37 0.83 1.1
loop_
_space_group_symop_operation_xyz
'x,y,z'
'y,x,z'
",
    )
    .unwrap()
}
const GEOMETRY: FixedProfileGeometry = FixedProfileGeometry {
    wavelength_a: 1.540593,
    gaussian_fwhm_deg: 0.31,
    lorentzian_fwhm_deg: 0.06,
};

struct Fixture {
    s: ExplicitStructure,
    reflections: Vec<SignedReflection>,
    x: Vec<f64>,
    bg: Vec<f64>,
    sig: Vec<f64>,
    held: Vec<bool>,
    observed: Vec<f64>,
}
impl Fixture {
    fn new(restricted: bool) -> Self {
        let s = structure();
        let indices = if restricted {
            vec![[0, 0, 2], [0, 0, 3], [0, 0, 4], [0, 0, 5]]
        } else {
            vec![
                [1, 0, 2],
                [2, 1, -1],
                [2, 2, 2],
                [3, 0, 1],
                [1, 1, 1],
                [3, 1, 4],
                [0, 2, 1],
                [1, 1, 5],
                [0, 0, 2],
            ]
        };
        let reflections: Vec<_> = indices
            .iter()
            .copied()
            .chain(indices.iter().map(|h| h.map(|n| -n)))
            .map(|hkl| SignedReflection {
                hkl,
                lorentz_polarization: 1.,
            })
            .collect();
        let x: Vec<_> = (0..901).map(|i| 14. + 0.08 * f64::from(i)).collect();
        let bg: Vec<_> = x.iter().map(|t| 55. + 0.2 * t).collect();
        let sig = vec![2.; x.len()];
        let held: Vec<_> = x
            .iter()
            .map(|&x| (25.1..=28.6).contains(&x) || (44.9..=48.2).contains(&x))
            .collect();
        let edit = [SiteEdit {
            site: 1,
            offsets: Some(vec![0.034, if restricted { 0. } else { -0.014 }]),
            occupants: vec![],
        }];
        let f = s
            .evaluate_profile(FixedProfileRequest {
                source_sha256: s.source_sha256(),
                operation_sha256: s.operation_sha256(),
                edits: &edit,
                two_theta_deg: &x,
                geometry: GEOMETRY,
                signed_reflections: &reflections,
            })
            .unwrap();
        let observed = f
            .iter()
            .zip(&bg)
            .enumerate()
            .map(|(i, (&f, &b))| {
                1.42 * f
                    + b
                    + if restricted {
                        0.
                    } else {
                        0.12 * (i as f64 * 1.618).sin()
                    }
            })
            .collect();
        Self {
            s,
            reflections,
            x,
            bg,
            sig,
            held,
            observed,
        }
    }
    fn req<'a>(
        &'a self,
        observed: &'a [f64],
        parameters: &'a [CoordinateParameter],
    ) -> CoordinateFitRequest<'a> {
        CoordinateFitRequest {
            profile: FixedProfileRequest {
                source_sha256: self.s.source_sha256(),
                operation_sha256: self.s.operation_sha256(),
                edits: &[],
                two_theta_deg: &self.x,
                geometry: GEOMETRY,
                signed_reflections: &self.reflections,
            },
            intensity: observed,
            fixed_background: &self.bg,
            sigma: &self.sig,
            held_out: &self.held,
            parameters,
        }
    }
}
const X: CoordinateParameter = CoordinateParameter {
    site: 1,
    direction: 0,
    lower: -0.01,
    upper: 0.065,
};
const Z: CoordinateParameter = CoordinateParameter {
    site: 1,
    direction: 1,
    lower: -0.04,
    upper: 0.02,
};

#[test]
fn two_independent_coordinate_directions_recover_and_holdout_never_changes_fit() {
    let v = Fixture::new(false);
    let params = [X, Z];
    let r = v.s.fit_coordinates_v1(v.req(&v.observed, &params)).unwrap();
    assert_eq!(r.status, CoordinateFitStatus::SupportedLocal, "{r:?}");
    assert_eq!(r.projected_rank, 2);
    let p = r.offsets.clone().unwrap();
    assert!(
        (p[0] - 0.034).abs() < 2e-4 && (p[1] + 0.014).abs() < 2e-4,
        "{r:?}"
    );
    let altered: Vec<_> = v
        .observed
        .iter()
        .zip(&v.held)
        .map(|(y, h)| if *h { *y + 1e4 } else { *y })
        .collect();
    let r2 = v.s.fit_coordinates_v1(v.req(&altered, &params)).unwrap();
    assert_eq!(r2.offsets, Some(p));
    assert_eq!(r2.scale, r.scale);
    assert_eq!(r2.train_chi2, r.train_chi2);
    assert!(r2.holdout_chi2 > r.holdout_chi2 + 1e6);
}

#[test]
fn a_nearly_perfect_pattern_without_coordinate_information_is_not_an_estimate() {
    let v = Fixture::new(true);
    let r = v.s.fit_coordinates_v1(v.req(&v.observed, &[X])).unwrap();
    assert_eq!(r.status, CoordinateFitStatus::NotSeparated);
    assert_eq!(r.offsets, None);
    assert_eq!(r.projected_rank, 0);
    assert!(r.train_chi2 < 1e-14);
}

#[test]
fn rejects_duplicate_directions_bad_uncertainty_and_unbracketed_holdout() {
    let mut v = Fixture::new(false);
    assert!(v.s.fit_coordinates_v1(v.req(&v.observed, &[X, X])).is_err());
    v.sig[50] = 0.;
    assert!(v.s.fit_coordinates_v1(v.req(&v.observed, &[X])).is_err());
    v.sig[50] = 2.;
    v.held[0] = true;
    assert!(v.s.fit_coordinates_v1(v.req(&v.observed, &[X])).is_err());
}

#[test]
fn well_defined_shape_does_not_make_an_out_of_range_coordinate_an_estimate() {
    let v = Fixture::new(false);
    let params = [CoordinateParameter { upper: 0.022, ..X }, Z];
    let r = v.s.fit_coordinates_v1(v.req(&v.observed, &params)).unwrap();
    assert_eq!(r.status, CoordinateFitStatus::ActiveBound, "{r:?}");
    assert!(r.offsets.is_none());
}

#[test]
fn a_mathematically_independent_but_tiny_signal_does_not_pass() {
    let mut v = Fixture::new(false);
    v.sig.iter_mut().for_each(|s| *s *= 1_000_000.);
    let r = v.s.fit_coordinates_v1(v.req(&v.observed, &[X, Z])).unwrap();
    assert_eq!(r.status, CoordinateFitStatus::NotSeparated, "{r:?}");
    assert!(r.offsets.is_none());
}

#[test]
fn two_nearly_equal_symmetry_unrelated_profile_minima_are_not_one_answer() {
    let s = ExplicitStructure::read(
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
O1 0.5 0.3 0.3
loop_
_space_group_symop_operation_xyz
'x,y,z'
",
    )
    .unwrap();
    let x: Vec<_> = (0..901).map(|i| 7. + 0.08 * f64::from(i)).collect();
    let reflections: Vec<_> = [-6, -5, -4, -3, -2, -1, 1, 2, 3, 4, 5, 6]
        .iter()
        .map(|&h| SignedReflection {
            hkl: [h, 0, 0],
            lorentz_polarization: 1.,
        })
        .collect();
    let p = |coord: Option<f64>| -> Vec<f64> {
        let edits = coord.map_or_else(Vec::new, |v| {
            vec![SiteEdit {
                site: 1,
                offsets: Some(vec![v, 0., 0.]),
                occupants: vec![],
            }]
        });
        s.evaluate_profile(FixedProfileRequest {
            source_sha256: s.source_sha256(),
            operation_sha256: s.operation_sha256(),
            edits: &edits,
            two_theta_deg: &x,
            geometry: GEOMETRY,
            signed_reflections: &reflections,
        })
        .unwrap()
    };
    let observed: Vec<_> = p(Some(0.06))
        .iter()
        .enumerate()
        .map(|(i, f)| 40. + f * 1.1 + (0.13 * i as f64).sin() * 0.1)
        .collect();
    let reflected = p(Some(-0.06));
    assert!(
        p(Some(0.06))
            .iter()
            .zip(reflected)
            .all(|(a, b)| (a - b).abs() < 2e-10)
    );
    let bg = vec![40.; x.len()];
    let sig = vec![2.; x.len()];
    let held = x
        .iter()
        .map(|&v| (34.2..=36.4).contains(&v))
        .collect::<Vec<_>>();
    let params = [CoordinateParameter {
        site: 1,
        direction: 0,
        lower: -0.1,
        upper: 0.1,
    }];
    let r = s
        .fit_coordinates_v1(CoordinateFitRequest {
            profile: FixedProfileRequest {
                source_sha256: s.source_sha256(),
                operation_sha256: s.operation_sha256(),
                edits: &[],
                two_theta_deg: &x,
                geometry: GEOMETRY,
                signed_reflections: &reflections,
            },
            intensity: &observed,
            fixed_background: &bg,
            sigma: &sig,
            held_out: &held,
            parameters: &params,
        })
        .unwrap();
    assert_eq!(r.status, CoordinateFitStatus::AlternativeMinima, "{r:?}");
    assert!(r.offsets.is_none());
}
