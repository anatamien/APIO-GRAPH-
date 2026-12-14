//! Read-only inspection of a CIF with listed operations. No fit or I/O.
use crate::structure_input::{
    ExplicitStructure, MAX_CIF_BYTES, MAX_EXPANDED_ATOMS, MAX_OPERATIONS, MAX_SITES, MAX_TOKENS,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io};

const MAX_REPORT_BYTES: usize = 1024 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
    cif: String,
}

#[derive(Debug, Serialize)]
struct Limits {
    max_cif_bytes: usize,
    max_tokens: usize,
    max_operations: usize,
    max_sites: usize,
    max_expanded_atoms: usize,
    max_report_bytes: usize,
}

#[derive(Debug, Serialize)]
struct DeclaredNames {
    number: Option<u8>,
    hermann_mauguin: Option<String>,
    hall: Option<String>,
}

#[derive(Debug, Serialize)]
struct ImportedCell {
    lengths_a: [f64; 3],
    angles_deg: [f64; 3],
}

#[derive(Debug, Serialize)]
struct Occupant {
    index: usize,
    label: String,
    element: &'static str,
    occupancy: f64,
    // A tensor has no fitted scalar B. Null is explicit in the opt-in report;
    // the legacy reader still reports its parse defaults (including zero).
    b_iso_a2: Option<f64>,
    oxidation: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    fixed_anisotropic: Option<bool>,
}

