use apio_xrd::structure_input::ExplicitStructure;

fn cif(group: &str, body: &str) -> String {
    format!(
        "data_demo
_cell_length_a 5
_cell_length_b 5
_cell_length_c 5
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
{group}
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
C1 C 0.13792 0.21381 0.32774
{body}
"
    )
}

fn ops(text: &str) -> String {
    format!("loop_\n_space_group_symop_operation_xyz\n{text}\n")
}

#[test]
fn does_not_use_legacy_origin_heuristic_or_infer_implicit_p1() {
    let source = cif(
        "_space_group_name_H-M_alt 'F d -3 m:1'\n_space_group_IT_number 227",
        "",
    );
    let legacy =
        apio_xrd::crystal::Phase::read_text(std::path::Path::new("synthetic.cif"), &source, 1.3)
            .unwrap();
    assert!(
        legacy
            .diagnostics
            .iter()
            .any(|d| d.contains("F d -3 m:2 is read"))
    );
    for source in [
        source,
        cif("_space_group_name_H-M_alt 'P 1'", ""),
        cif("", ""),
    ] {
        assert!(
            ExplicitStructure::read(&source)
                .unwrap_err()
                .to_string()
                .contains("XRD_STRUCTURE_EXPLICIT_SYMMETRY_REQUIRED")
        );
    }
}

#[test]
fn accepts_single_authoritative_group_and_records_the_input_setting() {
    let a = cif(
        "_space_group_name_H-M_alt 'P -1'",
        &ops("'x,y,z'\n'-x,-y,-z'"),
    );
    let b = cif(
        "_space_group_name_H-M_alt 'P -1'",
        &ops("'-x,-y,-z'\n'x,y,z'"),
    );
    let shifted = cif("", &ops("'x,y,z'\n'-x+1/2,-y,-z'"));
    let v = ExplicitStructure::read(&a).unwrap();
    assert_eq!(v.declared_names().hermann_mauguin.as_deref(), Some("P -1"));
    assert_eq!(v.operation_tag(), "_space_group_symop_operation_xyz");
    assert_eq!(v.structure().atoms.len(), 2);
    assert_eq!(v.structure().sites[0].position, [0.13792, 0.21381, 0.32774]);
    assert_eq!(
        v.operation_sha256(),
        ExplicitStructure::read(&b).unwrap().operation_sha256()
    );
    assert_ne!(
        v.source_sha256(),
        ExplicitStructure::read(&b).unwrap().source_sha256()
    );
    assert_ne!(
        v.operation_sha256(),
        ExplicitStructure::read(&shifted)
            .unwrap()
            .operation_sha256()
    );
}

#[test]
fn rejects_reported_label_conflicts_and_invalid_operation_groups() {
    let bad_label = cif(
        "_space_group_name_H-M_alt 'P 1'",
        &ops("'x,y,z'\n'-x,-y,-z'"),
    );
    let incomplete = cif("", &ops("'x,y,z'\n'x+1/3,y,z'"));
    let repeated = cif("", &ops("'x,y,z'\n'x,y,z'"));
    let two_blocks = format!("{} data_second", cif("", &ops("'x,y,z'")));
    for source in [bad_label, incomplete, repeated, two_blocks] {
        assert!(ExplicitStructure::read(&source).is_err());
    }
}

#[test]
fn refuses_anisotropic_and_oversize_inputs_instead_of_silently_discarding_data() {
    let anisotropic = cif(
        "",
        &format!("{}\n_atom_site_aniso_U_11 0.01", ops("'x,y,z'")),
    );
    assert!(
        ExplicitStructure::read(&anisotropic)
            .unwrap_err()
            .to_string()
            .contains("XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED")
    );
    let oversize = format!("{}{}", cif("", &ops("'x,y,z'")), " ".repeat(131_072));
    assert!(
        ExplicitStructure::read(&oversize)
            .unwrap_err()
            .to_string()
            .contains("XRD_STRUCTURE_INPUT_LIMIT")
    );
}

#[test]
fn distinguishes_an_exact_special_site_from_an_unphysical_close_pair() {
    let source = cif("", &ops("'x,y,z'\n'-x,-y,-z'"));
    let exact = source.replace("0.13792 0.21381 0.32774", "0 0 0");
    let resolved = ExplicitStructure::read(&exact).unwrap();
    assert_eq!(resolved.structure().atoms.len(), 1);
    let collision = source.replace("0.13792 0.21381 0.32774", "0.01 0 0");
    assert!(
        ExplicitStructure::read(&collision)
            .unwrap_err()
            .to_string()
            .contains("colliding-atoms")
    );
}
