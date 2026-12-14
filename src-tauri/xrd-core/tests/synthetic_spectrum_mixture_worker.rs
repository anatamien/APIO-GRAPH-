//! Exact synthetic two-phase/five-line mixture generated independently in SciPy.
use apio_xrd::structure_input::ExplicitStructure;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};
const LAM: [f64; 5] = [1., 1.1, 1.03, 1.08, 1.02];

fn phase(element: &str, a: f64) -> Value {
    let cif = format!(
        "data_fixture_{element}\n_cell_length_a {a}\n_cell_length_b {a}\n_cell_length_c {a}\n_cell_angle_alpha 90\n_cell_angle_beta 90\n_cell_angle_gamma 90\nloop_\n_space_group_symop_operation_xyz\n'x,y,z'\nloop_\n_atom_site_label\n_atom_site_type_symbol\n_atom_site_fract_x\n_atom_site_fract_y\n_atom_site_fract_z\n{element}1 {element} 0 0 0\n"
    );
    let s = ExplicitStructure::read(&cif).unwrap();
    let digests = LAM.map(|l| {
        s.reflection_catalog_v1(s.source_sha256(), s.operation_sha256(), 1.13, 148.37, l)
            .unwrap()
            .sha256
    });
    json!({"cif":cif,"source_sha256":s.source_sha256(),"operation_sha256":s.operation_sha256(),
        "catalog_sha256_by_line":digests})
}

fn sample() -> Value {
    json!({"action":"fit-synthetic-fixed-spectrum-lp-mixture-v1","request":{
        "version":1,"lp_model":"bb-area-unpolarized-4fp-v1","origin":{"kind":"synthetic","fixture_sha256":"a".repeat(64)},
        "center_bounds_deg":["1.13","148.37"],"gaussian_fwhm_deg":".27","lorentzian_fwhm_deg":".07",
        "lines":LAM.iter().zip([1,3,2,4,5]).map(|(l,w)|json!({"wavelength_a":l.to_string(),"relative_weight":w.to_string()})).collect::<Vec<_>>(),
        "x_deg":["54","56","59","60","63","65","67","75","81","90","97","102"],
        "held_out":[false,false,true,false,false,false,false,false,false,true,false,false],
        "sigma":vec![".35";12],"fixed_background":vec!["12";12],
        "intensity":["12.111403690224092","24.832637966530953","12.02817930074166","12.931260957857864",
            "12.020164288233765","12.158964774974567","12.33937131324456","12.015829397554729",
            "12.011728053459215","12.634145365409998","12.010091132974882","13.368240829936324"],
        "phases":[phase("C",1.),phase("O",1.15)]
    }})
}