#[derive(Debug, Serialize)]
struct Site {
    index: usize,
    label: String,
    fractional: [f64; 3],
    multiplicity: usize,
    occupants: Vec<Occupant>,
    // Empty basis = fixed by symmetry. Null = no reliable basis; see refusal.
    fractional_basis: Option<Vec<[f64; 3]>>,
    stabilizer_count: Option<usize>,
    motion_refusal: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Report {
    version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    method: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    fixed_anisotropic_count: Option<usize>,
    engine_version: &'static str,
    source_sha256: String,
    operation_sha256: String,
    operation_tag: String,
    operation_count: usize,
    // Names are claims, not a basis transformation or proof of the listed group.
    declared_names: DeclaredNames,
    cell: ImportedCell,
    // Count distinct expanded positions, not individual mixed-site occupants.
    expanded_atom_count: usize,
    sites: Vec<Site>,
    diagnostic_codes: BTreeSet<&'static str>,
    notes: Vec<&'static str>,
    limits: Limits,
}

// Enforce the v1 JSON byte budget including escapes, without allocating a
// second encoded report or relying on the much larger global worker limit.
fn check_budget(value: &impl Serialize) -> Result<()> {
    struct Budget(usize);
    impl io::Write for Budget {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0 = self
                .0
                .checked_sub(buf.len())
                .ok_or(io::ErrorKind::FileTooLarge)?;
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer(Budget(MAX_REPORT_BYTES), value)
        .context("XRD_STRUCTURE_INSPECT_REPORT_LIMIT")
}

/// Indices are zero-based in the parsed asymmetric unit. A successful
/// inspection does not certify that scattering, collision or fit checks pass.
pub(crate) fn inspect(request: Request) -> Result<Report> {
    inspect_with(request, ExplicitStructure::read)
}

/// Opt-in only. Neither reader retries with the other model.
pub(crate) fn inspect_fixed_adp(request: Request) -> Result<Report> {
    inspect_with(request, ExplicitStructure::read_with_fixed_adp_v1)
}

fn inspect_with(request: Request, read: fn(&str) -> Result<ExplicitStructure>) -> Result<Report> {
    ensure!(request.version == 1, "XRD_STRUCTURE_INSPECT_VERSION");
    let source = read(&request.cif)?;
    let count = source.fixed_anisotropic_count();
    let fixed_anisotropic_count = (count > 0).then_some(count);
    let parsed = source.structure();
    let names = source.declared_names();
    let c = parsed.cell;
    let cell = ImportedCell {
        lengths_a: [c.a, c.b, c.c],
        angles_deg: [c.alpha, c.beta, c.gamma],
    };
    ensure!(
        cell.lengths_a
            .iter()
            .chain(&cell.angles_deg)
            .all(|v| v.is_finite()),
        "XRD_STRUCTURE_INSPECT_NUMERIC"
    );
    let mut multiplicities = vec![0; parsed.sites.len()];
    for atom in &parsed.atoms {
        *multiplicities
            .get_mut(atom.site)
            .context("XRD_STRUCTURE_SITE_INDEX")? += 1;
    }

    let mut sites = Vec::with_capacity(parsed.sites.len());
    let mut ionic = false;
    for (index, site) in parsed.sites.iter().enumerate() {
        ensure!(
            site.position.iter().all(|v| v.is_finite()),
            "XRD_STRUCTURE_INSPECT_NUMERIC"
        );
        let (fractional_basis, stabilizer_count, motion_refusal) = match source.site_motion(index) {
            Ok(motion) => {
                ensure!(
                    motion.basis().iter().flatten().all(|v| v.is_finite()),
                    "XRD_STRUCTURE_INSPECT_NUMERIC"
                );
                (
                    Some(motion.basis().to_vec()),
                    Some(motion.stabilizer_count()),
                    None,
                )
            }
            Err(reason) => (None, None, Some(reason.to_string())),
        };
        let mut occupants = Vec::with_capacity(site.occupants.len());
        for (index, o) in site.occupants.iter().enumerate() {
            let fixed_anisotropic = fixed_anisotropic_count.map(|_| source.has_fixed_adp(&o.label));
            let b_iso_a2 = (fixed_anisotropic != Some(true)).then_some(o.b_iso);
            ensure!(
                o.occupancy.is_finite()
                    && b_iso_a2.is_none_or(f64::is_finite)
                    && o.oxidation.is_finite(),
                "XRD_STRUCTURE_INSPECT_NUMERIC"
            );
            ionic |= o.oxidation != 0.;
            occupants.push(Occupant {
                index,
                label: o.label.clone(),
                element: o.element.symbol(),
                occupancy: o.occupancy,
                b_iso_a2,
                oxidation: o.oxidation,
                fixed_anisotropic,
            });
        }
        sites.push(Site {
            index,
            label: site.label.clone(),
            fractional: site.position,
            multiplicity: multiplicities[index],
            occupants,
            fractional_basis,
            stabilizer_count,
            motion_refusal,
        });
    }
    let mut notes = vec![
        "XRD_STRUCTURE_INSPECTION_ONLY",
        "XRD_STRUCTURE_LISTED_OPERATIONS_AUTHORITATIVE",
        "XRD_STRUCTURE_LOCAL_BASIS_ONLY",
        if fixed_anisotropic_count.is_some() {
            "XRD_STRUCTURE_FIXED_ANISOTROPIC"
        } else {
            "XRD_STRUCTURE_ISOTROPIC_ONLY"
        },
        "XRD_STRUCTURE_PARSER_DEFAULTS_POSSIBLE",
    ];
    if ionic {
        notes.push("XRD_STRUCTURE_IONIC_SCATTERING_UNSUPPORTED");
    }
    let report = Report {
        version: request.version,
        method: fixed_anisotropic_count.map(|_| "fixed-adp-structure-inspection-v1"),
        fixed_anisotropic_count,
        engine_version: crate::ENGINE_VERSION,
        source_sha256: source.source_sha256().into(),
        operation_sha256: source.operation_sha256().into(),
        operation_tag: source.operation_tag().into(),
        operation_count: parsed.operations.len(),
        declared_names: DeclaredNames {
            number: names.number,
            hermann_mauguin: names.hermann_mauguin.clone(),
            hall: names.hall.clone(),
        },
        cell,
        expanded_atom_count: parsed.atoms.len(),
        sites,
        diagnostic_codes: parsed.diagnostics.iter().map(|d| d.kind.code()).collect(),
        notes,
        limits: Limits {
            max_cif_bytes: MAX_CIF_BYTES,
            max_tokens: MAX_TOKENS,
            max_operations: MAX_OPERATIONS,
            max_sites: MAX_SITES,
            max_expanded_atoms: MAX_EXPANDED_ATOMS,
            max_report_bytes: MAX_REPORT_BYTES,
        },
    };
    check_budget(&report)?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};

    const SOURCE: &str = "data_synthetic
# comment must not appear in the report
_cell_length_a 8
_cell_length_b 9
_cell_length_c 10
_cell_angle_alpha 90
_cell_angle_beta 95
_cell_angle_gamma 90
_space_group_name_H-M_alt 'P -1'
_space_group_IT_number 2
loop_
_space_group_symop_operation_xyz
'x,y,z'
'-x,-y,-z'
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_occupancy
_atom_site_B_iso_or_equiv
C1 C 0 0 0 0.25 1.2
O1 O 0 0 0 0.75 0.8
Si1 Si 0.125 0.25 0.375 1 0
";

    fn request(cif: &str) -> Request {
        Request {
            version: 1,
            cif: cif.to_owned(),
        }
    }

    fn result(cif: &str) -> Value {
        serde_json::to_value(inspect(request(cif)).unwrap()).unwrap()
    }

    #[test]
    fn reports_imported_sites_not_refined_sites_and_preserves_occupant_indices() {
        let v = result(SOURCE);
        assert_eq!(v["version"], 1);
        assert_eq!(
            v["source_sha256"],
            format!("{:x}", Sha256::digest(SOURCE.as_bytes()))
        );
        assert_eq!(v["operation_tag"], "_space_group_symop_operation_xyz");
        assert_eq!(v["operation_count"], 2);
        assert_eq!(
            v["declared_names"],
            json!({"number":2,"hermann_mauguin":"P -1","hall":null})
        );
        assert_eq!(
            v["cell"],
            json!({"lengths_a":[8.,9.,10.],"angles_deg":[90.,95.,90.]})
        );
        assert_eq!(v["expanded_atom_count"], 3);
        assert_eq!(v["sites"].as_array().unwrap().len(), 2);
        let fixed = &v["sites"][0];
        assert_eq!(fixed["index"], 0);
        assert_eq!(fixed["fractional"], json!([0., 0., 0.]));
        assert_eq!(fixed["multiplicity"], 1);
        assert_eq!(fixed["stabilizer_count"], 2);
        assert_eq!(fixed["fractional_basis"], json!([]));
        assert!(fixed["motion_refusal"].is_null());
        assert_eq!(
            fixed["occupants"],
            json!([
                {"index":0,"label":"C1","element":"C","occupancy":0.25,"b_iso_a2":1.2,"oxidation":0.},
                {"index":1,"label":"O1","element":"O","occupancy":0.75,"b_iso_a2":0.8,"oxidation":0.}
            ])
        );
        let free = &v["sites"][1];
        assert_eq!(free["index"], 1);
        assert_eq!(free["label"], "Si1");
        assert_eq!(free["fractional"], json!([0.125, 0.25, 0.375]));
        assert_eq!(free["multiplicity"], 2);
        assert_eq!(free["stabilizer_count"], 1);
        assert_eq!(
            free["fractional_basis"],
            json!([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]])
        );
        assert!(v.get("cif").is_none() && v.get("fit").is_none() && v.get("parameters").is_none());
        assert!(!v.to_string().contains("comment must not appear"));
        assert_eq!(v["limits"]["max_cif_bytes"], 131_072);
        assert_eq!(v["limits"]["max_report_bytes"], 1_048_576);
    }

