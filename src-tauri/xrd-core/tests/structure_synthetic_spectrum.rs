//! Finite synthetic line spectra, independent SciPy and analytic controls.
use apio_xrd::structure_input::{
    ExplicitStructure, FixedProfileGeometry, FixedProfileRequest, SignedReflection,
    SyntheticSpectrumLine, SyntheticSpectrumRequest,
};
const CIF: &str = r#"data_cubic
_cell_length_a 1
_cell_length_b 1
_cell_length_c 1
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

fn test_request<'a>(
    s: &'a ExplicitStructure,
    x: &'a [f64],
    lines: &'a [SyntheticSpectrumLine<'a>],
    bounds: [f64; 2],
) -> SyntheticSpectrumRequest<'a> {
    SyntheticSpectrumRequest {
        source_sha256: s.source_sha256(),
        operation_sha256: s.operation_sha256(),
        edits: &[],
        two_theta_deg: x,
        center_bounds_deg: bounds,
        gaussian_fwhm_deg: 0.27,
        lorentzian_fwhm_deg: 0.07,
        lines,
    }
}
fn digest(s: &ExplicitStructure, bounds: [f64; 2], a: f64) -> String {
    s.reflection_catalog_v1(
        s.source_sha256(),
        s.operation_sha256(),
        bounds[0],
        bounds[1],
        a,
    )
    .unwrap()
    .sha256
}
#[test]
fn two_resolved_lines_use_native_centers_and_their_own_lp_areas() -> anyhow::Result<()> {
    let s = ExplicitStructure::read(CIF)?;
    let b = [54., 75.];
    let x = [55., 59.9, 60., 61., 64., 66.734, 70.];
    let a = digest(&s, b, 1.);
    let c = digest(&s, b, 1.1);
    let lines = [
        SyntheticSpectrumLine {
            wavelength_a: 1.,
            relative_weight: 1.,
            catalog_sha256: &a,
        },
        SyntheticSpectrumLine {
            wavelength_a: 1.1,
            relative_weight: 3.,
            catalog_sha256: &c,
        },
    ];
    let p = s.evaluate_synthetic_spectrum_v1(test_request(&s, &x, &lines, b))?;
    assert_eq!(p.signed_center_counts(), &[6, 6]);
    assert_eq!(p.normalized_weights(), &[0.25, 0.75]);
    let oracle = [
        0.01572023892685206,
        50.75594920814158,
        68.21264717011367,
        0.30524677713254705,
        0.10484162340373157,
        162.15901919743837,
        0.06408096128916065,
    ];
    for (&u, v) in p.values().iter().zip(oracle) {
        assert!((u - v).abs() < 2e-10, "{u} vs {v}");
    }
    let mut x2 = x;
    x2[1] = x[1].next_up();
    assert_ne!(
        p.request_sha256(),
        s.evaluate_synthetic_spectrum_v1(test_request(&s, &x2, &lines, b))?
            .request_sha256()
    );
    Ok(())
}

#[test]
fn empty_line_in_finite_support_does_not_transfer_its_weight_to_other_lines() -> anyhow::Result<()>
{
    let s = ExplicitStructure::read(CIF)?;
    let b = [54., 63.];
    let x = [55., 59.9, 60., 61.];
    let a = digest(&s, b, 1.);
    let c = digest(&s, b, 1.1);
    let lines = [
        SyntheticSpectrumLine {
            wavelength_a: 1.,
            relative_weight: 1.,
            catalog_sha256: &a,
        },
        SyntheticSpectrumLine {
            wavelength_a: 1.1,
            relative_weight: 3.,
            catalog_sha256: &c,
        },
    ];
    let p = s.evaluate_synthetic_spectrum_v1(test_request(&s, &x, &lines, b))?;
    assert_eq!(p.signed_center_counts(), &[6, 0]);
    assert_eq!(p.normalized_weights(), &[0.25, 0.75]);
    let lp = 10. / 3_f64.sqrt();
    let reflections = [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ]
    .map(|hkl| SignedReflection {
        hkl,
        lorentz_polarization: lp,
    });
    let reference = s.evaluate_profile(FixedProfileRequest {
        source_sha256: s.source_sha256(),
        operation_sha256: s.operation_sha256(),
        edits: &[],
        two_theta_deg: &x,
        geometry: FixedProfileGeometry {
            wavelength_a: 1.,
            gaussian_fwhm_deg: 0.27,
            lorentzian_fwhm_deg: 0.07,
        },
        signed_reflections: &reflections,
    })?;
    for (u, v) in p.values().iter().zip(reference) {
        assert!((u - 0.25 * v).abs() < 2e-10);
    }
    Ok(())
}

