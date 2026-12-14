use apio_xrd::structure_input::ExplicitStructure;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const CIF: &str = "data_demo
_cell_length_a 5
_cell_length_b 6
_cell_length_c 7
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
C1 C 0.123 0.25 0.33
loop_
_atom_site_aniso_label
_atom_site_aniso_U_11
_atom_site_aniso_U_22
_atom_site_aniso_U_33
_atom_site_aniso_U_12
_atom_site_aniso_U_13
_atom_site_aniso_U_23
C1 0.018 0.012 0.022 -0.004 0.002 0.003
";
fn request() -> Value {
    let source = ExplicitStructure::read_with_fixed_adp_v1(CIF).unwrap();
    let x = (0..60)
        .map(|i| (15.0 + f64::from(i) * 0.1).to_string())
        .collect::<Vec<_>>();
    json!({"action":"fit-structure-fixed-adp-v1","request":{
        "version":1,"cif":CIF,"source_sha256":source.source_sha256(),"operation_sha256":source.operation_sha256(),
        "x_deg":x,"intensity":vec!["20";60],"sigma":vec!["1";60],"fixed_background":vec!["1";60],
        "held_out":(0..60).map(|i|(20..=24).contains(&i)).collect::<Vec<_>>(),
        "geometry":{"wavelength_a":"1.54","gaussian_fwhm_deg":"0.31","lorentzian_fwhm_deg":"0.06"},
        "reflections":[{"hkl":[1,0,0],"lorentz_polarization":"1"},{"hkl":[-1,0,0],"lorentz_polarization":"1"}],
        "parameters":[{"kind":"coordinate","site":0,"direction":0,"bounds":["-0.05","0.05"]}]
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
    serde_json::from_str(text.lines().find_map(|s| s.strip_prefix('R')).unwrap()).unwrap()
}
fn refused(q: &Value, code: &str) {
    let (ok, text) = run(q);
    assert!(
        !ok && text.contains(code) && !text.lines().any(|s| s.starts_with('R')),
        "{text}"
    );
}
#[test]
fn explicit_fixed_tensor_model_marks_reports_but_phase_only_motion_is_not_identified() {
    let q = request();
    let r = accepted(&q);
    assert_eq!(r, accepted(&q));
    assert_eq!(r["method"], "fixed-profile-structure-fit-adp-v1");
    assert_eq!(r["fixed_anisotropic_count"], 1);
    assert_eq!(r["source_sha256"], q["request"]["source_sha256"]);
    assert_eq!(r["operation_sha256"], q["request"]["operation_sha256"]);
    assert_eq!(r["result"]["status"], "not-separated");
    assert_eq!(r["result"]["offsets"], Value::Null);
    assert!(r.get("cif").is_none());
    let mut other = q.clone();
    other["request"]["intensity"][21] = json!("20.000000000000004");
    let changed = accepted(&other);
    assert_ne!(changed["request_sha256"], r["request_sha256"]);
    assert_eq!(changed["result"]["train_chi2"], r["result"]["train_chi2"]);
}
#[test]
fn strict_iso_reader_and_requested_scalar_override_never_consume_a_fixed_tensor() {
    let mut q = request();
    q["action"] = json!("fit-structure-v1");
    refused(&q, "XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED");
    q["action"] = json!("fit-structure-fixed-adp-v1");
    q["request"]["parameters"] =
        json!([{"kind":"isotropic-displacement","site":0,"occupant":0,"bounds":["-0.1","0.1"]}]);
    refused(&q, "XRD_STRUCTURE_ADP_FIXED");
    q["request"]["source_sha256"] = json!("changed");
    refused(&q, "XRD_STRUCTURE_STALE");
}

fn catalog_bound_request() -> Value {
    let source = ExplicitStructure::read_with_fixed_adp_v1(CIF).unwrap();
    let catalog = source
        .reflection_catalog_v1(
            source.source_sha256(),
            source.operation_sha256(),
            14.9,
            21.13,
            1.54,
        )
        .unwrap();
    assert!(catalog.reflections.len() > 2);
    let mut q = request();
    q["request"]["reflections"] = json!(
        catalog
            .reflections
            .iter()
            .map(|r| json!({
                "hkl":r.hkl,"lorentz_polarization":"1"
            }))
            .collect::<Vec<_>>()
    );
    json!({"action":"fit-structure-fixed-adp-catalog-v1","request":{
        "fit":q["request"],
        "catalog":{"min_two_theta_deg":"14.9","max_two_theta_deg":"21.13","catalog_sha256":catalog.sha256}
    }})
}

#[test]
fn bound_fit_requires_every_signed_catalog_center_in_order() {
    let q = catalog_bound_request();
    let report = accepted(&q);
    assert_eq!(
        report["method"],
        "fixed-profile-structure-fit-adp-catalog-v1"
    );
    assert_eq!(
        report["catalog_sha256"],
        q["request"]["catalog"]["catalog_sha256"]
    );
    assert_eq!(report["fixed_anisotropic_count"], 1);
    assert_eq!(report["result"]["offsets"], Value::Null);
    let unbound = json!({"action":"fit-structure-fixed-adp-v1","request":q["request"]["fit"]});
    let separate = accepted(&unbound);
    assert!(separate.get("catalog_sha256").is_none());
    assert_ne!(separate["request_sha256"], report["request_sha256"]);
    let mut changed = q.clone();
    changed["request"]["fit"]["reflections"]
        .as_array_mut()
        .unwrap()
        .pop();
    refused(&changed, "XRD_STRUCTURE_CATALOG_HKL_MISMATCH");
    changed = q.clone();
    changed["request"]["fit"]["reflections"]
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    refused(&changed, "XRD_STRUCTURE_CATALOG_HKL_MISMATCH");
    changed = q.clone();
    changed["request"]["catalog"]["catalog_sha256"] = json!("0".repeat(64));
    refused(&changed, "XRD_STRUCTURE_CATALOG_STALE");
    changed = q;
    changed["request"]["catalog"]["min_two_theta_deg"] = json!("16");
    refused(&changed, "XRD_STRUCTURE_CATALOG_SCAN_SUPPORT");
}