    #[test]
    fn hashes_distinguish_edited_text_from_an_operation_set_change() {
        let initial = result(SOURCE);
        let reordered = result(&SOURCE.replace("'x,y,z'\n'-x,-y,-z'", "'-x,-y,-z'\n'x,y,z'"));
        assert_ne!(initial["source_sha256"], reordered["source_sha256"]);
        assert_eq!(initial["operation_sha256"], reordered["operation_sha256"]);
        assert_eq!(initial["operation_sha256"].as_str().unwrap().len(), 64);
        let shifted = SOURCE
            .replace(
                "_space_group_name_H-M_alt 'P -1'\n_space_group_IT_number 2\n",
                "",
            )
            .replace("'-x,-y,-z'", "'-x+1/2,-y,-z'");
        assert_ne!(
            initial["operation_sha256"],
            result(&shifted)["operation_sha256"]
        );
    }

    #[test]
    fn ambiguous_local_motion_is_not_reported_as_a_fixed_or_free_site() {
        // Deliberately large synthetic cell: distinct Cartesian images, but the
        // fractional stabilizer lies within the motion solver's refusal band.
        let cif = SOURCE
            .replace("_cell_length_a 8", "_cell_length_a 10000000")
            .replace("0.125 0.25 0.375", "0.00000003 0 0")
            .replace("C1 C 0 0 0", "C1 C 0.5 0 0")
            .replace("O1 O 0 0 0", "O1 O 0.5 0 0");
        let v = result(&cif);
        assert_eq!(v["sites"][0]["fractional_basis"], json!([]));
        assert_eq!(
            v["sites"][1]["motion_refusal"],
            "XRD_STRUCTURE_SITE_SYMMETRY_BOUNDARY"
        );
        assert!(v["sites"][1]["fractional_basis"].is_null());
        assert!(v["sites"][1]["stabilizer_count"].is_null());
    }