#[test]
fn refuses_missing_or_stale_lines_and_weights_that_disappear() -> anyhow::Result<()> {
    let s = ExplicitStructure::read(CIF)?;
    let b = [54., 75.];
    let x = [55., 59.9, 60., 70.];
    let a = digest(&s, b, 1.);
    let c = digest(&s, b, 1.1);
    let l1 = SyntheticSpectrumLine {
        wavelength_a: 1.,
        relative_weight: 1.,
        catalog_sha256: &a,
    };
    let l2 = SyntheticSpectrumLine {
        wavelength_a: 1.1,
        relative_weight: 3.,
        catalog_sha256: &c,
    };
    for (ls, code) in [
        ([l1, l1], "XRD_STRUCTURE_SPECTRUM_LINE"),
        (
            [
                l1,
                SyntheticSpectrumLine {
                    catalog_sha256: &a,
                    ..l2
                },
            ],
            "XRD_STRUCTURE_SPECTRUM_STALE",
        ),
        (
            [
                l1,
                SyntheticSpectrumLine {
                    relative_weight: 0.,
                    ..l2
                },
            ],
            "XRD_STRUCTURE_SPECTRUM_LINE",
        ),
        (
            [
                SyntheticSpectrumLine {
                    relative_weight: f64::MIN_POSITIVE,
                    ..l1
                },
                SyntheticSpectrumLine {
                    relative_weight: f64::MAX,
                    ..l2
                },
            ],
            "XRD_STRUCTURE_SPECTRUM_WEIGHT",
        ),
    ] {
        let e = s
            .evaluate_synthetic_spectrum_v1(test_request(&s, &x, &ls, b))
            .unwrap_err();
        assert!(e.to_string().contains(code), "{e}");
    }
    let empty = s
        .evaluate_synthetic_spectrum_v1(test_request(&s, &x, &[], b))
        .unwrap_err();
    assert!(empty.to_string().contains("XRD_STRUCTURE_SPECTRUM_LINE"));
    Ok(())
}

#[test]
fn five_close_lines_match_independent_signed_scipy_sum_without_width_inference()
-> anyhow::Result<()> {
    let cubic = CIF
        .replace("_length_a 1", "_length_a 5")
        .replace("_length_b 1", "_length_b 5")
        .replace("_length_c 1", "_length_c 5");
    let s = ExplicitStructure::read(&cubic)?;
    let b = [1., 110.12];
    let x = [16., 17.72, 18., 29., 30.95, 35.9, 37., 48., 80., 87., 100.];
    // Listed wavelength/weight data only. Synthetic .27/.07 component
    // profile widths are not inferred from any archive emission widths.
    let pairs = [
        (1.540596, 0.5791),
        (1.54441, 0.2417),
        (1.534753, 0.0159),
        (1.541058, 0.0762),
        (1.544721, 0.0871),
    ];
    let ids = pairs.map(|(l, _)| digest(&s, b, l));
    let lines = std::array::from_fn::<_, 5, _>(|i| SyntheticSpectrumLine {
        wavelength_a: pairs[i].0,
        relative_weight: pairs[i].1,
        catalog_sha256: &ids[i],
    });
    let r = s.evaluate_synthetic_spectrum_v1(test_request(&s, &x, &lines, b))?;
    assert_eq!(r.signed_center_counts(), &[618; 5]);
    assert!((r.normalized_weights().iter().sum::<f64>() - 1.).abs() < 1e-14);
    let expected = [
        49.03732685923691,
        34317.31145748743,
        5918.7273335471045,
        18.172485935363014,
        8151.916588141821,
        3580.309758820624,
        20.240597143735332,
        4.404069729394001,
        8.544876598153587,
        315.2854659295649,
        7.420788411507462,
    ];
    for (&y, want) in r.values().iter().zip(expected) {
        assert!((y - want).abs() < 2e-11 * want.max(1.), "{y} vs {want}");
    }
    let mono = s.evaluate_synthetic_spectrum_v1(test_request(&s, &x, &lines[..1], b))?;
    assert!(
        r.values()
            .iter()
            .zip(mono.values())
            .any(|(a, b)| (a - b).abs() > 1000.)
    );
    Ok(())
}

