//! Synthetic, single-block P 21/c. No files, network or real sample metadata.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::{Command, Stdio};

const CIF: &str = "data_VESTA_demo
_chemical_name_common 'not an op: x+1/2t, y, z'
_cell_length_a 7
_cell_length_b 8
_cell_length_c 9
_cell_angle_alpha 90
_cell_angle_beta 95
_cell_angle_gamma 90
_space_group_name_H-M_alt 'P 1 21/c 1'
_space_group_IT_number 14
loop_
_space_group_symop_operation_xyz
  'x, y, z'
  '-x, -y, -z'
# x+1/2t, y, z
  '-x, y+1/2t, -z+1/2t'
  'x, -y+1/2t, z+1/2t'  # 1/2t
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_occupancy
_atom_site_B_iso_or_equiv
C1 C .123 .277 .39 1 0.4
loop_
_other_note
'x+1/2t, y, z'";
const ACTION: &str = "preview-vesta-operations-v1";
const INSPECT: &str = "inspect-structure-v1";

fn send(action: &str, request: Value) -> (bool, String) {
    let mut worker = Command::new(env!("CARGO_BIN_EXE_apio-xrd"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input = json!({"action":action,"request":request});
    worker
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&input).unwrap())
        .unwrap();
    let out = worker.wait_with_output().unwrap();
    (out.status.success(), String::from_utf8(out.stdout).unwrap())
}

fn run(action: &str, cif: &str) -> Value {
    let (ok, frame) = send(action, json!({"version":1,"cif":cif}));
    assert!(ok, "{frame}");
    serde_json::from_str(frame.strip_prefix('R').unwrap()).unwrap()
}

fn rejected(action: &str, cif: &str, code: &str) {
    let (ok, frame) = send(action, json!({"version":1,"cif":cif}));
    assert!(
        !ok && frame.starts_with('E') && frame.contains(code),
        "{frame}"
    );
}

#[test]
fn preview_preserves_crlf_unicode_comments_other_fields_and_missing_final_newline() {
    let source = CIF
        .replace("not an op", "не операция")
        .replace('\n', "\r\n");
    let expected = source
        .replace("'-x, y+1/2t, -z+1/2t'", "'-x, y+1/2, -z+1/2'")
        .replace("'x, -y+1/2t, z+1/2t'", "'x, -y+1/2, z+1/2'");
    rejected(INSPECT, &source, "XRD_STRUCTURE_CIF");
    let preview = run(ACTION, &source);
    assert_eq!(preview["version"], 1);
    assert_eq!(preview["method"], "vesta-half-translation-v1");
    assert_eq!(preview["normalized_cif"], expected);
    assert_eq!(
        preview["source_sha256"],
        format!("{:x}", Sha256::digest(&source))
    );
    assert_eq!(
        preview["normalized_sha256"],
        format!("{:x}", Sha256::digest(&expected))
    );
    assert_ne!(preview["source_sha256"], preview["normalized_sha256"]);
    assert_eq!(preview["operation_count"], 4);
    assert_eq!(preview["replacement_count"], 4);
    assert_eq!(
        preview["changes"],
        json!([
            {"line":16,"operation_index":2,"source":"-x, y+1/2t, -z+1/2t","target":"-x, y+1/2, -z+1/2","replacements":2},
            {"line":17,"operation_index":3,"source":"x, -y+1/2t, z+1/2t","target":"x, -y+1/2, z+1/2","replacements":2}
        ])
    );
    let checked = run(INSPECT, &expected);
    assert_eq!(preview["normalized_sha256"], checked["source_sha256"]);
    assert_eq!(preview["operation_sha256"], checked["operation_sha256"]);
    // Independently computed from Gemmi 0.7.5's P 1 21/c 1 reference operations,
    // serialized using APIO's canonical, order-independent rotation/translation keys.
    assert_eq!(
        preview["operation_sha256"],
        "6307658604c360d6f2c7f5c2379571d2e834c8f37564427811d2e718649e2447"
    );
    assert_eq!(preview["operation_tag"], checked["operation_tag"]);
    assert_eq!(checked["declared_names"]["number"], 14);
    assert_eq!(checked["cell"]["angles_deg"], json!([90., 95., 90.]));
    rejected(INSPECT, &source, "XRD_STRUCTURE_CIF");
    rejected(ACTION, &expected, "XRD_VESTA_PATTERN_REQUIRED");
}