    #[test]
    fn ionic_chemistry_is_not_advertised_as_a_supported_refinement() {
        let cif = format!(
            "{SOURCE}\nloop_\n_atom_type_symbol\n_atom_type_oxidation_number\nC 0\nSi 4\nO -2\n"
        );
        let v = result(&cif);
        assert_eq!(v["sites"][1]["occupants"][0]["oxidation"], 4.);
        assert!(
            v["notes"]
                .as_array()
                .unwrap()
                .contains(&json!("XRD_STRUCTURE_IONIC_SCATTERING_UNSUPPORTED"))
        );
        assert!(v["sites"][1]["occupants"][0].get("bounds").is_none());
    }

    #[test]
    fn request_is_strict_and_version_is_checked_before_parsing() {
        assert_eq!(
            serde_json::to_value(request(SOURCE)).unwrap(),
            json!({"version":1,"cif":SOURCE})
        );
        for malformed in [
            json!({"version":1,"cif":SOURCE,"path":"x"}),
            json!({"version":1}),
            json!({"version":"1","cif":SOURCE}),
            json!({"version":1,"cif":null}),
        ] {
            assert!(serde_json::from_value::<Request>(malformed).is_err());
        }
        let wrong: Request = serde_json::from_value(json!({"version":2,"cif":""})).unwrap();
        assert_eq!(
            inspect(wrong).unwrap_err().to_string(),
            "XRD_STRUCTURE_INSPECT_VERSION"
        );
    }

    #[test]
    fn parser_refusals_are_not_replaced_by_a_legacy_reader() {
        let named = SOURCE.replace(
            "loop_\n_space_group_symop_operation_xyz\n'x,y,z'\n'-x,-y,-z'\n",
            "",
        );
        for (cif, code) in [
            (named, "XRD_STRUCTURE_EXPLICIT_SYMMETRY_REQUIRED"),
            (
                format!("{SOURCE}_atom_site_aniso_U_11 0.01\n"),
                "XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED",
            ),
            (
                format!("{SOURCE}{}", " ".repeat(131_072)),
                "XRD_STRUCTURE_INPUT_LIMIT",
            ),
        ] {
            assert_eq!(inspect(request(&cif)).unwrap_err().to_string(), code);
        }
    }