#[test]
fn angular_lorentz_is_evaluated_once_at_each_peak_center() -> anyhow::Result<()> {
    use apio_xrd::structure_input::SyntheticAngularLorentzian;
    let s = ExplicitStructure::read(CIF)?;
    let b = [54., 75.];
    let x = [55., 59.9, 60., 61., 64., 66.734, 70.];
    let a = digest(&s, b, 1.);
    let c = digest(&s, b, 1.1);
    let lines = [
        SyntheticSpectrumLine {
            wavelength_a: 1.,
            relative_weight: 1.,
            catalog_sha256: &a,
        },
        SyntheticSpectrumLine {
            wavelength_a: 1.1,
            relative_weight: 3.,
            catalog_sha256: &c,
        },
    ];
    let r = || {
        let mut r = test_request(&s, &x, &lines, b);
        r.lorentzian_fwhm_deg = 0.03;
        r
    };
    let p = s.evaluate_synthetic_angular_spectrum_v1(
        r(),
        SyntheticAngularLorentzian {
            domain_two_theta_deg: [48., 82.],
            high_fwhm_deg: 0.14,
        },
    )?;
    // SciPy voigt_profile at fixed L=.06427213/.08533594 for the
    // two CENTER angles (60, 66.734...), not L computed at sampled x.
    let oracle = [
        0.01585909989643208,
        51.34712027244371,
        69.41934047360581,
        0.2862980316959392,
        0.1226334747885388,
        154.8811434460395,
        0.07729055555752026,
    ];
    for (&u, v) in p.values().iter().zip(oracle) {
        assert!((u - v).abs() < 2e-10, "{u} vs {v}");
    }
    let flat = s.evaluate_synthetic_angular_spectrum_v1(
        r(),
        SyntheticAngularLorentzian {
            domain_two_theta_deg: [48., 82.],
            high_fwhm_deg: 0.03,
        },
    )?;
    let old = s.evaluate_synthetic_spectrum_v1(r())?;
    assert_eq!(flat.values(), old.values());
    assert_ne!(flat.request_sha256(), old.request_sha256());
    assert_ne!(flat.request_sha256(), p.request_sha256());
    Ok(())
}

#[test]
fn angular_law_refuses_incomplete_domain_or_nonphysical_width_at_either_endpoint()
-> anyhow::Result<()> {
    use apio_xrd::structure_input::SyntheticAngularLorentzian;
    let s = ExplicitStructure::read(CIF)?;
    let b = [54., 75.];
    let x = [55., 59.9, 60., 61., 64., 66.734, 70.];
    let a = digest(&s, b, 1.);
    let lines = [SyntheticSpectrumLine {
        wavelength_a: 1.,
        relative_weight: 1.,
        catalog_sha256: &a,
    }];
    for (domain, high, low, g) in [
        ([55., 82.], 0.14, 0.03, 0.27),
        ([48., 180.], 0.14, 0.03, 0.27),
        ([48., 82.], -0.1, 0.03, 0.27),
        ([48., 82.], f64::NAN, 0.03, 0.27),
        ([48., 82.], 0.14, -0.01, 0.27),
        ([48., 82.], 0., 0.03, 0.),
    ] {
        let mut r = test_request(&s, &x, &lines, b);
        r.lorentzian_fwhm_deg = low;
        r.gaussian_fwhm_deg = g;
        let e = s
            .evaluate_synthetic_angular_spectrum_v1(
                r,
                SyntheticAngularLorentzian {
                    domain_two_theta_deg: domain,
                    high_fwhm_deg: high,
                },
            )
            .unwrap_err();
        assert!(
            e.to_string().contains("XRD_STRUCTURE_SPECTRUM_ANGULAR"),
            "{e}"
        );
    }
    Ok(())
}