#[test]
fn mixed_line_endings_and_already_valid_half_shifts_are_preserved() {
    let source = CIF
        .replace("y+1/2t", "y+1/2")
        .replace("  '-x, y+", "\r\n\t'-x, y+");
    let preview = run(ACTION, &source);
    assert_eq!(preview["replacement_count"], 2);
    assert_eq!(preview["normalized_cif"], source.replace("z+1/2t", "z+1/2"));
    for row in preview["changes"].as_array().unwrap() {
        assert_eq!(row["replacements"], 1);
    }
}

#[test]
fn refuses_other_tokens_contexts_and_unproven_origins() {
    for input in [
        CIF.replace("data_VESTA_demo", "data_demo"),
        CIF.replace("1/2t", "11/2t"),
        CIF.replace("1/2t", "1/2tt"),
        CIF.replace("1/2t", "1/2t,x"),
        CIF.replace("y+1/2t", "x+1/2t"),
        CIF.replace("z+1/2t", "z+1/2t/2"),
        CIF.replace("+1/2t", "-1/2t"),
        CIF.replace("1/2t", "1/2T"),
        CIF.replace("1/2t", "1/2t+1/3"),
        CIF.replace("1/2t", "1/3t"),
        CIF.replace("1/2t", "1/2"),
        CIF.replace("'-x, y+1/2t, -z+1/2t'", "\"-x, y+1/2t, -z+1/2t\""),
        CIF.replace(
            "_space_group_symop_operation_xyz",
            "_symmetry_equiv_pos_as_xyz",
        ),
        CIF.replace(
            "_space_group_symop_operation_xyz",
            "_space_group_symop_id\n_space_group_symop_operation_xyz",
        ),
        CIF.replace(
            "loop_\n_space_group_symop_operation_xyz",
            "_space_group_symop_operation_xyz",
        ),
        CIF.replace(
            "loop_\n_space_group_symop_operation_xyz",
            "_notes\n;\nloop_\n_space_group_symop_operation_xyz",
        ),
        format!("#\\#CIF_2.0\n{CIF}"),
    ] {
        rejected(ACTION, &input, "XRD_VESTA_");
    }
}

#[test]
fn checks_whole_copy_with_the_strict_reader_including_group_and_metric() {
    rejected(
        ACTION,
        &CIF.replace("  'x, -y+1/2t, z+1/2t'  # 1/2t\n", ""),
        "do not form a group",
    );
    rejected(
        ACTION,
        &CIF.replace("alpha 90", "alpha 75"),
        "cell does not have the symmetry",
    );
    rejected(
        ACTION,
        &CIF.replace("  'x, y, z'", "  'x, y, z'\n  'x, y, z'"),
        "duplicate-operation",
    );
    rejected(
        ACTION,
        &CIF.replace("_other_note", "_atom_site_aniso_U_11"),
        "XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED",
    );
    rejected(
        ACTION,
        &format!("{CIF}\ndata_other\n"),
        "XRD_STRUCTURE_SINGLE_BLOCK_REQUIRED",
    );
}

#[test]
fn bounded_and_explicit_versioned_requests_only() {
    rejected(
        ACTION,
        &format!("{CIF}\n#{}", "X".repeat(131072)),
        "XRD_STRUCTURE_INPUT_LIMIT",
    );
    rejected(
        ACTION,
        &CIF.replace("  'x, y, z'", &"  'x, y, z'\n".repeat(193)),
        "XRD_VESTA_OPERATION_LIMIT",
    );
    for request in [
        json!({"version":2,"cif":CIF}),
        json!({"version":1,"cif":CIF,"apply":true}),
        json!({"version":1,"path":"anything.cif"}),
    ] {
        assert!(!send(ACTION, request).0);
    }
    assert!(!send(INSPECT, json!({"version":1,"cif":CIF,"normalize":true})).0);
}
