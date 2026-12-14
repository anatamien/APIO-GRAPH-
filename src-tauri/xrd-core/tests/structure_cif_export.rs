//! Opt-in CIF text export: guard the reviewed candidate, not an arbitrary label patch.
use apio_xrd::structure_input::{ExplicitStructure, OccupantEdit, SiteEdit};

const MODEL: &str = "data_test
_cell_length_a 8
_cell_length_b 8
_cell_length_c 9
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
loop_
_space_group_symop_operation_xyz
'x,y,z'
'y,x,z'
'x,y,-z'
'y,x,-z'
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_occupancy
_atom_site_B_iso_or_equiv
C1 C 0.125 0.125 0.20 1.0 0.7
O2 O 0.40 0.40 0.30 1.0 0.5
";

fn edit() -> SiteEdit {
    SiteEdit {
        site: 0,
        offsets: Some(vec![0.125, 0.]),
        occupants: vec![OccupantEdit {
            index: 0,
            occupancy: Some(0.75),
            b_iso_a2: None,
        }],
    }
}

fn export(text: &str, changes: &[SiteEdit]) -> anyhow::Result<String> {
    let source = ExplicitStructure::read(text)?;
    source.export_reviewed_cif_v1(
        text,
        source.source_sha256(),
        source.operation_sha256(),
        changes,
    )
}

#[test]
fn mirror_motion_changes_both_axes_without_rounding_or_reformatting_other_fields()
-> anyhow::Result<()> {
    let original = MODEL.replace('\n', "\r\n").replace("C1 C ", "C1\tC  ");
    let expected = original.replace("0.125 0.125 0.20 1.0", "0.25 0.25 0.20 0.75");
    let source = ExplicitStructure::read(&original)?;
    let out = source.export_reviewed_cif_v1(
        &original,
        source.source_sha256(),
        source.operation_sha256(),
        &[edit()],
    )?;
    assert_eq!(out, expected);
    assert_eq!(export(&out, &[])?, out);
    assert_eq!(export(&original, &[])?, original);
    let parsed = ExplicitStructure::read(&out)?;
    assert_eq!(parsed.operation_sha256(), source.operation_sha256());
    assert_ne!(parsed.source_sha256(), source.source_sha256());
    assert_eq!(source.structure().sites[0].position, [0.125, 0.125, 0.2]);
    assert_eq!(parsed.structure().sites[0].position, [0.25, 0.25, 0.2]);
    assert_eq!(source.structure().sites[1], parsed.structure().sites[1]);
    let h = &[[1, 0, 0], [1, 1, 1], [-1, -1, -1], [2, 1, -1], [0, 2, 1]];
    assert_eq!(
        source.evaluate_candidate(
            source.source_sha256(),
            source.operation_sha256(),
            &[edit()],
            h
        )?,
        parsed.evaluate_candidate(parsed.source_sha256(), parsed.operation_sha256(), &[], h)?
    );
    Ok(())
}

fn mixed() -> String {
    MODEL.replace(
        "C1 C 0.125 0.125 0.20 1.0 0.7",
        "C1 C 0.125 0.125 0.20 0.55 0.7\nN1 N 0.125 0.125 0.20 0.45 0.5",
    )
}

#[test]
fn co_located_contrast_moves_both_rows_and_preserves_every_other_byte() -> anyhow::Result<()> {
    let source = mixed();
    let mut change = edit();
    change.occupants.push(OccupantEdit {
        index: 1,
        occupancy: Some(0.25),
        b_iso_a2: None,
    });
    let text = export(&source, &[change.clone()])?;
    assert_eq!(
        text,
        source
            .replace("0.125 0.125 0.20 0.55", "0.25 0.25 0.20 0.75")
            .replace("0.125 0.125 0.20 0.45", "0.25 0.25 0.20 0.25")
    );
    let s = ExplicitStructure::read(&text)?;
    assert_eq!(s.structure().sites.len(), 2);
    assert_eq!(s.structure().sites[0].occupants.len(), 2);
    change.occupants[1].occupancy = Some(0.24);
    assert!(
        export(&source, &[change]).is_err(),
        "changing total is not an occupancy contrast"
    );
    Ok(())
}

