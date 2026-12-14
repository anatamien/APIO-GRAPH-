use apio_xrd::WorkerRequest;
use apio_xrd::calibration::{CalibrationRequest, calibrate};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn fixture() -> Value {
    let v: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/broadening-raw-reference.json"
    ))
    .unwrap();
    let cal: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/calibration-profile-references.json"
    ))
    .unwrap();
    let c = &cal["known_sigma_squared_width_case"];
    let mut rows = c["rows"].as_array().unwrap().clone();
    rows.sort_by(|a, b| {
        a["angle_deg"]
            .as_f64()
            .unwrap()
            .total_cmp(&b["angle_deg"].as_f64().unwrap())
    });
    let observations:Vec<_>=rows.iter().map(|r|json!({
        "id":r["id"],"angle":r["angle_deg"].as_f64().unwrap().to_string(),
        "value":r["value"].as_f64().unwrap().to_string(),"sigma":r["sigma"].as_f64().unwrap().to_string()
    })).collect();
    let held = c["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["holdout"] == true)
        .map(|r| r["id"].clone())
        .collect::<Vec<_>>();
    let calibration = json!({"version":1,"observations":observations,"squared_input":true,"holdout_ids":held,
        "reference":c["reference_coefficients_deg2"].as_array().unwrap().iter().map(|v|v.as_f64().unwrap().to_string()).collect::<Vec<_>>(),
        "standard":"Synthetic independent standard","reference_source":"SciPy reference fixture","instrument":"Fixture",
        "conditions":"Independent stable settings","specimen_assumption":"specified","wavelength":"1.5406",
        "geometry":"bragg-brentano-symmetric","tolerance":"0.05"});
    let request: CalibrationRequest = serde_json::from_value(calibration.clone()).unwrap();
    let fitted = calibrate(request).unwrap();
    assert!(fitted.validation.passed);
    let mut x = Vec::new();
    let mut y = Vec::new();
    let mut peaks = Vec::new();
    let profile = v["profiles"].as_array().unwrap();
    let offsets = v["offsets_deg"].as_array().unwrap();
    for (i, c0) in v["centers_deg"].as_array().unwrap().iter().enumerate() {
        let c = c0.as_f64().unwrap();
        let start = x.len();
        x.extend(
            offsets
                .iter()
                .map(|d| (c + d.as_f64().unwrap()).to_string()),
        );
        y.extend(
            profile[i]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_f64().unwrap().to_string()),
        );
        peaks.push(json!({"center_deg":c.to_string(),"range_deg":[x[start],x.last().unwrap()]}));
    }
    let sigma = vec![v["sigma"].as_f64().unwrap().to_string(); x.len()];
    json!({"action":"estimate-broadening-v1","request":{
        "version":1,"x_deg":x,"intensity":y,"sigma":sigma,"peaks":peaks,
        "held_out":v["holdout_indices"],"phase_id":"synthetic-phase","reviewed_isolated":true,
        "geometry":"bragg-brentano-symmetric","instrument":"Fixture","conditions":"Independent stable settings",
        "wavelengths_a":["1.5406"],"zero_bound_deg":"0.15","calibration_source_sha256":fitted.source_sha256,
        "calibration":calibration
    }})
}

fn run(value: &Value) -> (bool, String) {
    let mut p = Command::new(env!("CARGO_BIN_EXE_apio-xrd"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    p.stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(value).unwrap())
        .unwrap();
    let o = p.wait_with_output().unwrap();
    (o.status.success(), String::from_utf8(o.stdout).unwrap())
}
fn accepted(request: &Value) -> Value {
    let (ok, text) = run(request);
    assert!(ok, "{text}");
    assert!(text.contains("Pfit\n"));
    serde_json::from_str(
        text.lines()
            .find_map(|line| line.strip_prefix('R'))
            .unwrap(),
    )
    .unwrap()
}
fn refused(request: &Value, error: &str) {
    let (ok, text) = run(request);
    assert!(
        !ok && text.contains(error) && !text.lines().any(|l| l.starts_with('R')),
        "{text}"
    );
}
#[test]
fn raw_profile_command_recalculates_calibration_and_reports_provenance_and_estimates() {
    let q = fixture();
    let r = accepted(&q);
    assert_eq!(r["version"], 1);
    assert_eq!(r["method"], "lorentzian-size-strain-v1");
    assert_eq!(r["phase_id"], "synthetic-phase");
    assert_eq!(
        r["calibration_source_sha256"],
        q["request"]["calibration_source_sha256"]
    );
    assert_eq!(r["source_sha256"].as_str().unwrap().len(), 64);
    assert_eq!(r["size"]["kind"], "interior");
    assert_eq!(r["strain"]["kind"], "interior");
    assert!((r["size"]["angstrom"].as_f64().unwrap() - 299.09495340726306).abs() < 0.02);
    assert!((r["strain"]["value"].as_f64().unwrap() - 0.000992746).abs() < 5e-8);
    assert_eq!(r["peaks"].as_array().unwrap().len(), 10);
    assert_eq!(r["held_out"], json!([2, 5, 8]));
    assert_eq!(r, accepted(&q));
    let mut adjusted = q.clone();
    let intensity = adjusted["request"]["intensity"][347]
        .as_str()
        .unwrap()
        .parse::<f64>()
        .unwrap();
    adjusted["request"]["intensity"][347] = json!(intensity.next_up().to_string());
    assert_ne!(r["source_sha256"], accepted(&adjusted)["source_sha256"]);
    let typed: WorkerRequest = serde_json::from_value(adjusted.clone()).unwrap();
    let serialized = serde_json::to_value(typed).unwrap();
    assert_eq!(
        serialized["request"]["intensity"][347],
        adjusted["request"]["intensity"][347]
    );
    assert!(serialized["request"]["calibration"]["observations"][0]["angle"].is_string());
    assert!(serialized["request"]["peaks"][0]["range_deg"][0].is_string());
    assert_eq!(accepted(&adjusted), accepted(&serialized));
}
#[test]
fn raw_profile_command_rejects_bad_calibration_and_incompatible_spectrum() {
    let q = fixture();
    let mut tampered = q.clone();
    tampered["request"]["calibration_source_sha256"] = json!("0".repeat(64));
    refused(&tampered, "XRD_BROADENING_CALIBRATION_SOURCE");
    let mut bad_holdout = q.clone();
    let i = bad_holdout["request"]["calibration"]["holdout_ids"][0]
        .as_str()
        .unwrap()
        .to_owned();
    for row in bad_holdout["request"]["calibration"]["observations"]
        .as_array_mut()
        .unwrap()
    {
        if row["id"] == i {
            let v = row["value"].as_str().unwrap().parse::<f64>().unwrap();
            row["value"] = json!((v + 0.02).to_string());
        }
    }
    refused(&bad_holdout, "XRD_BROADENING_CALIBRATION");
    let mut split = q.clone();
    split["request"]["wavelengths_a"] = json!(["1.5406", "1.5444"]);
    refused(&split, "XRD_BROADENING_SINGLE_LINE");
    let mut dishonest = q.clone();
    dishonest["request"]["calibration"]["passed"] = json!(true);
    refused(&dishonest, "unknown field");
}
