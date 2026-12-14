use apio_xrd::structure_input::{
    CoordinateFitStatus, ExplicitStructure, FixedProfileGeometry, FixedProfileRequest,
    OccupantEdit, SignedReflection, SiteEdit, StructuralFitRequest, StructuralParameter,
};

fn structure() -> ExplicitStructure {
    ExplicitStructure::read(
        "data_demo
_cell_length_a 7.6
_cell_length_b 6.8
_cell_length_c 8.2
_cell_angle_alpha 90
_cell_angle_beta 93
_cell_angle_gamma 90
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_occupancy
_atom_site_B_iso_or_equiv
C1 C 0.125 0.245 0.315 0.55 0.8
O1 O 0.125 0.245 0.315 0.45 0.5
Si1 Si 0.4 0.521 0.667 1 0.9
loop_
_space_group_symop_operation_xyz
'x,y,z'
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
            vec![[0, 0, 2]]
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
                [5, 1, 2],
                [4, 2, 0],
                [4, 4, 0],
                [2, 4, 5],
                [3, 3, 4],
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
        let sig = vec![0.4; x.len()];
        let held: Vec<_> = x
            .iter()
            .map(|&x| (25.1..=28.6).contains(&x) || (44.9..=48.2).contains(&x))
            .collect();
        let edits = [
            SiteEdit {
                site: 0,
                offsets: None,
                occupants: vec![
                    OccupantEdit {
                        index: 0,
                        occupancy: Some(0.47),
                        b_iso_a2: None,
                    },
                    OccupantEdit {
                        index: 1,
                        occupancy: Some(0.53),
                        b_iso_a2: None,
                    },
                ],
            },
            SiteEdit {
                site: 1,
                offsets: None,
                occupants: vec![OccupantEdit {
                    index: 0,
                    occupancy: None,
                    b_iso_a2: Some(1.63),
                }],
            },
        ];
        let f = s
            .evaluate_profile(FixedProfileRequest {
                source_sha256: s.source_sha256(),
                operation_sha256: s.operation_sha256(),
                edits: &edits,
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
                2.4 * f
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
    fn req<'a>(&'a self, parameters: &'a [StructuralParameter]) -> StructuralFitRequest<'a> {
        StructuralFitRequest {
            profile: FixedProfileRequest {
                source_sha256: self.s.source_sha256(),
                operation_sha256: self.s.operation_sha256(),
                edits: &[],
                two_theta_deg: &self.x,
                geometry: GEOMETRY,
                signed_reflections: &self.reflections,
            },
            intensity: &self.observed,
            fixed_background: &self.bg,
            sigma: &self.sig,
            held_out: &self.held,
            parameters,
        }
    }
}
const TRANSFER: StructuralParameter = StructuralParameter::OccupancyContrast {
    site: 0,
    from: 0,
    to: 1,
    lower: -0.1,
    upper: 0.2,
};
const THERMAL: StructuralParameter = StructuralParameter::IsotropicDisplacement {
    site: 1,
    occupant: 0,
    lower: -0.4,
    upper: 1.5,
};

#[test]
fn broad_reflections_separate_a_site_contrast_and_individual_b() {
    let v = Fixture::new(false);
    let params = [TRANSFER, THERMAL];
    let r = v.s.fit_structure_v1(v.req(&params)).unwrap();
    assert_eq!(r.status, CoordinateFitStatus::SupportedLocal, "{r:?}");
    assert_eq!(r.projected_rank, 2);
    let p = r.offsets.unwrap();
    assert!(
        (p[0] - 0.08).abs() < 2e-3 && (p[1] - 0.73).abs() < 2e-2,
        "{p:?}"
    );
    assert_eq!(v.s.structure().sites[0].occupants[0].occupancy, 0.55);
    assert_eq!(v.s.structure().sites[0].occupants[1].occupancy, 0.45);
    assert_eq!(v.s.structure().sites[1].occupants[0].b_iso, 0.9);
}

#[test]
fn one_reflection_family_cannot_separate_contrast_b_and_free_scale() {
    let v = Fixture::new(true);
    let r = v.s.fit_structure_v1(v.req(&[TRANSFER, THERMAL])).unwrap();
    assert_eq!(r.status, CoordinateFitStatus::NotSeparated, "{r:?}");
    assert_eq!(r.projected_rank, 0);
    assert!(r.offsets.is_none());
    assert!(r.train_chi2 < 1e-14);
}

#[test]
fn invalid_transfer_and_unphysical_thermal_bounds_are_rejected_before_solving() {
    let v = Fixture::new(false);
    let bad = [
        StructuralParameter::OccupancyContrast {
            site: 0,
            from: 0,
            to: 0,
            lower: -0.1,
            upper: 0.2,
        },
        StructuralParameter::OccupancyContrast {
            site: 0,
            from: 0,
            to: 1,
            lower: -0.1,
            upper: 0.56,
        },
        StructuralParameter::OccupancyContrast {
            site: 1,
            from: 0,
            to: 1,
            lower: -0.1,
            upper: 0.2,
        },
        StructuralParameter::IsotropicDisplacement {
            site: 1,
            occupant: 0,
            lower: -1.,
            upper: 1.5,
        },
    ];
    for p in bad {
        assert!(v.s.fit_structure_v1(v.req(&[p])).is_err(), "{p:?}");
    }
    assert!(v.s.fit_structure_v1(v.req(&[TRANSFER, TRANSFER])).is_err());
    assert!(v.s.fit_structure_v1(v.req(&[THERMAL, THERMAL])).is_err());
}