#[test]
fn old_symmetry_tag_half_translation_and_wrapped_decimal_survive_reopening() -> anyhow::Result<()> {
    let source = MODEL
        .replace(
            "_space_group_symop_operation_xyz",
            "_symmetry_equiv_pos_as_xyz",
        )
        .replace("'y,x,z'\n'x,y,-z'\n'y,x,-z'", "'-x+1/2,-y,-z'");
    let delta = -0.17345678901234567;
    let new = (0.125_f64 + delta).rem_euclid(1.);
    let change = SiteEdit {
        site: 0,
        offsets: Some(vec![delta, 0., 0.]),
        occupants: vec![],
    };
    let text = export(&source, &[change])?;
    let parsed = ExplicitStructure::read(&text)?;
    assert_eq!(parsed.structure().sites[0].position, [new, 0.125, 0.2]);
    assert_eq!(
        parsed.structure().operations,
        ExplicitStructure::read(&source)?.structure().operations
    );
    assert_eq!(export(&text, &[])?, text);
    Ok(())
}

#[test]
fn exact_source_bytes_and_both_review_ids_are_required() -> anyhow::Result<()> {
    let s = ExplicitStructure::read(MODEL)?;
    let altered = MODEL.replace("data_test", "data_other");
    let (a, b) = (s.source_sha256(), s.operation_sha256());
    for (text, src, op) in [
        (&altered[..], a, b),
        (MODEL, "stale", b),
        (MODEL, a, "stale"),
    ] {
        assert!(
            s.export_reviewed_cif_v1(text, src, op, &[edit()])
                .unwrap_err()
                .to_string()
                .contains("XRD_STRUCTURE_STALE")
        );
    }
    Ok(())
}

#[test]
fn guard_against_moving_to_a_different_orbit_or_invalidating_occupancy() {
    let mut change = edit();
    change.offsets = Some(vec![0., -0.2]);
    assert!(
        export(MODEL, &[change])
            .unwrap_err()
            .to_string()
            .contains("SYMMETRY_CHANGED")
    );
    let mut change = edit();
    change.occupants[0].occupancy = Some(1.01);
    assert!(
        export(MODEL, &[change])
            .unwrap_err()
            .to_string()
            .contains("OCCUPANCY")
    );
    let mut change = edit();
    change.offsets = Some(vec![0.275, 0.1]);
    assert!(
        export(MODEL, &[change])
            .unwrap_err()
            .to_string()
            .contains("COLLISION")
    );
}

