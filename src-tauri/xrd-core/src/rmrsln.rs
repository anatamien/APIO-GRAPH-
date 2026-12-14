//! Versioned archive import. Vendor parameters and curves remain archived views.
mod header_grid;
pub mod replay_input;
pub mod replay_preview;
pub mod replay_wire;
use anyhow::{Context, Result, ensure};
use roxmltree::{Document, Node};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    io::{Cursor, Read},
};
use zip::ZipArchive;

pub const MAX_ARCHIVE: usize = 64 * 1024 * 1024;
const MAX_EXPANDED: u64 = 128 * 1024 * 1024;
#[derive(Serialize)]
pub struct Project {
    pub version: u8,
    pub archive_sha256: String,
    pub branches: Vec<BranchInfo>,
    pub selected: Option<Branch>,
}
#[derive(Serialize)]
pub struct BranchInfo {
    pub id: String,
    pub name: String,
}
#[derive(Serialize)]
pub struct Branch {
    pub id: String,
    pub name: String,
    pub measurement: Measurement,
    pub curves: Vec<Curve>,
    pub settings: BTreeMap<String, String>,
    pub report: Vec<Item>,
}
#[derive(Serialize)]
pub struct Measurement {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub sigma: Option<Vec<f64>>,
    pub radiation: Option<crate::scan::Radiation>,
    pub x_unit: String,
    pub y_unit: String,
    pub processed: bool,
}
#[derive(Serialize)]
pub struct Curve {
    pub path: String,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
}
#[derive(Serialize)]
pub struct Item {
    pub path: String,
    pub status: &'static str,
    pub detail: String,
}
fn item(path: &str, status: &'static str, detail: &str) -> Item {
    Item {
        path: path.into(),
        status,
        detail: detail.into(),
    }
}
fn child<'a, 'b>(n: Node<'a, 'b>, key: &str) -> Option<Node<'a, 'b>> {
    n.children().find(|c| c.has_tag_name(key))
}
fn field<'a>(n: Node<'a, '_>, key: &str) -> Option<&'a str> {
    child(n, key)?.text().map(str::trim)
}
fn required<'a, 'b>(n: Node<'a, 'b>, key: &str) -> Result<Node<'a, 'b>> {
    child(n, key).with_context(|| format!("RMRS_PROFILE: missing {key}"))
}
fn number(s: &str) -> Result<f64> {
    let value: f64 = s.parse().context("RMRS_NUMBER")?;
    ensure!(value.is_finite(), "RMRS_NUMBER");
    Ok(value)
}
fn xml(text: &str) -> Result<Document<'_>> {
    ensure!(
        !text.contains("<!DOCTYPE") && !text.contains("<!ENTITY"),
        "RMRS_XML"
    );
    Document::parse(text).context("RMRS_XML")
}
fn read_member(zip: &mut ZipArchive<Cursor<&[u8]>>, name: &str) -> Result<String> {
    let mut file = zip.by_name(name).context("RMRS_MEMBER")?;
    ensure!(file.size() <= 16 * 1024 * 1024, "RMRS_LIMIT");
    let mut bytes = Vec::new();
    (&mut file)
        .take(16 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 16 * 1024 * 1024, "RMRS_LIMIT");
    Ok(String::from_utf8(bytes)
        .context("RMRS_UTF8")?
        .trim_start_matches('\u{feff}')
        .to_owned())
}
// The supported tree format assigns numeric archive paths in preorder.
fn tree<'a, 'b>(
    node: Node<'a, 'b>,
    parent: &str,
    next: &mut usize,
    entries: &mut Vec<(String, Node<'a, 'b>)>,
) -> Result<()> {
    ensure!(*next < 2048 && node.ancestors().count() < 64, "RMRS_LIMIT");
    let path = if parent.is_empty() {
        next.to_string()
    } else {
        format!("{parent}/{next}")
    };
    *next += 1;
    entries.push((path.clone(), node));
    if let Some(nodes) = child(node, "TreeNodes") {
        for n in nodes.children().filter(|n| n.is_element()) {
            tree(n, &path, next, entries)?;
        }
    }
    Ok(())
}
type Columns = (Vec<f64>, Vec<f64>, Option<Vec<f64>>);
fn profile(n: Node<'_, '_>, sigma: bool) -> Result<Columns> {
    let count: usize = field(n, "NumberOfPoints")
        .context("RMRS_PROFILE")?
        .parse()?;
    let values: usize = field(n, "NumberOfValues")
        .context("RMRS_PROFILE")?
        .parse()?;
    ensure!(
        (1..=crate::MAX_POINTS).contains(&count) && (values == 1 || sigma && values == 2),
        "RMRS_PROFILE"
    );
    let mut x = Vec::with_capacity(count);
    let mut y = Vec::with_capacity(count);
    let mut errors = (values == 2).then(|| Vec::with_capacity(count));
    for row in field(n, "Points")
        .context("RMRS_PROFILE")?
        .lines()
        .filter(|s| !s.trim().is_empty())
    {
        ensure!(x.len() < count, "RMRS_PROFILE");
        let cells = row
            .split_whitespace()
            .map(number)
            .collect::<Result<Vec<_>>>()?;
        ensure!(cells.len() == values + 1, "RMRS_PROFILE");
        x.push(cells[0]);
        y.push(cells[1]);
        if let Some(e) = &mut errors {
            ensure!(cells[2] >= 0., "RMRS_SIGMA");
            e.push(cells[2]);
        }
    }
    ensure!(x.len() == count, "RMRS_PROFILE");
    Ok((x, y, errors))
}
fn snapshot(
    n: Node<'_, '_>,
    path: &str,
    settings: &mut BTreeMap<String, String>,
    budget: &mut usize,
) -> Result<()> {
    ensure!(
        n.ancestors().count() < 64 && settings.len() < 131072 && path.len() <= 4096,
        "RMRS_LIMIT"
    );
    for a in n.attributes() {
        *budget += path.len() + a.name().len() + a.value().len() + 2;
        ensure!(
            *budget <= 16 * 1024 * 1024
                && a.value().len() <= 4096
                && path.len() + a.name().len() + 2 <= 4096
                && settings.len() < 131072,
            "RMRS_LIMIT"
        );
        settings.insert(format!("{path}/@{}", a.name()), a.value().into());
    }
    let children: Vec<_> = n.children().filter(|n| n.is_element()).collect();
    if children.is_empty() {
        let text = n.text().unwrap_or("").trim();
        ensure!(text.len() <= 4096, "RMRS_LIMIT");
        if !text.is_empty() {
            *budget += path.len() + text.len();
            ensure!(*budget <= 16 * 1024 * 1024, "RMRS_LIMIT");
            settings.insert(path.into(), text.into());
        }
    } else {
        let mut counts = BTreeMap::new();
        for c in children {
            let tag = c.tag_name().name();
            // Profile arrays are extracted separately; UI styles are not scientific parameters.
            if [
                "Profile",
                "WPFProfile",
                "RawProf",
                "BlankData",
                "DisplayStyle",
            ]
            .contains(&tag)
            {
                continue;
            }
            let index = counts.entry(tag).or_insert(0);
            let key = format!("{path}/{tag}[{index}]");
            *index += 1;
            snapshot(c, &key, settings, budget)?;
        }
    }
    Ok(())
}
fn curves(n: Node<'_, '_>, path: &str, out: &mut Vec<Curve>) -> Result<()> {
    if let Some(p) = child(n, "Profile").and_then(|p| {
        if child(p, "NumberOfPoints").is_some() {
            Some(p)
        } else {
            child(p, "Profile")
        }
    }) && field(p, "NumberOfPoints") != Some("0")
    {
        ensure!(out.len() < 64, "RMRS_LIMIT");
        let (x, y, _) = profile(p, false)?;
        ensure!(
            out.iter().map(|c| c.x.len()).sum::<usize>() + x.len() <= 1_000_000,
            "RMRS_LIMIT"
        );
        out.push(Curve {
            path: path.into(),
            x,
            y,
        });
    }
    Ok(())
}
fn measurement(n: Node<'_, '_>, report: &mut Vec<Item>) -> Result<Measurement> {
    let raw = required(n, "RawProf")?;
    let (x, y, sigma) = profile(required(raw, "Profile")?, true)?;
    ensure!(x.len() >= 40, "RMRS_PROFILE");
    let header = child(n, "DataHeader");
    let info = header.and_then(|h| child(h, "ScanInformation"));
    let x_unit = info
        .and_then(|i| field(i, "PositionUnit"))
        .unwrap_or("")
        .to_owned();
    let y_unit = info
        .and_then(|i| field(i, "IntensityUnit"))
        .unwrap_or("")
        .to_owned();
    let generator = header
        .and_then(|h| child(h, "HWConfigurations"))
        .and_then(|h| child(h, "XrayGenerator"));
    let radiation = generator
        .and_then(|g| {
            let first = number(field(g, "WavelengthKalpha1")?).ok()?;
            if field(g, "WaveType") != Some("Ka1") {
                return None;
            }
            Some(crate::scan::Radiation {
                wavelengths_a: vec![first],
                relative_intensity: vec![1.],
                source: "RMRSln header Ka1".into(),
            })
        })
        .filter(|r| (0.1..=5.).contains(&r.wavelengths_a[0]));
    if radiation.is_none() {
        report.push(item(
            "MeasuredProfile/radiation",
            "unsupported",
            "rmrs.emissionInfo",
        ));
    }
    let processed = [
        "LPCorrected",
        "AbsorptionCorrected",
        "Smoothed",
        "BGEliminated",
        "KbEliminated",
        "Ka2Eliminated",
    ]
    .iter()
    .any(|key| field(n, key) == Some("true"));
    if processed {
        report.push(item(
            "MeasuredProfile/processing",
            "archive",
            "rmrs.processedInfo",
        ));
    }
    if x.windows(2).any(|p| p[0] >= p[1]) || x.iter().any(|v| !(0. ..180.).contains(v)) {
        report.push(item("MeasuredProfile/grid", "archive", "rmrs.gridInfo"));
    }
    if y.iter().any(|v| *v < 0.) {
        report.push(item(
            "MeasuredProfile/intensity",
            "archive",
            "rmrs.negativeInfo",
        ));
    }
    if let Some(i) = info
        && field(i, "DataCount").is_some_and(|s| s.parse::<usize>().ok() != Some(x.len()))
    {
        report.push(item(
            "MeasuredProfile/DataHeader",
            "archive",
            "rmrs.headerInfo",
        ));
    }
    report.push(item("MeasuredProfile/RawProf", "exact", "rmrs.rawInfo"));
    if sigma.is_some() {
        report.push(item("MeasuredProfile/sigma", "exact", "rmrs.sigmaInfo"));
    }
    Ok(Measurement {
        x,
        y,
        sigma,
        radiation,
        x_unit,
        y_unit,
        processed,
    })
}
pub fn read(bytes: &[u8], branch: Option<&str>) -> Result<Project> {
    ensure!(bytes.len() <= MAX_ARCHIVE, "RMRS_LIMIT");
    let mut zip = ZipArchive::new(Cursor::new(bytes)).context("RMRS_ZIP")?;
    ensure!(zip.len() <= 2048, "RMRS_LIMIT");
    let mut names = HashSet::new();
    let mut expanded = 0_u64;
    for i in 0..zip.len() {
        let file = zip.by_index(i).context("RMRS_ZIP")?;
        let name = file.name();
        ensure!(
            !name.contains('\\')
                && !name.starts_with('/')
                && !name.split('/').any(|p| p == ".." || p == ".")
                && names.insert(name.to_owned()),
            "RMRS_PATH"
        );
        expanded = expanded.checked_add(file.size()).context("RMRS_LIMIT")?;
        ensure!(expanded <= MAX_EXPANDED, "RMRS_LIMIT");
    }
    let text = read_member(&mut zip, "0Tree.xml")?;
    let doc = xml(&text)?;
    let root = doc.root_element();
    ensure!(
        root.has_tag_name("RootNode") && root.attribute("version") == Some("1.0.1.0"),
        "RMRS_VERSION"
    );
    let mut entries = Vec::new();
    tree(root, "", &mut 0, &mut entries)?;
    let mut branches = Vec::new();
    for (path, node) in &entries {
        if child(*node, "TreeNodes").is_some_and(|n| {
            n.children().any(|c| {
                field(c, "NodeObjectType").is_some_and(|s| s.ends_with(".MeasuredProfileNode"))
            })
        }) {
            branches.push(BranchInfo {
                id: path.clone(),
                name: field(*node, "NodeText").unwrap_or(path).into(),
            });
        }
    }
    ensure!(
        !branches.is_empty() && branches.len() <= 64,
        "RMRS_BRANCHES"
    );
    let mut selected = None;
    if let Some(id) = branch {
        let info = branches
            .iter()
            .find(|b| b.id == id)
            .context("RMRS_BRANCH")?;
        let prefix = format!("{id}/");
        let mut measured = None;
        let mut curves_out = Vec::new();
        let mut settings = BTreeMap::new();
        let mut budget = 0;
        let mut report = Vec::new();
        let mut grid_notes = Vec::new();
        let mut section_counts = BTreeMap::new();
        for (path, _) in entries
            .iter()
            .filter(|(p, _)| p.strip_prefix(&prefix).is_some_and(|s| !s.contains('/')))
        {
            let member = format!("{path}/{}.xml", path.rsplit('/').next().unwrap());
            let text = read_member(&mut zip, &member)?;
            let doc = xml(&text)?;
            let content = doc.root_element();
            ensure!(
                content.has_tag_name("NodeContent")
                    && content.attribute("version") == Some("2.0.0.0"),
                "RMRS_VERSION"
            );
            for node in content.children().filter(|n| n.is_element()) {
                ensure!(report.len() < 128, "RMRS_LIMIT");
                let tag = node.tag_name().name();
                match tag {
                    "MeasuredProfile" => {
                        ensure!(measured.is_none(), "RMRS_PROFILE");
                        let profile = measurement(node, &mut report)?;
                        grid_notes = header_grid::warnings(node, &profile.x);
                        measured = Some(profile);
                        for key in [
                            "LPCorrected",
                            "AbsorptionCorrected",
                            "Smoothed",
                            "BGEliminated",
                            "KbEliminated",
                            "Ka2Eliminated",
                        ] {
                            if let Some(value) = field(node, key) {
                                settings.insert(format!("MeasuredProfile/{key}"), value.into());
                            }
                        }
                        if let Some(info) = child(node, "MeasInfo") {
                            for key in ["HasEsd", "ErrorEstimationType"] {
                                if let Some(value) = field(info, key) {
                                    settings.insert(
                                        format!("MeasuredProfile/MeasInfo/{key}"),
                                        value.into(),
                                    );
                                }
                            }
                        }
                        if let Some(header) = child(node, "DataHeader") {
                            if let Some(info) = child(header, "ScanInformation") {
                                snapshot(
                                    info,
                                    "MeasuredProfile/DataHeader/ScanInformation",
                                    &mut settings,
                                    &mut budget,
                                )?;
                            }
                            if let Some(generator) = child(header, "HWConfigurations")
                                .and_then(|h| child(h, "XrayGenerator"))
                            {
                                snapshot(
                                    generator,
                                    "MeasuredProfile/DataHeader/XrayGenerator",
                                    &mut settings,
                                    &mut budget,
                                )?;
                            }
                        }
                    }
                    "WPPF" | "PDSample" | "PDInstrumentModel" => {
                        let count = section_counts.entry(tag.to_owned()).or_insert(0);
                        *count += 1;
                        let section = if *count == 1 {
                            tag.to_owned()
                        } else {
                            format!("{tag}#{count}")
                        };
                        snapshot(node, &section, &mut settings, &mut budget)?;
                        settings.insert(format!("{section}/@archiveMember"), member.clone());
                        report.push(item(&section, "archive", "rmrs.snapshotInfo"));
                        if tag == "PDSample"
                            && let Some(phases) = child(node, "PhaseArray")
                        {
                            for (i, p) in phases.children().filter(|n| n.is_element()).enumerate() {
                                if let Some(c) = child(p, "WPFProfile") {
                                    curves(
                                        c,
                                        &format!("{section}/Phase[{i}]/WPFProfile"),
                                        &mut curves_out,
                                    )?;
                                }
                            }
                        }
                        if tag == "WPPF" {
                            // Preserve vendor curve meanings; no inferred total/residual is synthesized.
                            curves(node, &format!("{section}/Profile"), &mut curves_out)?;
                            if let Some(bg) = child(node, "Background") {
                                curves(bg, &format!("{section}/Background"), &mut curves_out)?;
                            }
                            for key in ["Macros", "Ranges", "IntensityCorrection"] {
                                if child(node, key).is_some() {
                                    report.push(item(
                                        &format!("{section}/{key}"),
                                        "unsupported",
                                        "rmrs.unsupportedInfo",
                                    ));
                                }
                            }
                        }
                    }
                    _ => report.push(item(tag, "unsupported", "rmrs.sectionInfo")),
                }
            }
        }
        let measurement = measured.context("RMRS_PROFILE")?;
        for curve in &curves_out {
            report.push(item(&curve.path, "archive", "rmrs.curveInfo"));
        }
        report.push(item(
            "PDSample/structure",
            "unsupported",
            "rmrs.structureInfo",
        ));
        // Optional notes must not consume the section budget above.
        header_grid::append(&mut report, grid_notes);
        selected = Some(Branch {
            id: id.into(),
            name: info.name.clone(),
            measurement,
            curves: curves_out,
            settings,
            report,
        });
    }
    Ok(Project {
        version: 1,
        archive_sha256: format!("{:x}", Sha256::digest(bytes)),
        branches,
        selected,
    })
}

/// Separate bounded binary frame avoids JSON byte-array expansion for large archives.
pub fn frame(bytes: &[u8], branch: Option<&str>) -> Result<Vec<u8>> {
    let branch = branch.unwrap_or("");
    ensure!(
        bytes.len() <= MAX_ARCHIVE
            && branch.len() <= 512
            && branch.bytes().all(|b| b.is_ascii_digit() || b == b'/'),
        "RMRS_LIMIT"
    );
    let mut out = Vec::with_capacity(bytes.len() + branch.len() + 8);
    out.extend_from_slice(b"APRM");
    out.extend_from_slice(&(branch.len() as u32).to_le_bytes());
    out.extend_from_slice(branch.as_bytes());
    out.extend_from_slice(bytes);
    Ok(out)
}
pub fn read_frame(bytes: &[u8]) -> Result<Project> {
    ensure!(bytes.len() >= 4, "RMRS_FRAME");
    let length = u32::from_le_bytes(bytes[..4].try_into()?) as usize;
    ensure!(length <= 512 && bytes.len() >= 4 + length, "RMRS_FRAME");
    let branch = std::str::from_utf8(&bytes[4..4 + length])?;
    read(&bytes[4 + length..], (!branch.is_empty()).then_some(branch))
}
