//! Bounded CIF 1.1 sidecar for fixed anisotropic displacements. cifmi keeps
//! an equivalent scalar and may merge atom rows. Bind these labels again to
//! *unmerged* parsed occupants before using their tensors in a calculation.
use super::{MAX_CIF_BYTES, MAX_SITES, MAX_TOKENS};
use anyhow::{Context, Result, ensure};
use nalgebra::Matrix3;
use std::collections::{BTreeMap, BTreeSet};

const UNSUPPORTED: &str = "XRD_STRUCTURE_ANISOTROPIC_UNSUPPORTED";
const SYNTAX: &str = "XRD_STRUCTURE_ADP_CIF";
const SITE: &str = "XRD_STRUCTURE_ADP_SITE";
const NUMBER: &str = "XRD_STRUCTURE_ADP_NUMBER";
const TENSOR: &str = "XRD_STRUCTURE_ADP_TENSOR";
const ADP: &str = "_atom_site_adp_type";
const THERMAL: &str = "_atom_site_thermal_displace_type";
const ISO_U: &str = "_atom_site_u_iso_or_equiv";
const ISO_B: &str = "_atom_site_b_iso_or_equiv";
const XYZ: [&str; 3] = [
    "_atom_site_fract_x",
    "_atom_site_fract_y",
    "_atom_site_fract_z",
];

/// IUCr coreCIF U in A^2, by exact label, order 11,22,33,12,13,23.
/// <https://www.iucr.org/__data/iucr/cifdic_html/1/cif_core.dic/Iatom_site_aniso_U_.html>
/// <https://www.iucr.org/__data/iucr/cifdic_html/1/cif_core.dic/Iatom_site_aniso_B_.html>
pub(super) fn read_u(text: &str) -> Result<BTreeMap<String, [f64; 6]>> {
    ensure!(text.len() <= MAX_CIF_BYTES, "XRD_STRUCTURE_INPUT_LIMIT");
    // Match cifmi's tag aliases for detection; don't touch legacy inputs
    // without an anisotropic tag or explicit displacement-type declaration.
    let probe = text.to_ascii_lowercase().replace('.', "_");
    if !probe.contains("_atom_site_aniso") && !probe.contains(ADP) && !probe.contains(THERMAL) {
        return Ok(BTreeMap::new());
    }
    let tokens = tokenize(text)?;
    let (sites, tensors) = tables(&tokens)?;
    let Some(table) = tensors else {
        if let Some(table) = sites
            && let Some(kind) = table.only(ADP, THERMAL)?
        {
            for row in table.rows() {
                let code = row[kind].text.to_ascii_lowercase();
                ensure!(
                    matches!(code.as_str(), "uiso" | "biso") || row[kind].missing(),
                    UNSUPPORTED
                );
            }
        }
        return Ok(BTreeMap::new());
    };

    let label = table
        .column("_atom_site_aniso_label")
        .context(UNSUPPORTED)?;
    let b = table.column("_atom_site_aniso_b_11").is_some();
    let unit = if b { "b" } else { "u" };
    let scale = if b {
        1. / (8. * std::f64::consts::PI.powi(2))
    } else {
        1.
    };
    ensure!(table.names.len() == 7, UNSUPPORTED);
    let mut columns = [0; 6];
    for (col, suffix) in columns.iter_mut().zip(["11", "22", "33", "12", "13", "23"]) {
        *col = table
            .column(&format!("_atom_site_aniso_{unit}_{suffix}"))
            .context(UNSUPPORTED)?;
    }
    let mut map = BTreeMap::new();
    for row in table.rows() {
        let mut u = [0.; 6];
        for (v, index) in u.iter_mut().zip(columns) {
            let raw = row[index].number()?;
            *v = raw * scale;
            ensure!(raw == 0. || *v != 0., NUMBER);
        }
        let [x, y, z, xy, xz, yz] = u;
        let matrix = Matrix3::new(x, xy, xz, xy, y, yz, xz, yz, z);
        // This fixed-tensor path does not repair non-positive ellipsoids.
        // Subtract a relative roundoff margin so singular matrices cannot
        // pass on the sign of a floating-point cancellation in Cholesky.
        let magnitude = matrix.amax();
        ensure!(magnitude > 0., TENSOR);
        let guarded = matrix / magnitude - Matrix3::identity() * (64. * f64::EPSILON);
        ensure!(
            guarded
                .cholesky()
                .is_some_and(|c| c.l().iter().all(|v| v.is_finite())),
            TENSOR
        );
        ensure!(
            map.insert(row[label].label()?.to_owned(), u).is_none(),
            SITE
        );
    }
    validate_sites(sites.context(SITE)?, &map, if b { "bani" } else { "uani" })?;
    Ok(map)
}