#[test]
fn no_edit_may_silently_discard_or_leave_stale_source_information() -> anyhow::Result<()> {
    assert_eq!(export(MODEL, &[])?, MODEL);
    for text in [
        MODEL.replace("0.125 0.125", "0.125(3) 0.125"),
        MODEL.replace("0.20 1.0", "0.20 '1.0'"),
        MODEL.replace("0.20 1.0", "0.20 1.0(1)"),
        MODEL.replace("0.20 1.0", "0.20 1.000000000000000000000000000000000000001"),
        MODEL.replace("data_test", "data_test\n_chemical_formula_sum 'C O'"),
        MODEL
            .replace("data_test", "data_test\n_space_group_IT_number 1")
            .replace("'y,x,z'\n'x,y,-z'\n'y,x,-z'", ""),
        MODEL.replace("data_test", "data_test\n_unknown_extension_key 3"),
        MODEL.replace("data_test", "# APIO_RIGAKU_CELL_V1 abc\ndata_test"),
        MODEL.replace("_atom_site_B_iso_or_equiv", "_atom_site_U_iso_or_equiv"),
        MODEL.replace("O2 O ", "C1 O "),
        MODEL.replace("O2 O ", "c1 O "),
        MODEL.replace("C1 C ", "C1 C1+ "),
        MODEL.replace(
            "O2 O 0.40 0.40 0.30 1.0 0.5",
            "O2 O 0.40 0.40 0.30 0.5 0.5\nO3 O 0.40 0.40 0.30 0.5 0.5",
        ),
        mixed().replace("N1 N 0.125 0.125 0.20", "N1 N 0.125 0.125 0.80"),
        format!(
            "{MODEL}loop_\n_geom_bond_atom_site_label_1\n_geom_bond_atom_site_label_2\n_geom_bond_distance\nC1 O2 1.9\n"
        ),
    ] {
        let source = ExplicitStructure::read(&text)?;
        assert!(
            source
                .export_reviewed_cif_v1(
                    &text,
                    source.source_sha256(),
                    source.operation_sha256(),
                    &[]
                )
                .is_err(),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn rejects_biso_edits_site_removal_and_multi_site_patches() -> anyhow::Result<()> {
    let mut c = edit();
    c.occupants[0].b_iso_a2 = Some(0.82);
    assert!(export(MODEL, &[c]).is_err());
    let mut c = edit();
    c.occupants[0].occupancy = Some(0.);
    assert!(export(MODEL, &[c]).is_err());
    let mut c = edit();
    c.site = 1;
    c.offsets = None;
    export(MODEL, &[c.clone()])?;
    assert!(export(MODEL, &[c, edit()]).is_err());
    Ok(())
}

#[test]
fn refuse_a_noncanonical_source_instead_of_wrapping_an_unedited_site() -> anyhow::Result<()> {
    for xyz in ["1.125 1.125", "1.0 1.0"] {
        let text = MODEL.replace("0.125 0.125", xyz);
        let source = ExplicitStructure::read(&text)?;
        assert!(
            source
                .export_reviewed_cif_v1(
                    &text,
                    source.source_sha256(),
                    source.operation_sha256(),
                    &[]
                )
                .is_err(),
            "exported {xyz}"
        );
    }
    Ok(())
}

#[test]
fn fixed_tensors_cannot_fall_back_to_a_scalar_export() -> anyhow::Result<()> {
    let source = MODEL.replace("1.0 0.7", "1.0 .");
    let source = format!(
        "{source}loop_
_atom_site_aniso_label
_atom_site_aniso_U_11
_atom_site_aniso_U_22
_atom_site_aniso_U_33
_atom_site_aniso_U_12
_atom_site_aniso_U_13
_atom_site_aniso_U_23
C1 0.01 0.01 0.02 0 0 0
"
    );
    let s = ExplicitStructure::read_with_fixed_adp_v1(&source)?;
    assert_eq!(s.fixed_anisotropic_count(), 1);
    assert!(
        s.export_reviewed_cif_v1(&source, s.source_sha256(), s.operation_sha256(), &[edit()])
            .is_err()
    );
    Ok(())
}

#[test]
fn editing_only_a_later_occupancy_cannot_change_any_coordinate_or_drop_a_sign() -> anyhow::Result<()>
{
    let patch = SiteEdit {
        site: 1,
        offsets: None,
        occupants: vec![OccupantEdit {
            index: 0,
            occupancy: Some(0.5555555555555556),
            b_iso_a2: None,
        }],
    };
    let text = MODEL
        .replace("0.125 0.125", "0.125000 0.125000")
        .replace("0.20", "0.0");
    assert_eq!(
        export(&text, std::slice::from_ref(&patch))?,
        text.replace("0.30 1.0 0.5", "0.30 0.5555555555555556 0.5")
    );
    for input in [
        text.replace("0.0 1.0 0.7", "-0.0 1.0 0.7"),
        text.replace("0.125000 0.125000", "1.125000 1.125000"),
        text.replace("0.125000 0.125000", "0.12500000001 0.125000"),
    ] {
        let s = ExplicitStructure::read(&input)?;
        assert!(
            s.export_reviewed_cif_v1(
                &input,
                s.source_sha256(),
                s.operation_sha256(),
                std::slice::from_ref(&patch)
            )
            .is_err(),
            "{input}"
        );
    }
    Ok(())
}