fn run(q: &Value) -> (bool, String) {
    let mut p = Command::new(env!("CARGO_BIN_EXE_apio-xrd"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(q).unwrap())
        .unwrap();
    let o = p.wait_with_output().unwrap();
    (o.status.success(), String::from_utf8(o.stdout).unwrap())
}
fn accepted(q: &Value) -> Value {
    let (ok, s) = run(q);
    assert!(ok, "{s}");
    serde_json::from_str(s.lines().find_map(|x| x.strip_prefix('R')).unwrap()).unwrap()
}
fn close(x: &Value, want: f64) {
    assert!((x.as_f64().unwrap() - want).abs() < 3e-9, "{x} vs {want}");
}

#[test]
fn shared_five_line_spectrum_recovers_known_weights_not_one_scale_per_line() {
    let q = sample();
    let r = accepted(&q);
    assert_eq!(r, accepted(&q));
    assert_eq!(r["support_status"], "finite-only");
    assert_eq!(r["scientific_validation"], "not-evaluated");
    assert_eq!(r["phases"][0]["signed_center_counts"], json!(vec![26; 5]));
    assert_eq!(r["phases"][1]["signed_center_counts"], json!(vec![32; 5]));
    for (i, (w, scale)) in [(30., 0.04995545638472362), (70., 0.05753482789384499)]
        .into_iter()
        .enumerate()
    {
        close(&r["phases"][i]["relative_weight_pct"], w);
        close(&r["phases"][i]["phase_scale"], scale);
    }
    close(&r["train_rms_sigma"], 0.);
    close(&r["held_out_rms_sigma"], 0.);
    let mut h = q;
    h["request"]["intensity"][2] = json!("14.02817930074166");
    let h = accepted(&h);
    assert_eq!(h["phases"], r["phases"]);
    assert_eq!(h["train_rms_sigma"], r["train_rms_sigma"]);
    assert_ne!(h["request_sha256"], r["request_sha256"]);
    close(&h["held_out_rms_sigma"], 2. / (0.35 * 2_f64.sqrt()));
}

#[test]
fn wrong_order_missing_line_or_manual_phase_spectrum_refuse_instead_of_falling_back() {
    let q = sample();
    let mut stale = q.clone();
    stale["request"]["phases"][1]["catalog_sha256_by_line"]
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    let mut missing = q.clone();
    missing["request"]["phases"][0]["catalog_sha256_by_line"]
        .as_array_mut()
        .unwrap()
        .pop();
    let mut measured = q.clone();
    measured["request"]["origin"]["kind"] = json!("measured");
    let mut manual = q.clone();
    manual["request"]["phases"][0]["lines"] = json!([]);
    for (q, code) in [
        (stale, "XRD_STRUCTURE_SPECTRUM_STALE"),
        (missing, "XRD_QPA_SPECTRUM_LINES"),
        (measured, "unknown variant"),
        (manual, "unknown field"),
    ] {
        let (ok, s) = run(&q);
        assert!(
            !ok && s.contains(code) && !s.lines().any(|l| l.starts_with(['P', 'R'])),
            "{s}"
        );
    }
}

fn angular(q: Value, high: &str) -> Value {
    json!({"action":"fit-synthetic-angular-spectrum-lp-mixture-v1","request":{
        "mixture":q["request"],"angular":{"domain_two_theta_deg":["1.13","148.37"],"high_fwhm_deg":high}
    }})
}

#[test]
fn angular_mixture_reaches_known_fractions_and_flat_keeps_existing_fixed_result() {
    let q = sample();
    let old = accepted(&q);
    let same = accepted(&angular(q.clone(), ".07"));
    assert_eq!(same["angular"]["high_fwhm_deg"], "0.07");
    assert_ne!(same["request_sha256"], old["request_sha256"]);
    for key in [
        "train_rms_sigma",
        "held_out_rms_sigma",
        "training_condition",
        "normalized_source_weights",
    ] {
        assert_eq!(same[key], old[key], "{key}");
    }
    for i in 0..2 {
        assert_ne!(
            same["phases"][i]["phase_spectrum_sha256"],
            old["phases"][i]["phase_spectrum_sha256"]
        );
        assert_eq!(
            same["phases"][i]["relative_weight_pct"],
            old["phases"][i]["relative_weight_pct"]
        );
        assert_eq!(
            same["phases"][i]["phase_scale"],
            old["phases"][i]["phase_scale"]
        );
    }

    let mut q = q;
    q["request"]["lorentzian_fwhm_deg"] = json!(".03");
    // Distinct SciPy summation over signed centers, each with its own width.
    q["request"]["intensity"] = json!([
        "12.07240543947327",
        "25.790541205154632",
        "12.018923281481879",
        "12.988960203660799",
        "12.013941777217749",
        "12.121697722243239",
        "12.301913532814737",
        "12.012274124335898",
        "12.0094296058519",
        "12.651210562591586",
        "12.00942025430226",
        "13.3689227862412"
    ]);
    let q = angular(q, ".14");
    let r = accepted(&q);
    assert_eq!(r, accepted(&q));
    close(&r["phases"][0]["relative_weight_pct"], 30.);
    close(&r["phases"][1]["relative_weight_pct"], 70.);
    close(&r["train_rms_sigma"], 0.);
    close(&r["held_out_rms_sigma"], 0.);
    let mut shifted = q;
    shifted["request"]["mixture"]["intensity"][2] = json!("14.018923281481879");
    let h = accepted(&shifted);
    assert_eq!(h["phases"], r["phases"]);
    assert_eq!(h["train_rms_sigma"], r["train_rms_sigma"]);
    assert_ne!(h["request_sha256"], r["request_sha256"]);
    close(&h["held_out_rms_sigma"], 2. / (0.35 * 2_f64.sqrt()));
}

#[test]
fn angular_mixture_refuses_partial_domain_bad_width_or_fake_measured_origin() {
    let mut input = angular(sample(), ".14");
    let mut negative = input.clone();
    negative["request"]["angular"]["high_fwhm_deg"] = json!("-0.14");
    let mut invalid = input.clone();
    invalid["request"]["mixture"]["phases"][0]["angular"] = json!({"high_fwhm_deg":1.});
    let mut measured = input.clone();
    measured["request"]["mixture"]["origin"]["kind"] = json!("measured");
    input["request"]["angular"]["domain_two_theta_deg"][1] = json!("140");
    for (q, code) in [
        (input, "XRD_STRUCTURE_SPECTRUM_ANGULAR"),
        (negative, "XRD_STRUCTURE_SPECTRUM_ANGULAR"),
        (invalid, "unknown field"),
        (measured, "unknown variant"),
    ] {
        let (ok, s) = run(&q);
        assert!(
            !ok && s.contains(code) && !s.lines().any(|l| l.starts_with(['P', 'R'])),
            "{s}"
        );
    }
}
