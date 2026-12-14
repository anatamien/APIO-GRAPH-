use apio_xrd::structure_input::{
    CoordinateFitStatus, CoordinateParameter, ExplicitStructure, FixedProfileGeometry,
    JointCoordinate, JointPhase, JointStructureRequest, SignedReflection, fit_joint_structure_v1,
};

fn cif(name: &str, a: f64, two_sites: bool) -> String {
    let second = if two_sites {
        "Si2 Si 0.217 0.296 0.335 1 0\n"
    } else {
        ""
    };
    format!(
        "data_{name}\n_cell_length_a {a}\n_cell_length_b {a}\n_cell_length_c {a}\n\
_cell_angle_alpha 90\n_cell_angle_beta 90\n_cell_angle_gamma 90\n\
loop_\n_space_group_symop_operation_xyz\n'x,y,z'\n\
loop_\n_atom_site_label\n_atom_site_type_symbol\n_atom_site_fract_x\n\
_atom_site_fract_y\n_atom_site_fract_z\n_atom_site_occupancy\n_atom_site_B_iso_or_equiv\n\
Si1 Si 0 0 0 1 0\n{second}"
    )
}

const HKL: [([i32; 3], f64); 6] = [
    ([1, 0, 1], 0.87),
    ([1, 1, 1], 1.12),
    ([2, 0, 0], 0.78),
    ([2, 1, 0], 1.33),
    ([2, 1, 1], 1.01),
    ([3, 0, 1], 0.63),
];
const GEO: FixedProfileGeometry = FixedProfileGeometry {
    wavelength_a: 1.5406,
    gaussian_fwhm_deg: 0.26,
    lorentzian_fwhm_deg: 0.,
};

fn analytic(x: f64, a: f64, second_x: Option<f64>) -> f64 {
    // Independent cubic reciprocal metric, closed form two-Si interference,
    // and normalized Gaussian; no APIO forward projector or optimizer.
    HKL.iter()
        .map(|&([h, k, l], lp)| {
            let q2 = f64::from(h * h + k * k + l * l) / a.powi(2);
            let s2 = q2 / 4.;
            let f = 1.14069998
                + [6.29150009, 3.03530002, 1.98909998, 1.54100001]
                    .into_iter()
                    .zip([2.43860006, 32.3336983, 0.678499997, 81.6937027])
                    .map(|(a, b)| a * (-b * s2).exp())
                    .sum::<f64>();
            let interference = second_x.map_or(1., |v| {
                2. + 2.
                    * (std::f64::consts::TAU
                        * (f64::from(h) * v + f64::from(k) * 0.296 + f64::from(l) * 0.335))
                        .cos()
            });
            let center = 2. * (GEO.wavelength_a * q2.sqrt() / 2.).asin().to_degrees();
            let k = 4. * 2_f64.ln() / GEO.gaussian_fwhm_deg.powi(2);
            2. * lp
                * f
                * f
                * interference
                * (k / std::f64::consts::PI).sqrt()
                * (-k * (x - center).powi(2)).exp()
        })
        .sum()
}

