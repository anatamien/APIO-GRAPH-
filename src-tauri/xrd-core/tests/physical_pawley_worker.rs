use apio_xrd::WorkerRequest;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn fixture(gain: bool) -> Value {
    let n = 257;
    let x = (0..n)
        .map(|i| 39.0 + (i as f64) * 0.0078125)
        .collect::<Vec<_>>();
    let fwhm: f64 = 0.25;
    let constant = std::f64::consts::LN_2;
    let y = x
        .iter()
        .map(|t| {
            let z = 2.0 * (t - 40.0) / fwhm;
            5.0 + 2.0 / fwhm
                * (constant / std::f64::consts::PI).sqrt()
                * (-constant * z * z).exp()
                * 17.0
        })
        .collect::<Vec<_>>();
    let decimals = |values: &[f64]| values.iter().map(|v| v.to_string()).collect::<Vec<_>>();
    json!({"action":"fit-physical-pawley-v1","request":{
        "version":1,"joint_holdout_gain":gain,"x_deg":decimals(&x),"intensity":decimals(&y),
        "sigma":vec!["1.5";n],"fixed_background":vec!["5";n],
        "held_out":(0..n).map(|i|i%6==0).collect::<Vec<_>>(),
        "groups":[{"id":"a","lines":[{"center_deg":"40","fwhm_deg":"0.25","asymmetry":"1","eta_low":"0","eta_high":"0","fraction":"1"}]}]
    }})
}

fn run(bytes: &[u8]) -> (bool, String) {
    let mut p = Command::new(env!("CARGO_BIN_EXE_apio-xrd"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin.take().unwrap().write_all(bytes).unwrap();
    let out = p.wait_with_output().unwrap();
    (out.status.success(), String::from_utf8(out.stdout).unwrap())
}

fn encoded(q: &Value) -> Vec<u8> {
    let req: WorkerRequest = serde_json::from_value(q.clone()).unwrap();
    serde_json::to_vec(&req).unwrap()
}

fn successful(q: &Value) -> Value {
    let (ok, s) = run(&encoded(q));
    assert!(ok, "{s}");
    let payload = s.lines().find_map(|s| s.strip_prefix('R')).unwrap();
    serde_json::from_str(payload).unwrap()
}

#[test]
fn explicit_opt_in_preserves_the_ordinary_report_and_measured_grid_identity() {
    let mut normal = successful(&fixture(false));
    let mut diagnostic = successful(&fixture(true));
    assert_eq!(normal["version"], 1);
    assert_eq!(normal["joint_holdout_gain"]["kind"], "not_requested");
    assert_eq!(diagnostic["joint_holdout_gain"]["kind"], "ratio");
    assert!(diagnostic["joint_holdout_gain"]["value"].as_f64().unwrap() > 0.0);
    normal.as_object_mut().unwrap().remove("joint_holdout_gain");
    diagnostic
        .as_object_mut()
        .unwrap()
        .remove("joint_holdout_gain");
    assert_eq!(normal, diagnostic);
    assert!((normal["fit"]["groups"][0]["area"].as_f64().unwrap() - 17.0).abs() < 1e-10);
    assert_eq!(normal["fit"]["fitted"].as_array().unwrap().len(), 257);
    let mut altered = fixture(true);
    let v = altered["request"]["intensity"][0]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    altered["request"]["intensity"][0] = json!(v.next_up().to_string());
    let changed = successful(&altered);
    assert_ne!(
        changed["fit"]["request_sha256"],
        normal["fit"]["request_sha256"]
    );
    for key in ["fitted", "groups", "train"] {
        assert_eq!(changed["fit"][key], normal["fit"][key]);
    }
    assert_eq!(
        changed["joint_holdout_gain"],
        successful(&fixture(true))["joint_holdout_gain"]
    );
}

#[test]
fn no_holdout_and_strict_refusals_do_not_fall_back() {
    let mut q = fixture(true);
    q["request"]["held_out"] = json!(vec![false; 257]);
    let result = successful(&q);
    assert_eq!(result["joint_holdout_gain"]["kind"], "no_holdout");
    assert!(result["fit"]["held_out"].is_null());
    let mut wrong = q.clone();
    wrong["request"]["version"] = json!(2);
    let (ok, out) = run(&encoded(&wrong));
    assert!(
        !ok && out.contains("XRD_PAWLEY_WIRE_VERSION") && !out.lines().any(|l| l.starts_with('R'))
    );
    wrong = q.clone();
    wrong["request"]["groups"][0]["lines"][0]["eta_high"] = json!("1.1");
    assert!(!run(&encoded(&wrong)).0);
    let mut bad = q.clone();
    bad["request"]["auto_fit"] = json!(true);
    assert!(serde_json::from_value::<WorkerRequest>(bad).is_err());
    let mut bypass = q.clone();
    bypass["request"]["sigma"][0] = json!(1.5);
    assert!(serde_json::from_value::<WorkerRequest>(bypass).is_err());
    let mut bounded = q.clone();
    bounded["request"]["groups"] = json!(vec![q["request"]["groups"][0].clone(); 257]);
    let (ok, out) = run(&encoded(&bounded));
    assert!(
        !ok && out.contains("XRD_DECOMPOSITION_GROUP_LIMIT")
            && !out.lines().any(|l| l.starts_with('R'))
    );
    let valid = encoded(&q);
    assert!(!run(&valid[..valid.len() - 6]).0);
    assert!(!run(&[valid.as_slice(), b"{}"].concat()).0);
}

#[test]
fn explicit_large_worker_retains_all_groups_and_refuses_unavailable_gain() {
    let mut request = fixture(false);
    request["action"] = json!("fit-large-physical-pawley-profile-v1");
    request["request"]["held_out"] = json!(vec![false; 257]);
    let row = request["request"]["groups"][0].clone();
    request["request"]["groups"] = json!(
        (0..257)
            .map(|i| {
                let mut copy = row.clone();
                copy["id"] = json!(format!("ref-{i}"));
                copy
            })
            .collect::<Vec<_>>()
    );
    let result = successful(&request);
    assert_eq!(result["version"], 1);
    assert_eq!(
        result["fit"]["method"],
        "large-fixed-physical-split-pv-pawley-v1"
    );
    assert_eq!(result["fit"]["groups"].as_array().unwrap().len(), 257);
    assert_eq!(result["fit"]["individual_areas_certified"], false);
    assert!(result["fit"].get("intensity_rank").is_none());
    assert_eq!(result["joint_holdout_gain"]["kind"], "not_evaluated");
    request["request"]["joint_holdout_gain"] = json!(true);
    let (ok, out) = run(&encoded(&request));
    assert!(
        !ok && out.contains("XRD_PAWLEY_LARGE_GAIN_UNAVAILABLE")
            && !out.lines().any(|l| l.starts_with('R'))
    );
}