/// For a nonempty tensor map only. cifmi retains the first label and can
/// add a second, symmetry-related row's occupancy to it. Recheck *all* source
/// labels, including isotropic rows, not just those in the tensor map.
pub(super) fn check_labels(text: &str, parsed: &cifmi::Structure) -> Result<()> {
    ensure!(text.len() <= MAX_CIF_BYTES, "XRD_STRUCTURE_INPUT_LIMIT");
    let tokens = tokenize(text)?;
    let (sites, _) = tables(&tokens)?;
    let sites = sites.context(SITE)?;
    let label = sites.column("_atom_site_label").context(SITE)?;
    ensure!(sites.rows().len() == parsed.sites.len(), SITE);
    // cifmi documents first-occurrence order for both sites and occupants.
    for (row, site) in sites.rows().zip(&parsed.sites) {
        let raw = row[label].label()?;
        ensure!(
            site.label == raw && site.occupants.len() == 1 && site.occupants[0].label == raw,
            SITE
        );
    }
    Ok(())
}

fn validate_sites(
    sites: Table<'_>,
    map: &BTreeMap<String, [f64; 6]>,
    tensor_type: &str,
) -> Result<()> {
    let labels = sites.column("_atom_site_label").context(SITE)?;
    let columns = XYZ.map(|name| sites.column(name).context(SITE));
    let [x, y, z] = columns;
    let coords = [x?, y?, z?];
    let scalar = sites.only(ISO_U, ISO_B)?;
    let scalar_type = if sites.column(ISO_B).is_some() {
        "biso"
    } else {
        "uiso"
    };
    let kind = sites.only(ADP, THERMAL)?;
    let mut names = BTreeSet::new();
    let mut positions = Vec::<[f64; 3]>::new();
    for row in sites.rows() {
        let label = row[labels].label()?;
        ensure!(names.insert(label), SITE);
        if let Some(i) = sites.column("_atom_site_calc_flag") {
            ensure!(!row[i].text.eq_ignore_ascii_case("dum"), SITE);
        }
        if let Some(i) = sites.column("_atom_site_occupancy") {
            let occ = row[i].number()?;
            ensure!(occ > 0. && occ <= 1., SITE);
        }
        let [x, y, z] = coords.map(|i| row[i].number());
        let xyz = [x?, y?, z?].map(|v| v.rem_euclid(1.));
        ensure!(
            !positions.iter().any(|p| p.iter().zip(xyz).all(|(a, b)| {
                let d = a - b;
                (d - d.round()).abs() <= 1e-9
            })),
            SITE
        );
        positions.push(xyz);
        let anisotropic = map.contains_key(label);
        if let Some(i) = kind {
            let expected = if anisotropic {
                tensor_type
            } else {
                scalar_type
            };
            ensure!(row[i].text.eq_ignore_ascii_case(expected), SITE);
        }
        // Scope intentionally excludes duplicate Ueq/Beq values even when
        // consistent. A mixed file must explicitly describe the isotropic sites.
        if anisotropic {
            ensure!(scalar.is_none_or(|i| row[i].missing()), SITE);
        } else {
            ensure!(row[scalar.context(SITE)?].number()? >= 0., SITE);
        }
    }
    ensure!(map.keys().all(|label| names.contains(label.as_str())), SITE);
    Ok(())
}

#[derive(Clone, Copy)]
struct Table<'a> {
    names: &'a [Token],
    data: &'a [Token],
}
impl Table<'_> {
    fn column(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|t| t.text == name)
    }
    fn only(&self, a: &str, b: &str) -> Result<Option<usize>> {
        let (a, b) = (self.column(a), self.column(b));
        ensure!(a.is_none() || b.is_none(), SITE);
        Ok(a.or(b))
    }
    fn rows(&self) -> impl ExactSizeIterator<Item = &[Token]> {
        self.data.chunks_exact(self.names.len())
    }
}

