//! Verify the real preview and opt-in fit; prevent implicit LP/material inference.
use apio_xrd::structure_input::ExplicitStructure;
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

const CIF: &str = r#"data_lp_fixture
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
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
C1 0 0 0
loop_
_atom_site_aniso_label
_atom_site_aniso_U_11
_atom_site_aniso_U_22
_atom_site_aniso_U_33
_atom_site_aniso_U_12
_atom_site_aniso_U_13
_atom_site_aniso_U_23
C1 .02 .03 .04 0 0 0
"#;

fn input() -> Value {
    let source = ExplicitStructure::read_with_fixed_adp_v1(CIF).unwrap();
    let catalog = source
        .reflection_catalog_v1(
            source.source_sha256(),
            source.operation_sha256(),
            50.,
            130.,
            1.,
        )
        .unwrap();
    json!({"action":"preview-structure-fixed-adp-bb-area-lp-v1","request":{
        "version":1,"cif":CIF,"source_sha256":source.source_sha256(),"operation_sha256":source.operation_sha256(),
        "catalog":{"min_two_theta_deg":"50","max_two_theta_deg":"130","catalog_sha256":catalog.sha256},
        "geometry":{"wavelength_a":"1","gaussian_fwhm_deg":"0","lorentzian_fwhm_deg":".35"},
        "x_deg":["55","59","61","72","95","118","123"],
        "held_out":[false,false,true,false,false,true,false],
        "quadrature":"contiguous-trapezoid-deg-v1",
        "lp":{"model":"bb-area-unpolarized-4fp-v1","origin":{"kind":"synthetic","fixture_sha256":"a".repeat(64)}}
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
    let out = p.wait_with_output().unwrap();
    (out.status.success(), String::from_utf8(out.stdout).unwrap())
}

fn accept(q: &Value) -> Value {
    let (ok, text) = run(q);
    assert!(ok, "{text}");
    serde_json::from_str(text.strip_prefix('R').unwrap()).unwrap()
}

fn close(v: &Value, expected: f64) {
    assert!(
        (v.as_f64().unwrap() - expected).abs() < 3e-12,
        "{v} != {expected}"
    );
}

#[test]
fn frozen_cubic_control_reports_integrated_not_pointwise_lp() {
    let q = input();
    let r = accept(&q);
    assert_eq!(r, accept(&q));
    assert_eq!(r["support_status"], "finite-only");
    assert_eq!(r["origin"], q["request"]["lp"]["origin"]);
    assert_eq!(r["signed_center_count"], 26);
    assert_eq!(r["fixed_anisotropic_count"], 1);
    assert_eq!(r["scientific_validation"], "not-evaluated");
    close(&r["lp_span"][0], 2. * 2_f64.sqrt());
    close(&r["lp_span"][1], 10. / 3_f64.sqrt());
    // Direct finite Cauchy sums, whole-grid trapezoid weights before split.
    assert_eq!(r["train"]["worst_hkl"], json!([-1, -1, -1]));
    assert_eq!(r["held_out"]["worst_hkl"], json!([-1, -1, 0]));
    close(&r["train"]["worst_lp_factor"], 10. / 3.);
    close(&r["held_out"]["worst_lp_factor"], 2. * 2_f64.sqrt());
    close(&r["train"]["maximum"], 0.07555918914438571);
    close(&r["held_out"]["maximum"], 0.3900692561324969);
    close(&r["held_out"]["worst_kernel_mass"], 0.001425195961734062);
    for k in [
        "cif",
        "x_deg",
        "corrected_intensities",
        "offsets",
        "result",
        "reflections",
    ] {
        assert!(r.get(k).is_none());
    }
}

#[test]
fn request_identity_pins_exact_width_grid_split_and_origin_but_not_table() {
    let q = input();
    let r = accept(&q);
    for (field, val) in [
        (
            "/request/geometry/lorentzian_fwhm_deg",
            json!("0.35000000000000003"),
        ),
        ("/request/x_deg/1", json!("59.00000000000001")),
        ("/request/held_out/3", json!(true)),
        ("/request/lp/origin/fixture_sha256", json!("b".repeat(64))),
    ] {
        let mut modified = q.clone();
        *modified.pointer_mut(field).unwrap() = val;
        let new = accept(&modified);
        assert_ne!(new["input_sha256"], r["input_sha256"]);
        assert_ne!(new["preview_sha256"], r["preview_sha256"]);
        assert_eq!(new["table_sha256"], r["table_sha256"]);
    }
}

#[test]
fn never_falls_through_to_measured_manual_correction_or_stale_catalog() {
    let mut measured = input();
    measured["request"]["lp"]["origin"]["kind"] = json!("measured");
    let mut manual = input();
    manual["request"]["reflections"] = json!([]);
    let mut multiline = input();
    multiline["request"]["geometry"]["radiation_lines"] = json!([1., 1.01]);
    let mut stale = input();
    stale["request"]["catalog"]["max_two_theta_deg"] = json!("130.00000000000003");
    let mut edge = input();
    edge["request"]["x_deg"][0] = json!("50");
    let mut invalid_holdout = input();
    invalid_holdout["request"]["held_out"][6] = json!(true);
    for (q, expected) in [
        (measured, "unknown variant"),
        (manual, "unknown field"),
        (multiline, "unknown field"),
        (stale, "XRD_LP_PREVIEW_STALE"),
        (edge, "XRD_LP_PREVIEW_GRID"),
        (invalid_holdout, "XRD_LP_PREVIEW_GRID"),
    ] {
        let (ok, text) = run(&q);
        assert!(
            !ok && text.contains(expected) && !text.lines().any(|l| l.starts_with(['P', 'R'])),
            "{text}"
        );
    }
}

// Synthetic 3-shell fit. Reuse the read-only request schema and real preview;
// neither reflections nor LP coefficients may be supplied by the fit caller.
fn bound_input() -> Value {
    let cif = CIF.replace(
        "C1 0 0 0",
        "_atom_site_B_iso_or_equiv\nC1 .123 .25 .33 ?\nO1 .39 .63 .74 .65",
    );
    let model = ExplicitStructure::read_with_fixed_adp_v1(&cif).unwrap();
    let catalog = model
        .reflection_catalog_v1(
            model.source_sha256(),
            model.operation_sha256(),
            50.,
            130.,
            1.,
        )
        .unwrap();
    let mut q = input();
    let p = &mut q["request"];
    p["cif"] = json!(cif);
    p["source_sha256"] = json!(model.source_sha256());
    p["operation_sha256"] = json!(model.operation_sha256());
    p["catalog"]["catalog_sha256"] = json!(catalog.sha256);
    let x = [60_f64, 90., 120.]
        .into_iter()
        .flat_map(|t| {
            [
                -0.8, -0.4, -0.2, -0.12, -0.06, 0., 0.06, 0.12, 0.2, 0.4, 0.8,
            ]
            .map(|dx| (t + dx).to_string())
        })
        .collect::<Vec<_>>();
    p["x_deg"] = json!(x);
    p["held_out"] = json!(
        (0..x.len())
            .map(|i| matches!(i, 4 | 14 | 26))
            .collect::<Vec<_>>()
    );
    let preview = accept(&q);
    // Independent Python/NumPy, IT92 C/O, direct complex factors for all 26
    // signed HKLs, analytic shell LP = 10/sqrt(3), 2*sqrt(2), 10/3.
    // Cauchy HWHM 0.175°, planted dx=.022, scale 2.35; additive N(0,.1)
    // from default_rng(5508). Rounded to 9 places before SciPy optimization.
    let y = [
        42.258991244,
        96.033174762,
        223.396284784,
        338.560382535,
        438.822897074,
        488.006591329,
        438.791603916,
        338.773671892,
        223.36940385,
        95.907590604,
        42.429670495,
        33.512594771,
        64.56836396,
        138.776856767,
        205.486137595,
        263.926023082,
        292.562811192,
        263.869643868,
        205.611474941,
        138.835006602,
        64.695867294,
        33.410769988,
        25.661384232,
        37.512022654,
        65.344438663,
        90.680733125,
        112.563159127,
        123.129970631,
        112.274951082,
        90.458786689,
        65.354940317,
        37.352641122,
        25.583787686,
    ]
    .map(|v: f64| v.to_string());
    json!({"action":"fit-structure-fixed-adp-bb-area-lp-v1","request":{
        "preview":q["request"], "preview_sha256":preview["preview_sha256"],
        "fit_data":{"intensity":&y[..],"fixed_background":vec!["21";x.len()],"sigma":vec![".1";x.len()],
        "parameters":[{"kind":"coordinate","site":0,"direction":0,"bounds":["-.05",".05"]}]}
    }})
}

fn bound_result(q: &Value) -> Value {
    let (ok, text) = run(q);
    let lines: Vec<_> = text.lines().collect();
    assert!(ok && lines.len() == 2 && lines[0] == "Pfit", "{text}");
    serde_json::from_str(lines[1].strip_prefix('R').unwrap()).unwrap()
}

fn reject_before_fit(q: &Value, expected: &str) {
    let (ok, text) = run(q);
    assert!(
        !ok && text.contains(expected) && !text.lines().any(|l| l.starts_with(['P', 'R'])),
        "{text}"
    );
}

#[test]
fn bound_fit_regenerates_nonunit_lp_and_preserves_catalog_result_identity() {
    use sha2::{Digest, Sha256};
    let q = bound_input();
    let r = bound_result(&q);
    assert_eq!(r, bound_result(&q));
    assert_eq!(r["version"], 1);
    assert_eq!(r["method"], "synthetic-fixed-adp-bb-area-lp-fit-v1");
    assert_eq!(
        r["preview"],
        accept(
            &json!({"action":"preview-structure-fixed-adp-bb-area-lp-v1","request":q["request"]["preview"]})
        )
    );
    let fit = &r["fit"];
    assert_eq!(fit["method"], "fixed-profile-structure-fit-adp-catalog-v1");
    for key in [
        "source_sha256",
        "operation_sha256",
        "catalog_sha256",
        "fixed_anisotropic_count",
    ] {
        assert_eq!(fit[key], r["preview"][key]);
    }
    let mut digest = Sha256::new_with_prefix(b"APIO-SYNTHETIC-BB-AREA-LP-FIT-1\0");
    for s in [&r["preview"]["preview_sha256"], &fit["request_sha256"]] {
        assert_eq!(s.as_str().unwrap().len(), 64);
        digest.update(s.as_str().unwrap().as_bytes());
    }
    assert_eq!(r["request_sha256"], format!("{:x}", digest.finalize()));
    let result = &fit["result"];
    assert_eq!(result["status"], "supported-local");
    assert_eq!(result["projected_rank"], 1);
    assert_eq!(result["training_points"], 30);
    assert_eq!(result["held_out_points"], 3);
    for (v, want, tol) in [
        (&result["offsets"][0], 0.021958026281, 1e-7),
        (&result["scale"], 2.35056192191, 1e-6),
        (&result["train_chi2"], 21.10310537366, 1e-7),
        (&result["holdout_chi2"], 5.21974252347, 1e-5),
    ] {
        assert!((v.as_f64().unwrap() - want).abs() < tol, "{v} vs {want}");
    }
    assert!(r.get("reflections").is_none());
}

#[test]
fn bound_fit_refuses_stale_preview_and_input_override_before_progress() {
    let q = bound_input();
    for (path, value, code) in [
        (
            "/request/preview_sha256",
            json!("0".repeat(64)),
            "XRD_LP_FIT_STALE",
        ),
        (
            "/request/preview/geometry/lorentzian_fwhm_deg",
            json!("0.35000000000000003"),
            "XRD_LP_FIT_STALE",
        ),
        (
            "/request/preview/lp/origin/fixture_sha256",
            json!("c".repeat(64)),
            "XRD_LP_FIT_STALE",
        ),
        (
            "/request/preview/held_out/5",
            json!(true),
            "XRD_LP_FIT_STALE",
        ),
        (
            "/request/preview/catalog/catalog_sha256",
            json!("a".repeat(64)),
            "XRD_LP_PREVIEW_STALE",
        ),
        (
            "/request/preview/lp/origin/kind",
            json!("measured"),
            "unknown variant",
        ),
    ] {
        let mut bad = q.clone();
        *bad.pointer_mut(path).unwrap() = value;
        reject_before_fit(&bad, code);
    }
    for field in ["intensity", "sigma", "fixed_background", "parameters"] {
        let mut bad = q.clone();
        bad["request"]["fit_data"][field]
            .as_array_mut()
            .unwrap()
            .pop();
        reject_before_fit(&bad, "XRD_LP_FIT_SHAPE");
    }
    for path in [
        "/request",
        "/request/preview",
        "/request/fit_data",
        "/request/preview/lp",
    ] {
        for field in [
            "reflections",
            "hkl",
            "lorentz_polarization",
            "radiation_lines",
        ] {
            let mut bad = q.clone();
            bad.pointer_mut(path).unwrap()[field] = json!([]);
            reject_before_fit(&bad, "unknown field");
        }
    }
}

#[test]
fn bound_fit_hash_separates_review_metadata_from_numeric_input() {
    let q = bound_input();
    let r = bound_result(&q);
    let mut edit = q.clone();
    edit["request"]["fit_data"]["intensity"][4] = json!("856.5");
    let changed = bound_result(&edit);
    assert_eq!(r["preview"], changed["preview"]);
    assert_ne!(r["request_sha256"], changed["request_sha256"]);
    assert_ne!(r["fit"]["request_sha256"], changed["fit"]["request_sha256"]);
    for key in ["train_chi2", "scale", "offsets"] {
        assert_eq!(r["fit"]["result"][key], changed["fit"]["result"][key]);
    }
    assert_ne!(
        r["fit"]["result"]["holdout_chi2"],
        changed["fit"]["result"]["holdout_chi2"]
    );
    edit = q;
    edit["request"]["preview"]["lp"]["origin"]["fixture_sha256"] = json!("d".repeat(64));
    let updated = accept(
        &json!({"action":"preview-structure-fixed-adp-bb-area-lp-v1","request":edit["request"]["preview"]}),
    );
    edit["request"]["preview_sha256"] = updated["preview_sha256"].clone();
    let fresh = bound_result(&edit);
    assert_ne!(r["request_sha256"], fresh["request_sha256"]);
    assert_eq!(
        r["preview"]["table_sha256"],
        fresh["preview"]["table_sha256"]
    );
    assert_eq!(r["fit"], fresh["fit"]);
}

// The analytic oracle above checks the physics independently. Here the exact
// v1 floating-point convention matters: replay the same signed rows through
// the pre-existing manual action and compare its entire report, not just Rwp.
#[test]
fn bound_fit_keeps_the_legacy_catalog_digest_for_identical_rows() {
    let q = bound_input();
    let p = &q["request"]["preview"];
    let model = ExplicitStructure::read_with_fixed_adp_v1(p["cif"].as_str().unwrap()).unwrap();
    let catalog = model
        .reflection_catalog_v1(
            model.source_sha256(),
            model.operation_sha256(),
            50.,
            130.,
            1.,
        )
        .unwrap();
    let rows = catalog
        .reflections
        .iter()
        .map(|r| {
            let t = r.two_theta_deg;
            let s = (0.5 * t).to_radians().sin();
            let c = (0.5 * (180. - t)).to_radians().sin();
            let area = (1. + t.to_radians().cos().powi(2)) / (s * s * c);
            json!({"hkl": r.hkl, "lorentz_polarization": area.to_string()})
        })
        .collect::<Vec<_>>();
    let mut fit = q["request"]["fit_data"].clone();
    for key in [
        "version",
        "cif",
        "source_sha256",
        "operation_sha256",
        "geometry",
        "x_deg",
        "held_out",
    ] {
        fit[key] = p[key].clone();
    }
    fit["reflections"] = Value::Array(rows);
    let manual = json!({"action":"fit-structure-fixed-adp-catalog-v1","request":{
        "catalog":p["catalog"],"fit":fit
    }});
    assert_eq!(bound_result(&q)["fit"], bound_result(&manual));
}

#[test]
fn one_shell_does_not_identify_a_coordinate_after_scale_projection() {
    let mut q = bound_input();
    let p = &mut q["request"]["preview"];
    let model = ExplicitStructure::read_with_fixed_adp_v1(p["cif"].as_str().unwrap()).unwrap();
    let catalog = model
        .reflection_catalog_v1(
            model.source_sha256(),
            model.operation_sha256(),
            59.,
            61.,
            1.,
        )
        .unwrap();
    p["catalog"] =
        json!({"min_two_theta_deg":"59","max_two_theta_deg":"61","catalog_sha256":catalog.sha256});
    p["x_deg"].as_array_mut().unwrap().truncate(11);
    p["held_out"].as_array_mut().unwrap().truncate(11);
    p["held_out"][6] = json!(true);
    let preview =
        accept(&json!({"action":"preview-structure-fixed-adp-bb-area-lp-v1","request":p}));
    assert_eq!(preview["signed_center_count"], 6);
    q["request"]["preview_sha256"] = preview["preview_sha256"].clone();
    for key in ["intensity", "fixed_background", "sigma"] {
        q["request"]["fit_data"][key]
            .as_array_mut()
            .unwrap()
            .truncate(11);
    }
    let r = bound_result(&q);
    assert_eq!(r["fit"]["result"]["status"], "not-separated");
    assert_eq!(r["fit"]["result"]["projected_rank"], 0);
    assert_eq!(r["fit"]["result"]["offsets"], Value::Null);
}