#[test]
fn fits_two_cells_and_one_coordinate_on_training_only() {
    let first_cif = cif("one", 5.67, true);
    let second_cif = cif("two", 4.81, false);
    let first = ExplicitStructure::read(&first_cif).unwrap();
    let second = ExplicitStructure::read(&second_cif).unwrap();
    assert_eq!(first.site_motion(1).unwrap().basis()[0], [1., 0., 0.]);
    let reflections: Vec<_> = HKL
        .iter()
        .flat_map(|&(hkl, lp)| {
            [hkl, hkl.map(|i| -i)].map(|hkl| SignedReflection {
                hkl,
                lorentz_polarization: lp,
            })
        })
        .collect();
    let x: Vec<_> = (0..901).map(|i| 15. + 0.065 * f64::from(i)).collect();
    let bg: Vec<_> = x.iter().map(|x| 15. + 0.1 * x).collect();
    let truth = [1.0017, 0.9978, 0.018];
    let observed: Vec<_> = x
        .iter()
        .zip(&bg)
        .map(|(&x, &bg)| {
            bg + 2.3 * analytic(x, 5.67 * truth[0], Some(0.217 + truth[2]))
                + 1.4 * analytic(x, 4.81 * truth[1], None)
        })
        .collect();
    let held: Vec<_> = x
        .iter()
        .map(|x| {
            (26.55..=27.65).contains(x) || (37.3..=38.6).contains(x) || (45.8..=47.4).contains(x)
        })
        .collect();
    let sigma = vec![2.; x.len()];
    // Construct borrowed phases directly to retain each CIF/hash identity.
    let a = JointPhase {
        source: &first,
        source_sha256: first.source_sha256(),
        operation_sha256: first.operation_sha256(),
        signed_reflections: &reflections,
        dilation_bounds: [0.994, 1.006],
    };
    let b = JointPhase {
        source: &second,
        source_sha256: second.source_sha256(),
        operation_sha256: second.operation_sha256(),
        signed_reflections: &reflections,
        dilation_bounds: [0.994, 1.006],
    };
    let run = |intensity: &[f64]| {
        fit_joint_structure_v1(JointStructureRequest {
            phases: [a, b],
            two_theta_deg: &x,
            geometry: GEO,
            intensity,
            sigma: &sigma,
            fixed_background: &bg,
            held_out: &held,
            coordinate: JointCoordinate {
                phase: 0,
                parameter: CoordinateParameter {
                    site: 1,
                    direction: 0,
                    lower: -0.03,
                    upper: 0.04,
                },
            },
        })
        .unwrap()
    };
    let result = run(&observed);
    assert_eq!(
        result.status,
        CoordinateFitStatus::SupportedLocal,
        "{result:?}"
    );
    let estimate = result.estimate.unwrap();
    for (got, expected) in [
        estimate.dilation[0],
        estimate.dilation[1],
        estimate.coordinate_offset,
    ]
    .into_iter()
    .zip(truth)
    {
        assert!((got - expected).abs() < 2e-6, "{got} != {expected}");
    }
    assert!((estimate.scales[0] - 2.3).abs() < 2e-5 && (estimate.scales[1] - 1.4).abs() < 2e-5);
    assert!(result.holdout_chi2 < 1e-5 && result.fixed_holdout_chi2 > 1.);
    let perturbed: Vec<_> = observed
        .iter()
        .zip(&held)
        .map(|(&y, &held)| y + if held { 1e5 } else { 0. })
        .collect();
    let second = run(&perturbed);
    assert_eq!(
        second.estimate.unwrap().dilation.map(f64::to_bits),
        estimate.dilation.map(f64::to_bits)
    );
    assert_eq!(second.train_chi2.to_bits(), result.train_chi2.to_bits());
    assert_eq!(second.calculated, result.calculated);
    assert!(second.holdout_chi2 > result.holdout_chi2 + 1e6);

    let request = |intensities: &[f64]| {
        serde_json::json!({
            "action": "fit-joint-structure-v1",
            "request": {
               "version": 1,
               "phases": ([(&first_cif, a),(&second_cif,b)].map(|(c,p)|serde_json::json!({
                 "cif":c,"source_sha256":p.source_sha256,"operation_sha256":p.operation_sha256,
                 "dilation_bounds":p.dilation_bounds.map(|v|v.to_string()),
                 "reflections":p.signed_reflections.iter().map(|r|serde_json::json!({
                     "hkl":r.hkl,"lorentz_polarization":r.lorentz_polarization.to_string()
                 })).collect::<Vec<_>>(),
               }))),
               "x_deg":x.iter().map(|v|v.to_string()).collect::<Vec<_>>(),
               "intensity":intensities.iter().map(|v|v.to_string()).collect::<Vec<_>>(),
               "sigma":sigma.iter().map(|v|v.to_string()).collect::<Vec<_>>(),
               "fixed_background":bg.iter().map(|v|v.to_string()).collect::<Vec<_>>(),
               "held_out":held,
               "geometry":{"wavelength_a":"1.5406","gaussian_fwhm_deg":"0.26","lorentzian_fwhm_deg":"0"},
               "coordinate":{"phase":0,"site":1,"direction":0,"bounds":["-0.03","0.04"]}
            }
        })
    };
    let wire = worker(&request(&observed)).unwrap();
    let blind = worker(&request(&perturbed)).unwrap();
    assert_eq!(wire["result"]["status"], "supported-local");
    assert_eq!(wire["source_sha256"][0], first.source_sha256());
    assert_eq!(wire["source_sha256"][1], b.source_sha256);
    assert_eq!(wire["operation_sha256"][1], b.operation_sha256);
    assert_eq!(wire["result"]["estimate"], blind["result"]["estimate"]);
    assert_eq!(wire["result"]["calculated"], blind["result"]["calculated"]);
    assert_ne!(wire["request_sha256"], blind["request_sha256"]);
    let mut stale = request(&observed);
    stale["request"]["phases"][1]["source_sha256"] = serde_json::json!("0".repeat(64));
    assert!(worker(&stale).unwrap_err().contains("XRD_STRUCTURE_STALE"));
    let mut unknown = request(&observed);
    unknown["request"]["omit_diagnostics"] = serde_json::json!(true);
    assert!(worker(&unknown).is_err());
    let absent: Vec<_> = x
        .iter()
        .zip(&bg)
        .map(|(&x, &bg)| bg + 2.3 * analytic(x, 5.67 * truth[0], Some(0.217 + truth[2])))
        .collect();
    let missing = worker(&request(&absent)).unwrap();
    assert!(missing["result"]["estimate"].is_null());
    assert!(missing["result"]["calculated"].is_null());
    let export = |fit: &serde_json::Value, sha: &serde_json::Value, phase| {
        serde_json::json!({
            "action":"export-joint-structure-cif-v1",
            "request":{"version":1,"fit":fit["request"],"fit_request_sha256":sha,"phase":phase}
        })
    };
    for i in [0, 1] {
        let c = worker(&export(&request(&observed), &wire["request_sha256"], i)).unwrap();
        assert_eq!(c["method"], "joint-structure-fit-cif-v1");
        assert_eq!(c["fit"]["source_sha256"], wire["source_sha256"][i]);
        assert_eq!(c["fit"]["operation_sha256"], wire["operation_sha256"][i]);
        let text = c["cif"].as_str().unwrap();
        let copied = ExplicitStructure::read(text).unwrap();
        let original = [a.source, b.source][i];
        let base = original.structure().cell;
        let expected = wire["result"]["estimate"]["dilation"][i].as_f64().unwrap();
        for (old, new) in [base.a, base.b, base.c].into_iter().zip([
            copied.structure().cell.a,
            copied.structure().cell.b,
            copied.structure().cell.c,
        ]) {
            assert!((new - old * expected).abs() < 2e-14);
        }
        assert_eq!(copied.operation_sha256(), original.operation_sha256());
        assert_eq!(copied.structure().sites[0], original.structure().sites[0]);
        if i == 0 {
            assert!((copied.structure().sites[1].position[0] - 0.235).abs() < 2e-6);
        }
        use sha2::{Digest, Sha256};
        assert_eq!(c["output_sha256"], format!("{:x}", Sha256::digest(text)));
    }
    assert!(worker(&export(&request(&observed), &wire["request_sha256"], 2)).is_err());
    assert!(
        worker(&export(&request(&perturbed), &wire["request_sha256"], 0))
            .unwrap_err()
            .contains("XRD_STRUCTURE_FIT_STALE")
    );
    assert!(
        worker(&export(&request(&absent), &missing["request_sha256"], 0))
            .unwrap_err()
            .contains("XRD_STRUCTURE_EXPORT_UNSUPPORTED_FIT")
    );
}

fn worker(req: &serde_json::Value) -> Result<serde_json::Value, String> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut proc = Command::new(env!("CARGO_BIN_EXE_apio-xrd"))
        .arg("--apio-xrd-worker")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    proc.stdin
        .take()
        .unwrap()
        .write_all(req.to_string().as_bytes())
        .unwrap();
    let out = proc.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    stdout
        .lines()
        .find_map(|line| line.strip_prefix('R'))
        .map(|wire| serde_json::from_str(wire).unwrap())
        .ok_or_else(|| format!("{stdout}: {}", String::from_utf8_lossy(&out.stderr)))
}