fn tables(tokens: &[Token]) -> Result<(Option<Table<'_>>, Option<Table<'_>>)> {
    ensure!(
        tokens.first().is_some_and(|t| t.kind == Kind::Block),
        SYNTAX
    );
    let mut seen = BTreeSet::new();
    let (mut sites, mut tensors) = (None, None);
    let mut i = 1;
    while i < tokens.len() {
        let is_loop = tokens[i].kind == Kind::Loop;
        i += usize::from(is_loop);
        let start = i;
        let (mut site, mut tensor) = (false, false);
        while let Some(t) = tokens.get(i).filter(|t| t.kind == Kind::Tag) {
            let name = t.text.as_str();
            ensure!(seen.insert(name), SYNTAX);
            tensor |= name.starts_with("_atom_site_aniso");
            site |= XYZ.contains(&name)
                || matches!(
                    name,
                    ADP | THERMAL
                        | ISO_U
                        | ISO_B
                        | "_atom_site_label"
                        | "_atom_site_occupancy"
                        | "_atom_site_calc_flag"
                );
            i += 1;
            if !is_loop {
                break;
            }
        }
        let names = &tokens[start..i];
        ensure!(!names.is_empty(), SYNTAX);
        ensure!(
            !(tensor && site) && (is_loop || !(tensor || site)),
            UNSUPPORTED
        );
        let start = i;
        while tokens
            .get(i)
            .is_some_and(|t| matches!(t.kind, Kind::Bare | Kind::Quoted | Kind::Text))
        {
            i += 1;
            if !is_loop {
                break;
            }
        }
        let data = &tokens[start..i];
        ensure!(
            !data.is_empty() && data.len().is_multiple_of(names.len()),
            SYNTAX
        );
        if tensor || site {
            ensure!(
                data.len() / names.len() <= MAX_SITES,
                "XRD_STRUCTURE_MODEL_LIMIT"
            );
            let dest = if tensor { &mut tensors } else { &mut sites };
            ensure!(dest.replace(Table { names, data }).is_none(), UNSUPPORTED);
        }
    }
    Ok((sites, tensors))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Block,
    Loop,
    Tag,
    Bare,
    Quoted,
    Text,
}
struct Token {
    kind: Kind,
    text: String,
}

impl Token {
    fn missing(&self) -> bool {
        self.kind == Kind::Bare && matches!(self.text.as_str(), "." | "?")
    }
    fn label(&self) -> Result<&str> {
        ensure!(
            self.kind != Kind::Text
                && !matches!(self.text.as_str(), "" | "." | "?")
                && self.text.trim() == self.text,
            SITE
        );
        Ok(&self.text)
    }
    fn number(&self) -> Result<f64> {
        ensure!(self.kind != Kind::Text, NUMBER);
        let value = match self.text.split_once('(') {
            Some((v, su)) => {
                let digits = su.strip_suffix(')').context(NUMBER)?;
                ensure!(
                    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()),
                    NUMBER
                );
                v
            }
            None => &self.text,
        };
        let v = value
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .context(NUMBER)?;
        if v == 0. {
            let mantissa = value.split(['e', 'E']).next().context(NUMBER)?;
            ensure!(!mantissa.bytes().any(|b| matches!(b, b'1'..=b'9')), NUMBER);
        }
        Ok(v)
    }
}

