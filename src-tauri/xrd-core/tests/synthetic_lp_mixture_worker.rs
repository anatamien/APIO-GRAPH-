//! Verify no manually normalized scales or reflectivity enter the synthetic mixture.
use apio_xrd::structure_input::ExplicitStructure;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn phase(element: &str, a: f64) -> Value {
    let cif = format!(
        "data_fixture_{element}\n_cell_length_a {a}\n_cell_length_b {a}\n_cell_length_c {a}\n_cell_angle_alpha 90\n_cell_angle_beta 90\n_cell_angle_gamma 90\nloop_\n_space_group_symop_operation_xyz\n'x,y,z'\nloop_\n_atom_site_label\n_atom_site_type_symbol\n_atom_site_fract_x\n_atom_site_fract_y\n_atom_site_fract_z\n{element}1 {element} 0 0 0\n"
    );
    let s = ExplicitStructure::read(&cif).unwrap();
    let digest = |lo, hi| {
        s.reflection_catalog_v1(s.source_sha256(), s.operation_sha256(), lo, hi, 1.)
            .unwrap()
            .sha256
    };
    json!({"cif":cif,"source_sha256":s.source_sha256(),"operation_sha256":s.operation_sha256(),
        "analysis_catalog_sha256":digest(52.13,107.37),"reference_catalog_sha256":digest(1.13,148.37)})
}

fn sample() -> Value {
    json!({"action":"fit-synthetic-fixed-lp-mixture-v1","request":{
        "version":1,"lp_model":"bb-area-unpolarized-4fp-v1","origin":{"kind":"synthetic","fixture_sha256":"a".repeat(64)},
        "analysis_deg":["52.13","107.37"],"reference_deg":["1.13","148.37"],
        "geometry":{"wavelength_a":"1","gaussian_fwhm_deg":".27","lorentzian_fwhm_deg":".07"},
        "x_deg":["54","56","59","60","63","65","67","75","81","90","97","102"],
        "held_out":[false,false,true,false,false,false,false,false,false,true,false,false],
        "sigma":vec![".35";12],"fixed_background":vec!["12";12],
        "intensity":["12.040805016037748","12.015553709381754","12.061665618291928","25.631249858627985",
            "12.008592619681918","12.00443633489417","12.00348360246416","12.133943183091757",
            "12.004822878564212","21.439334405576226","12.08059186050522","12.002711206440019"],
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
    assert!((x.as_f64().unwrap() - want).abs() < 3e-10, "{x} vs {want}");
}

#[test]
fn fits_one_common_lp_table_law_and_estimates_tail_without_refitting() {
    let q = sample();
    let r = accepted(&q);
    assert_eq!(r, accepted(&q));
    assert_eq!(r["support_status"], "finite-only");
    assert_eq!(r["scientific_validation"], "not-evaluated");
    for (i, (a, b, weight, tail, max)) in [
        (18, 26, 30., 7.592887260407501e-05, 0.00020552521521669792),
        (20, 32, 70., 0.03397605787966529, 0.11148735109955556),
    ]
    .into_iter()
    .enumerate()
    {
        let p = &r["phases"][i];
        assert_eq!(p["analysis_signed_count"], a);
        assert_eq!(p["reference_signed_count"], b);
        assert_eq!(p["tail"]["added_signed_centers"], b - a);
        close(&p["relative_weight_pct"], weight);
        close(&p["tail"]["all"]["rms_sigma"], tail);
        close(&p["tail"]["all"]["max_sigma"], max);
        assert!(p.get("reflections").is_none());
    }
    close(&r["train_rms_sigma"], 0.);
    close(&r["held_out_rms_sigma"], 0.);
}

#[test]
fn stale_manual_or_measured_input_cannot_run_a_fit() {
    let q = sample();
    let mut measured = q.clone();
    measured["request"]["origin"]["kind"] = json!("measured");
    let mut stale = q.clone();
    stale["request"]["phases"][0]["reference_catalog_sha256"] = json!("0".repeat(64));
    let mut manual = q.clone();
    manual["request"]["phases"][0]["lp"] = json!([1.]);
    let mut mass = q.clone();
    mass["request"]["phases"][0]["cell_mass_u"] = json!(100.);
    let mut duplicate = q;
    duplicate["request"]["phases"][1] = duplicate["request"]["phases"][0].clone();
    for (q, code) in [
        (measured, "unknown variant"),
        (stale, "XRD_QPA_CATALOG_STALE"),
        (manual, "unknown field"),
        (mass, "unknown field"),
        (duplicate, "XRD_QPA_DUPLICATE_PHASE"),
    ] {
        let (ok, s) = run(&q);
        assert!(
            !ok && s.contains(code) && !s.lines().any(|l| l.starts_with(['P', 'R'])),
            "{s}"
        );
    }
}

#[test]
fn held_edits_only_change_held_loss_and_identity_and_phase_order_is_explicit() {
    let q = sample();
    let base = accepted(&q);
    let mut changed = q.clone();
    changed["request"]["intensity"][2] = json!("14.061665618291928");
    let hold = accepted(&changed);
    assert_eq!(base["phases"], hold["phases"]);
    assert_eq!(base["train_rms_sigma"], hold["train_rms_sigma"]);
    assert_ne!(base["request_sha256"], hold["request_sha256"]);
    close(&hold["held_out_rms_sigma"], 2. / (0.35 * 2_f64.sqrt()));

    let mut private_provenance = q.clone();
    private_provenance["request"]["origin"]["fixture_sha256"] = json!("b".repeat(64));
    let prov = accepted(&private_provenance);
    assert_eq!(base["phases"], prov["phases"]);
    assert_ne!(base["request_sha256"], prov["request_sha256"]);

    let mut swapped = q;
    swapped["request"]["phases"]
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    let reversed = accepted(&swapped);
    assert_ne!(base["request_sha256"], reversed["request_sha256"]);
    assert_eq!(
        base["phases"][0]["source_sha256"],
        reversed["phases"][1]["source_sha256"]
    );
    close(&reversed["phases"][0]["relative_weight_pct"], 70.);
    close(&reversed["phases"][1]["relative_weight_pct"], 30.);
}
