//! Fit-bound export is a new scalar-only worker action, not an edit RPC.
use apio_xrd::{
    WorkerRequest,
    structure_input::{
        ExplicitStructure, FixedProfileGeometry, FixedProfileRequest, OccupantEdit,
        SignedReflection, SiteEdit,
    },
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::{Command, Stdio};

const CIF: &str = "data_test
_cell_length_a 7.6
_cell_length_b 6.8
_cell_length_c 8.2
_cell_angle_alpha 90
_cell_angle_beta 93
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
_atom_site_occupancy
_atom_site_B_iso_or_equiv
C1 C 0.125 0.245 0.315 0.55 0.8
O1 O 0.125 0.245 0.315 0.45 0.5
Si1 Si 0.4 0.521 0.667 1 0.9
";

fn fixture() -> Value {
    let cif = CIF.replace('\n', "\r\n");
    let s = ExplicitStructure::read(&cif).unwrap();
    let x: Vec<_> = (0..451).map(|i| 14. + 0.16 * f64::from(i)).collect();
    let reflections: Vec<_> = [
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
    .into_iter()
    .map(|hkl| SignedReflection {
        hkl,
        lorentz_polarization: 1.,
    })
    .collect();
    let edit = SiteEdit {
        site: 0,
        offsets: Some(vec![0.012, 0., 0.]),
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
    };
    let f = s
        .evaluate_profile(FixedProfileRequest {
            source_sha256: s.source_sha256(),
            operation_sha256: s.operation_sha256(),
            edits: &[edit],
            two_theta_deg: &x,
            geometry: FixedProfileGeometry {
                wavelength_a: 1.540593,
                gaussian_fwhm_deg: 0.31,
                lorentzian_fwhm_deg: 0.06,
            },
            signed_reflections: &reflections,
        })
        .unwrap();
    json!({
        "version":1,"cif":cif,"source_sha256":s.source_sha256(),"operation_sha256":s.operation_sha256(),
        "x_deg":x.iter().map(f64::to_string).collect::<Vec<_>>(),
        "intensity":f.iter().enumerate().map(|(i,f)|(55.+1.42*f+0.012*(i as f64*1.618).sin()).to_string()).collect::<Vec<_>>(),
        "sigma":vec!["0.4";x.len()],"fixed_background":vec!["55";x.len()],
        "held_out":x.iter().map(|v|(25.1..=28.6).contains(v)||(44.9..=48.2).contains(v)).collect::<Vec<_>>(),
        "geometry":{"wavelength_a":"1.540593","gaussian_fwhm_deg":"0.31","lorentzian_fwhm_deg":"0.06"},
        "reflections":reflections.iter().map(|r|json!({"hkl":r.hkl,"lorentz_polarization":"1"})).collect::<Vec<_>>(),
        "parameters":[
            {"kind":"occupancy-contrast","site":0,"from":0,"to":1,"bounds":["-0.1","0.2"]},
            {"kind":"coordinate","site":0,"direction":0,"bounds":["-0.01","0.025"]},
        ]
    })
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
    let result = p.wait_with_output().unwrap();
    (
        result.status.success(),
        String::from_utf8(result.stdout).unwrap(),
    )
}
fn accepted(q: &Value) -> Value {
    let (ok, text) = run(q);
    assert!(ok, "{text}");
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("Pfit"));
    let v = serde_json::from_str(lines.next().unwrap().strip_prefix('R').unwrap()).unwrap();
    assert!(lines.next().is_none());
    v
}
fn refused(q: &Value, error: &str, before_fit: bool) {
    let (ok, text) = run(q);
    assert!(
        !ok && text.lines().any(|s| s.strip_prefix('E').is_some_and(
            |msg| msg == error || (error == "unknown field" && msg.starts_with(error))
        )) && !text.lines().any(|s| s.starts_with('R'))
            && !text.contains("data_test")
            && (!before_fit || !text.contains("Pfit")),
        "{text}"
    );
}
fn bound(fit: Value) -> (Value, Value) {
    let report = accepted(&json!({"action":"fit-structure-v1","request":fit}));
    let q = json!({"action":"export-structure-fit-cif-v1","request":{
        "version":1,"fit":fit,"fit_request_sha256":report["request_sha256"],
    }});
    (q, report)
}

#[test]
fn replays_scalar_solver_and_applies_estimated_offsets_in_typed_order() {
    let mut fit = fixture();
    for reverse in [false, true] {
        if reverse {
            fit["parameters"].as_array_mut().unwrap().reverse();
        }
        let (q, report) = bound(fit.clone());
        assert_eq!(report["result"]["status"], "supported-local", "{report}");
        assert_eq!(report["result"]["sensitivity_stable"], true);
        let offsets = &report["result"]["offsets"];
        let transfer = offsets[usize::from(reverse)].as_f64().unwrap();
        let dx = offsets[usize::from(!reverse)].as_f64().unwrap();
        assert!((transfer - 0.08).abs() < 2e-3 && (dx - 0.012).abs() < 2e-4);
        let out = accepted(&q);
        assert_eq!(out["version"], 1);
        assert_eq!(out["method"], "fixed-profile-structure-fit-cif-v1");
        assert_eq!(out["fit"], report);
        let text = out["cif"].as_str().unwrap();
        assert_eq!(out["output_sha256"], format!("{:x}", Sha256::digest(text)));
        assert_ne!(out["output_sha256"], report["source_sha256"]);
        assert!(text.ends_with("Si1 Si 0.4 0.521 0.667 1 0.9\r\n"));
        let opened = ExplicitStructure::read(text).unwrap();
        assert_eq!(opened.operation_sha256(), report["operation_sha256"]);
        let site = &opened.structure().sites[0];
        assert!((site.position[0] - (0.125 + dx)).abs() < 1e-14);
        assert_eq!(&site.position[1..], &[0.245, 0.315]);
        assert!((site.occupants[0].occupancy - (0.55 - transfer)).abs() < 1e-14);
        assert!((site.occupants[1].occupancy - (0.45 + transfer)).abs() < 1e-14);
        let typed: WorkerRequest = serde_json::from_value(q).unwrap();
        assert_eq!(accepted(&serde_json::to_value(typed).unwrap()), out);
    }
}

#[test]
fn stale_source_operations_or_any_fit_identity_change_refused_before_solve() {
    let (q, _) = bound(fixture());
    for name in ["source_sha256", "operation_sha256"] {
        let mut changed = q.clone();
        changed["request"]["fit"][name] = json!("0".repeat(64));
        refused(&changed, "XRD_STRUCTURE_STALE", true);
    }
    let mut changed = q.clone();
    changed["request"]["fit"]["cif"] = json!(CIF);
    refused(&changed, "XRD_STRUCTURE_STALE", true);
    let mut changed = q.clone();
    changed["request"]["fit_request_sha256"] = json!("0".repeat(64));
    refused(&changed, "XRD_STRUCTURE_FIT_STALE", true);
    let mut changed = q.clone();
    changed["request"]["fit"]["parameters"]
        .as_array_mut()
        .unwrap()
        .reverse();
    refused(&changed, "XRD_STRUCTURE_FIT_STALE", true);
    let mut changed = q.clone();
    assert_eq!(changed["request"]["fit"]["held_out"][75], true);
    changed["request"]["fit"]["intensity"][75] = json!("1000");
    refused(&changed, "XRD_STRUCTURE_FIT_STALE", true);
    // Same typed bytes, but a hash from another method must not authorize
    // scalar export. Actual fixed ADP requests also require a tensor loop.
    let WorkerRequest::FitStructureV1 { request } =
        serde_json::from_value(json!({"action":"fit-structure-v1","request":q["request"]["fit"]}))
            .unwrap()
    else {
        unreachable!()
    };
    let digest = |domain: &[u8]| {
        let mut h = Sha256::new_with_prefix(domain);
        h.update(serde_json::to_vec(&request).unwrap());
        format!("{:x}", h.finalize())
    };
    assert_eq!(
        digest(b"APIO-STRUCTURE-FIT-REQUEST-1\0"),
        q["request"]["fit_request_sha256"]
    );
    let mut changed = q.clone();
    changed["request"]["fit_request_sha256"] =
        json!(digest(b"APIO-STRUCTURE-FIXED-ADP-FIT-REQUEST-1\0"));
    refused(&changed, "XRD_STRUCTURE_FIT_STALE", true);
}

#[test]
fn no_estimate_no_copy_even_with_an_authentic_digest() {
    let mut uninformative = fixture();
    uninformative["intensity"] = uninformative["fixed_background"].clone();
    let mut clipped = fixture();
    clipped["parameters"][1]["bounds"][1] = json!("0.006");
    for (fit, status) in [(uninformative, "not-separated"), (clipped, "active-bound")] {
        let (q, report) = bound(fit);
        assert_eq!(report["result"]["status"], status, "{report}");
        assert!(report["result"]["offsets"].is_null());
        refused(&q, "XRD_STRUCTURE_EXPORT_UNSUPPORTED_FIT", false);
    }
}

#[test]
fn supported_fit_never_drops_a_second_site_or_a_b_offset_to_force_a_copy() {
    // The pair of scatterers depends on relative displacement. The same
    // pattern fits with Si moving the other way, but now touches two sites.
    let mut two = fixture();
    two["parameters"][1]["site"] = json!(1);
    two["parameters"][1]["bounds"] = json!(["-0.025", "0.01"]);
    let mut thermal = fixture();
    thermal["parameters"].as_array_mut().unwrap().push(json!({
        "kind":"isotropic-displacement","site":0,"occupant":0,"bounds":["-0.4","1.5"]
    }));
    for fit in [two, thermal] {
        let (q, report) = bound(fit);
        assert_eq!(report["result"]["status"], "supported-local", "{report}");
        refused(&q, "XRD_STRUCTURE_EXPORT_UNSUPPORTED", false);
    }
}

#[test]
fn disallows_transferred_results_paths_unreviewed_metadata_and_tensors() {
    let (q, report) = bound(fixture());
    let mut changed = q.clone();
    changed["request"]["version"] = json!(2);
    refused(&changed, "XRD_STRUCTURE_EXPORT_VERSION", true);
    for field in [
        "path",
        "output_path",
        "offsets",
        "edits",
        "result",
        "catalog",
        "status",
    ] {
        let mut changed = q.clone();
        changed["request"][field] = report["result"].clone();
        refused(&changed, "unknown field", true);
        let mut changed = q.clone();
        changed["request"]["fit"][field] = json!("unreviewed");
        refused(&changed, "unknown field", true);
    }
    let mut changed = q.clone();
    changed["request"]["fit"]["cif"] = json!(format!("{CIF}_atom_site_aniso_label O1\n"));
    refused(&changed, "XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED", true);
    let mut fit = fixture();
    let text = format!("{CIF}_chemical_formula_sum 'C O Si'\n");
    fit["source_sha256"] = json!(format!("{:x}", Sha256::digest(&text)));
    fit["cif"] = json!(text);
    let (q, report) = bound(fit);
    assert_eq!(report["result"]["status"], "supported-local");
    refused(&q, "XRD_STRUCTURE_EXPORT_UNSUPPORTED", false);
}
