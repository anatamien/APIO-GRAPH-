use apio_xrd::structure_input::ExplicitStructure;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const CIF: &str = "data_test
_cell_length_a 5
_cell_length_b 5
_cell_length_c 5
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
loop_
_space_group_symop_operation_xyz
'x,y,z'
loop_
_atom_site_label
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
C1 0 0 0
";
fn request(hi: &str) -> Value {
    let source = ExplicitStructure::read(CIF).unwrap();
    json!({"action":"summarize-structure-catalog-v1","request":{
        "version":1,"cif":CIF,"source_sha256":source.source_sha256(),"operation_sha256":source.operation_sha256(),
        "min_two_theta_deg":"0","max_two_theta_deg":hi,"wavelength_a":"1.54"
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
    serde_json::from_str(text.strip_prefix('R').unwrap()).unwrap()
}
#[test]
fn preview_is_small_read_only_and_tied_to_exact_bounds() {
    let q = request("19");
    let r = accepted(&q);
    assert_eq!(r, accepted(&q));
    assert_eq!(r["version"], 1);
    assert_eq!(r["signed_center_count"], 6);
    assert_eq!(r["max_two_theta_deg"], "19");
    assert_eq!(r["source_sha256"], q["request"]["source_sha256"]);
    assert_eq!(r["operation_sha256"], q["request"]["operation_sha256"]);
    assert_eq!(r["center_span_deg"][0], r["center_span_deg"][1]);
    assert!(r.get("cif").is_none() && r.get("reflections").is_none());
    let other = accepted(&request("19.000000000000004"));
    assert_eq!(other["signed_center_count"], 6);
    assert_ne!(other["catalog_sha256"], r["catalog_sha256"]);
    let empty = accepted(&request("10"));
    assert_eq!(empty["signed_center_count"], 0);
    assert_eq!(empty["center_span_deg"], Value::Null);
}
#[test]
fn preview_refuses_stale_and_edge_without_partial_frame() {
    let mut bad = request("19");
    bad["request"]["source_sha256"] = json!("changed");
    let angle = (1.54_f64 / 10.).asin().to_degrees() * 2.;
    for (q, code) in [
        (bad, "STALE"),
        (request(&angle.to_string()), "AMBIGUOUS_EDGE"),
    ] {
        let (ok, text) = run(&q);
        assert!(
            !ok && text.contains(code) && !text.starts_with('R'),
            "{text}"
        );
    }
}

const TENSOR: &str = "loop_
_atom_site_aniso_label
_atom_site_aniso_U_11
_atom_site_aniso_U_22
_atom_site_aniso_U_33
_atom_site_aniso_U_12
_atom_site_aniso_U_13
_atom_site_aniso_U_23
C1 0.02 0.02 0.03 0.0 0.0 0.0
";
#[test]
fn fixed_adp_catalog_pins_model_and_keeps_legacy_route_strict() {
    let source = format!("{CIF}{TENSOR}");
    let reviewed = ExplicitStructure::read_with_fixed_adp_v1(&source).unwrap();
    let mut q = request("19");
    q["request"]["cif"] = json!(source);
    q["request"]["source_sha256"] = json!(reviewed.source_sha256());
    q["request"]["operation_sha256"] = json!(reviewed.operation_sha256());
    let (ok, text) = run(&q);
    assert!(!ok && text.contains("XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED"));
    q["action"] = json!("summarize-structure-catalog-fixed-adp-v1");
    let r = accepted(&q);
    assert_eq!(r, accepted(&q));
    assert_eq!(r["method"], "signed-bragg-center-catalog-fixed-adp-v1");
    assert_eq!(r["fixed_anisotropic_count"], 1);
    assert_eq!(r["signed_center_count"], 6);
    assert!(r.get("cif").is_none() && r.get("reflections").is_none());
    q["request"]["max_two_theta_deg"] = json!("19.000000000000004");
    let nudged = accepted(&q);
    assert_eq!(nudged["center_span_deg"], r["center_span_deg"]);
    assert_ne!(nudged["catalog_sha256"], r["catalog_sha256"]);
    q["request"]["operation_sha256"] = json!("wrong");
    let (ok, text) = run(&q);
    assert!(!ok && text.contains("XRD_STRUCTURE_STALE"));
}

#[test]
fn fixed_adp_catalog_does_not_fall_back_to_isotropic() {
    let mut q = request("19");
    q["action"] = json!("summarize-structure-catalog-fixed-adp-v1");
    let (ok, text) = run(&q);
    assert!(!ok && text.contains("XRD_STRUCTURE_ADP_REQUIRED"));
}