fn tokenize(text: &str) -> Result<Vec<Token>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    ensure!(!text.starts_with("#\\#CIF_2.0"), UNSUPPORTED);
    ensure!(
        !text
            .bytes()
            .any(|b| b.is_ascii_control() && !matches!(b, b'\n' | b'\r' | b'\t')),
        SYNTAX
    );
    let mut out = Vec::new();
    let mut push = |kind, s: &str| -> Result<()> {
        ensure!(out.len() < MAX_TOKENS, "XRD_STRUCTURE_INPUT_LIMIT");
        let text = if kind == Kind::Tag {
            s.to_ascii_lowercase().replace('.', "_")
        } else {
            s.to_owned()
        };
        out.push(Token { kind, text });
        Ok(())
    };
    let mut lines = text.split(['\r', '\n']);
    while let Some(mut line) = lines.next() {
        if line.starts_with(';') {
            let end = lines.find(|v| v.starts_with(';')).context(SYNTAX)?;
            line = &end[1..];
            ensure!(
                line.is_empty() || line.as_bytes()[0].is_ascii_whitespace(),
                SYNTAX
            );
            push(Kind::Text, "")?;
        } else {
            ensure!(!line.trim().eq_ignore_ascii_case("end"), UNSUPPORTED);
        }
        loop {
            line = line.trim_ascii_start();
            if line.is_empty() || line.starts_with('#') {
                break;
            }
            let first = line.as_bytes()[0];
            if matches!(first, b'\'' | b'"') {
                // In CIF 1.1 an embedded matching quote does not close the
                // value unless it is followed by whitespace or end of line.
                let bytes = line.as_bytes();
                let end = (1..bytes.len())
                    .find(|&i| {
                        bytes[i] == first && bytes.get(i + 1).is_none_or(u8::is_ascii_whitespace)
                    })
                    .context(SYNTAX)?;
                push(Kind::Quoted, &line[1..end])?;
                line = &line[end + 1..];
                continue;
            }
            let n = line
                .bytes()
                .position(|b| b.is_ascii_whitespace())
                .unwrap_or(line.len());
            let word = &line[..n];
            let lower = word.to_ascii_lowercase();
            let kind = if first == b'_' {
                Kind::Tag
            } else if lower == "loop_" {
                Kind::Loop
            } else if lower.starts_with("data_") {
                Kind::Block
            } else {
                ensure!(
                    !lower.starts_with("save_") && !matches!(lower.as_str(), "stop_" | "global_"),
                    UNSUPPORTED
                );
                Kind::Bare
            };
            push(kind, word)?;
            line = &line[n..];
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    const TENSORS: &str = "loop_
_atom_site_aniso_label
_atom_site_aniso_U_12
_atom_site_aniso_U_22
_atom_site_aniso_U_11
_atom_site_aniso_U_13
_atom_site_aniso_U_33
_atom_site_aniso_U_23
'O1' -0.003(4) .021 0.02 .004 .022 0
C1 0 .025 .012 0 .013 .001
";
    const SITES: &str = "loop_
_atom_site_label
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_U_iso_or_equiv
C1 0 0 0 .
H 0.3 0.1 0.4 0.015
\"O1\" 0.21 0.19 .51 ?
";

    fn read(a: &str, b: &str) -> Result<BTreeMap<String, [f64; 6]>> {
        read_u(&format!("data_demo\n{a}\n{b}\n"))
    }

    #[test]
    fn exact_label_join_in_any_order_skips_comments_quoted_tags_and_text_fields() {
        let header = "data_test\r\n# _atom_site_aniso_U_11 12\r\n_title\r\n; text\r\nloop_\r\n_atom_site_aniso_label\r\n;\r\n_test 'O''Neil _atom_site_aniso_B_11'\r\n";
        let map = read_u(&format!("{header}{TENSORS}{SITES}")).unwrap();
        assert_eq!(map.len(), 2);
        assert_eq!(map["C1"], [0.012, 0.025, 0.013, 0., 0., 0.001]);
        assert_eq!(map["O1"], [0.02, 0.021, 0.022, -0.003, 0.004, 0.]);
        assert_eq!(read(SITES, TENSORS).unwrap(), map);
        assert_eq!(read(SITES, &TENSORS.replace("_U_", "_u_")).unwrap(), map);
        assert!(read_u(&format!("{header}{SITES}")).unwrap().is_empty());
    }

    #[test]
    fn converts_whole_b_loop_including_cross_terms_but_never_mixes_units() {
        let b = TENSORS.replace("_U_", "_B_");
        let u = read(&b, SITES).unwrap();
        let k = 8. * std::f64::consts::PI.powi(2);
        for (converted, v) in u["O1"].iter().zip([0.02, 0.021, 0.022, -0.003, 0.004, 0.]) {
            assert!((converted * k - v).abs() < 1e-16);
        }
        assert!(read(&TENSORS.replacen("_U_", "_B_", 1), SITES).is_err());
        assert!(read(&format!("{TENSORS}{b}"), SITES).is_err());
    }

    #[test]
    fn rejects_invalid_tensors_and_duplicate_or_unlinked_rows() {
        for bad in [
            TENSORS.replace("_U_13", "_U_12"),
            TENSORS.replace("_U_13", "_beta_13"),
            TENSORS.replace("_U_13", ".U[1][3]"),
            TENSORS.replace("C1", "c1"),
            TENSORS.replace("C1", "O1"),
            TENSORS.replace(".004", "?"),
            TENSORS.replace(".004", "'?'"),
            TENSORS.replace(".004", "1e309"),
            TENSORS.replace(".004", "NaN"),
            TENSORS.replace(".004", "1e-9999"),
            TENSORS.replace("0.003(4)", "0.003(x)"),
            TENSORS.replace("0.003(4)", "0.003(4)e2"),
            TENSORS.replace(".004", "0.04"),
            TENSORS.replace(".012", "0"),
            TENSORS.replace(".013 .001", ".013"),
            TENSORS.replace("_atom_site_aniso_label", "_atom_site_label"),
            format!("{TENSORS}_atom_site_aniso_b_11 0.01"),
            format!("{TENSORS}data_other\n"),
            "_atom_site_aniso_U_11 0.01".into(),
            "_atom_site.aniso_U[1][1] 0.01".into(),
        ] {
            assert!(read(&bad, SITES).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_inconsistent_atom_loop_and_implicit_fallback_to_scalar_b() {
        for sites in [
            SITES.replace("H 0.3", "C1 0.3"),
            SITES.replace("_atom_site_fract_x", "_other"),
            SITES.replace("_atom_site_label", "_other"),
            SITES.replace(".51 ?", ".51 0.003"),
            SITES.replace(".51 ?", ".51 '?'"),
            SITES.replace("0.015", "?"),
            SITES.replace("0.015", "-0.1"),
            SITES.replace("0.015", "NaN"),
            SITES.replace("0.21", "oops"),
            SITES.replace("0.21 0.19 .51", "0 0 0"),
            SITES.replace("0.21 0.19 .51", "0 1 -1"),
            format!("{SITES}\n_atom_site_adp_type Uani"),
            format!("{SITES}\n_atom_site_B_iso_or_equiv 0.1"),
        ] {
            assert!(read(TENSORS, &sites).is_err(), "{sites}");
        }
        let typed = SITES
            .replace("_atom_site_label", "_atom_site_adp_type\n_atom_site_label")
            .replace("C1 ", "Uani C1 ")
            .replace("H ", "Uiso H ")
            .replace("\"O1\"", "Uani O1");
        assert!(read(TENSORS, &typed).is_ok());
        assert!(read("", &typed).is_err());
        assert!(read(TENSORS, &typed.replace("Uani", "Uiso")).is_err());
        assert!(read(TENSORS, &typed.replace("Uani", "Bani")).is_err());
    }

    #[test]
    fn refuses_unsupported_lexical_forms_and_excess_input() {
        assert!(read_u(&"x".repeat(MAX_CIF_BYTES + 1)).is_err());
        assert!(read(&format!("{}{}", TENSORS, "x ".repeat(MAX_TOKENS)), SITES).is_err());
        for malformed in [
            "_tag 'oops\n",
            "_tag\n;missing end\n",
            "save_frame\n",
            "global_\n",
            "stop_\n",
            "END\n",
        ] {
            assert!(read(&format!("{TENSORS}{malformed}"), SITES).is_err());
        }
        assert!(read_u(&format!("#\\#CIF_2.0\ndata_x\n{SITES}{TENSORS}")).is_err());
    }

    #[test]
    fn rejects_roundoff_pseudopositive_and_lexer_mismatch() {
        for v in ["0.010", "0.011", "0.017", "0.018", "0.023", "0.026"] {
            let singular = TENSORS.replace(
                "C1 0 .025 .012 0 .013 .001",
                &format!("C1 {v} {v} {v} 0 .013 0"),
            );
            assert!(read(&singular, SITES).is_err(), "singular {v}");
        }
        let hidden = "_unused value\u{000b}_atom_site_aniso_U_12 1";
        assert!(read(hidden, SITES).is_err());
    }

    #[test]
    fn reads_all_tensor_sites_without_a_scalar_column_and_matches_retained_labels() {
        let header = "data_test
_cell_length_a 7
_cell_length_b 8
_cell_length_c 9
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
loop_
_space_group_symop_operation_xyz
x,y,z
-x,-y,-z
";
        let sites = SITES
            .replace("_atom_site_U_iso_or_equiv\n", "")
            .replace("0 0 0 .", "0.1 0.2 0.3")
            .replace("H 0.3 0.1 0.4 0.015\n", "")
            .replace(".51 ?", ".51");
        let text = format!("{header}{TENSORS}{sites}");
        let parsed = |text| cifmi::read_cif_str(text, &cifmi::CifOptions::default()).unwrap();
        assert_eq!(read_u(&text).unwrap().len(), 2);
        check_labels(&text, &parsed(&text)).unwrap();
        let other = text.replace("C1", "C2");
        assert!(check_labels(&text, &parsed(&other)).is_err());

        // The extra isotropic C at the inversion image can be collapsed by
        // cifmi while every tensor label still appears in the retained model.
        let merged = format!(
            "{header}{TENSORS}{}C2 0.9 0.8 0.7 0.01\n",
            SITES.replace("0 0 0 .", "0.1 0.2 0.3 .")
        );
        assert_eq!(read_u(&merged).unwrap().len(), 2);
        let reduced = parsed(&merged);
        assert!(reduced.sites.len() < 4);
        assert!(check_labels(&merged, &reduced).is_err());
    }
}
