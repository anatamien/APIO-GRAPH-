use apio_xrd::{
    WorkerRequest,
    structure_input::{
        ExplicitStructure, FixedProfileGeometry, FixedProfileRequest, SignedReflection,
    },
};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const CIF: &str = "data_demo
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
O1 0.27 0.23 0.37
loop_
_space_group_symop_operation_xyz
'x,y,z'
";
fn fixture() -> Value {
    let source = ExplicitStructure::read(CIF).unwrap();
    let reflections = [
        SignedReflection {
            hkl: [1, 0, 0],
            lorentz_polarization: 1.,
        },
        SignedReflection {
            hkl: [-1, 0, 0],
            lorentz_polarization: 1.,
        },
    ];
    let x = (0..201)
        .map(|i| 7.5 + 0.04 * f64::from(i))
        .collect::<Vec<_>>();
    let f = source
        .evaluate_profile(FixedProfileRequest {
            source_sha256: source.source_sha256(),
            operation_sha256: source.operation_sha256(),
            edits: &[],
            two_theta_deg: &x,
            geometry: FixedProfileGeometry {
                wavelength_a: 1.540593,
                gaussian_fwhm_deg: 0.31,
                lorentzian_fwhm_deg: 0.06,
            },
            signed_reflections: &reflections,
        })
        .unwrap();
    json!({"action":"fit-structure-v1","request":{
        "version":1,"cif":CIF,"source_sha256":source.source_sha256(),"operation_sha256":source.operation_sha256(),
        "x_deg":x.iter().map(f64::to_string).collect::<Vec<_>>(),
        "intensity":f.iter().map(|&u|(25.+2.5*u).to_string()).collect::<Vec<_>>(),
        "sigma":vec!["1.2";x.len()],"fixed_background":vec!["25";x.len()],
        "held_out":(0..x.len()).map(|i|(87..=117).contains(&i)).collect::<Vec<_>>(),
        "geometry":{"wavelength_a":"1.540593","gaussian_fwhm_deg":"0.31","lorentzian_fwhm_deg":"0.06"},
        "reflections":[{"hkl":[1,0,0],"lorentz_polarization":"1"},{"hkl":[-1,0,0],"lorentz_polarization":"1"}],
        "parameters":[{"kind":"coordinate","site":1,"direction":0,"bounds":["-0.05","0.05"]}]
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
    let r = p.wait_with_output().unwrap();
    (r.status.success(), String::from_utf8(r.stdout).unwrap())
}
fn accepted(q: &Value) -> Value {
    let (ok, text) = run(q);
    assert!(ok, "{text}");
    assert!(text.contains("Pfit\n"));
    serde_json::from_str(text.lines().find_map(|s| s.strip_prefix('R')).unwrap()).unwrap()
}
fn refused(q: &Value, error: &str) {
    let (ok, text) = run(q);
    assert!(
        !ok && text.contains(error) && !text.lines().any(|s| s.starts_with('R')),
        "{text}"
    );
}

#[test]
fn guarded_response_has_input_provenance_no_raw_echo_and_exact_replay() {
    let q = fixture();
    let r = accepted(&q);
    assert_eq!(r["version"], 1);
    assert_eq!(r["method"], "fixed-profile-structure-fit-v1");
    assert_eq!(r["source_sha256"], q["request"]["source_sha256"]);
    assert_eq!(r["operation_sha256"], q["request"]["operation_sha256"]);
    assert_eq!(r["request_sha256"].as_str().unwrap().len(), 64);
    assert_eq!(r["result"]["status"], "not-separated");
    assert!(r["result"]["offsets"].is_null());
    assert_eq!(r["result"]["projected_rank"], 0);
    assert!((r["result"]["scale"].as_f64().unwrap() - 2.5).abs() < 1e-14);
    for field in ["cif", "x_deg", "intensity", "observed", "request"] {
        assert!(r.get(field).is_none());
    }
    let typed: WorkerRequest = serde_json::from_value(q.clone()).unwrap();
    let encoded = serde_json::to_value(typed).unwrap();
    assert!(encoded["request"]["x_deg"][0].is_string());
    assert!(encoded["request"]["geometry"]["wavelength_a"].is_string());
    assert!(encoded["request"]["parameters"][0]["bounds"][0].is_string());
    assert_eq!(r, accepted(&encoded));
    let mut changed = q;
    let v: f64 = changed["request"]["intensity"][100]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    changed["request"]["intensity"][100] = f64::from_bits(v.to_bits() + 1).to_string().into();
    let r2 = accepted(&changed);
    assert_ne!(r["request_sha256"], r2["request_sha256"]);
    assert_eq!(r["result"]["scale"], r2["result"]["scale"]);
    assert_eq!(r["result"]["train_chi2"], r2["result"]["train_chi2"]);
}

#[test]
fn worker_refuses_unknown_version_stale_digest_and_unknown_geometry() {
    let mut q = fixture();
    q["request"]["version"] = 2.into();
    refused(&q, "XRD_STRUCTURE_FIT_VERSION");
    q["request"]["version"] = 1.into();
    q["request"]["source_sha256"] = "0".repeat(64).into();
    refused(&q, "XRD_STRUCTURE_STALE");
    let mut q = fixture();
    q["request"]["geometry"]["auto_lp"] = true.into();
    refused(&q, "unknown field");
}

#[test]
fn inspection_returns_fit_identity_without_echoing_source() {
    let q = fixture();
    let cif = q["request"]["cif"].clone();
    let inspect = json!({"action":"inspect-structure-v1","request":{"version":1,"cif":cif}});
    let (ok, text) = run(&inspect);
    assert!(ok, "{text}");
    let out: Value =
        serde_json::from_str(text.lines().find_map(|s| s.strip_prefix('R')).unwrap()).unwrap();
    assert_eq!(out["version"], 1);
    assert_eq!(out["source_sha256"], q["request"]["source_sha256"]);
    assert_eq!(out["operation_sha256"], q["request"]["operation_sha256"]);
    assert_eq!(out["expanded_atom_count"], 2);
    assert_eq!(out["sites"][1]["index"], 1);
    assert_eq!(
        out["sites"][1]["fractional_basis"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert!(out.get("cif").is_none());
    let mut invalid = inspect.clone();
    invalid["request"]["version"] = 2.into();
    refused(&invalid, "XRD_STRUCTURE_INSPECT_VERSION");
    invalid = inspect;
    invalid["request"]["cif"] = CIF
        .replace("loop_\n_space_group_symop_operation_xyz\n'x,y,z'", "")
        .into();
    refused(&invalid, "XRD_STRUCTURE_EXPLICIT_SYMMETRY_REQUIRED");
}