    #[test]
    fn response_budget_counts_json_escaping_and_stops_before_a_large_copy() {
        check_budget(&"x".repeat(1_048_576 - 2)).unwrap(); // JSON quotes.
        let escaped = "\u{0001}".repeat(180_000);
        assert_eq!(
            check_budget(&escaped).unwrap_err().to_string(),
            "XRD_STRUCTURE_INSPECT_REPORT_LIMIT"
        );
    }

    fn mixed_adp_input() -> String {
        let header = SOURCE.split_once("C1 C 0 0 0").unwrap().0;
        format!(
            "{header}H1 H 0 0 0 1 0.8
Si1 Si 0.125 0.25 0.375 1 ?
loop_
_atom_site_aniso_label
_atom_site_aniso_U_11
_atom_site_aniso_U_22
_atom_site_aniso_U_33
_atom_site_aniso_U_12
_atom_site_aniso_U_13
_atom_site_aniso_U_23
Si1 .01 .02 .03 -.001 0 .002
"
        )
    }

    #[test]
    fn fixed_adp_inspection_marks_exact_occupants_without_equivalent_b() {
        let text = mixed_adp_input();
        let v = serde_json::to_value(inspect_fixed_adp(request(&text)).unwrap()).unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!(v["method"], "fixed-adp-structure-inspection-v1");
        assert_eq!(v["fixed_anisotropic_count"], 1);
        assert_eq!(
            v["source_sha256"],
            format!("{:x}", Sha256::digest(text.as_bytes()))
        );
        assert_eq!(v["operation_sha256"], result(SOURCE)["operation_sha256"]);
        assert_eq!(v["expanded_atom_count"], 3);
        assert_eq!(
            v["sites"][0]["occupants"],
            json!([
                {"index":0, "label":"H1", "element":"H", "occupancy":1., "b_iso_a2":0.8, "oxidation":0., "fixed_anisotropic":false}
            ])
        );
        assert_eq!(
            v["sites"][1]["occupants"],
            json!([
                {"index":0, "label":"Si1", "element":"Si", "occupancy":1., "b_iso_a2":null, "oxidation":0., "fixed_anisotropic":true}
            ])
        );
        let notes = v["notes"].as_array().unwrap();
        assert!(notes.contains(&json!("XRD_STRUCTURE_FIXED_ANISOTROPIC")));
        assert!(!notes.contains(&json!("XRD_STRUCTURE_ISOTROPIC_ONLY")));
        assert!(!v.to_string().contains("comment must not appear"));
        let old = result(SOURCE);
        for name in ["method", "fixed_anisotropic_count"] {
            assert!(old.get(name).is_none());
        }
        assert!(
            old["sites"][0]["occupants"][0]
                .get("fixed_anisotropic")
                .is_none()
        );
        assert!(
            old["notes"]
                .as_array()
                .unwrap()
                .contains(&json!("XRD_STRUCTURE_ISOTROPIC_ONLY"))
        );
    }

    #[test]
    fn fixed_adp_is_opt_in_only_and_never_falls_back_to_scalar_b() {
        let text = mixed_adp_input();
        assert_eq!(
            inspect(request(&text)).unwrap_err().to_string(),
            "XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED"
        );
        assert_eq!(
            inspect_fixed_adp(request(SOURCE)).unwrap_err().to_string(),
            "XRD_STRUCTURE_ADP_REQUIRED"
        );
        let bad = text.replace("-.001 0 .002", "-.001 0 ?");
        assert!(inspect_fixed_adp(request(&bad)).is_err());
        let mut wrong = request("");
        wrong.version = 2;
        assert_eq!(
            inspect_fixed_adp(wrong).unwrap_err().to_string(),
            "XRD_STRUCTURE_INSPECT_VERSION"
        );
    }
}
