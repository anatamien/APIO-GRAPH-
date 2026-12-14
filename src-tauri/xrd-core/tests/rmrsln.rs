use apio_xrd::rmrsln;
use std::io::{Cursor, Write};
use zip::{ZipWriter, write::SimpleFileOptions};
fn archive(version: &str, points: &str) -> Vec<u8> {
    archive_with_scan(version, points, 40, "<PositionUnit>deg</PositionUnit>", "")
}
fn archive_with_scan(version: &str, points: &str, n: usize, scan: &str, extra: &str) -> Vec<u8> {
    let tree = r#"<RootNode version="1.0.1.0"><NodeText>Synthetic</NodeText><TreeNodes><TreeNode><NodeText>Branch α</NodeText><TreeNodes><TreeNode><NodeText>Measured</NodeText><NodeObjectType>Rigaku.MeasuredProfileNode</NodeObjectType><TreeNodes/></TreeNode><TreeNode><NodeText>Fit</NodeText><TreeNodes/></TreeNode></TreeNodes></TreeNode></TreeNodes></RootNode>"#;
    let measured = format!(
        r#"<NodeContent version="{version}"><MeasuredProfile><Smoothed>false</Smoothed><RawProf><Profile><NumberOfPoints>{n}</NumberOfPoints><NumberOfValues>2</NumberOfValues><Points>{points}</Points></Profile></RawProf><DataHeader><HWConfigurations><XrayGenerator><WaveType>Ka1</WaveType><WavelengthKalpha1>1.540593</WavelengthKalpha1></XrayGenerator></HWConfigurations><ScanInformation>{scan}<AxisName>TwoTheta</AxisName><IntensityUnit>counts</IntensityUnit></ScanInformation></DataHeader></MeasuredProfile>{extra}</NodeContent>"#
    );
    let fit = r#"<NodeContent version="2.0.0.0"><WPPF RootUnit="degrees"><ProfileModelType>PSEUDO_VOIGT</ProfileModelType><Rwp>0.042</Rwp><Macros><Unknown>never execute</Unknown></Macros></WPPF></NodeContent>"#;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in [
        ("0Tree.xml", tree),
        ("0/1/2/2.xml", measured.as_str()),
        ("0/1/3/3.xml", fit),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
fn points() -> String {
    (0..40)
        .map(|i| {
            format!(
                "{}\t{}\t{}\n",
                10. + i as f64 / 10.,
                100. + i as f64,
                1.2345678901234567
            )
        })
        .collect()
}
#[test]
fn selects_exact_branch_and_keeps_stored_sigma_without_reweighting() {
    let bytes = archive("2.0.0.0", &points());
    let catalog = rmrsln::read(&bytes, None).unwrap();
    assert_eq!(catalog.branches.len(), 1);
    assert_eq!(catalog.branches[0].id, "0/1");
    assert_eq!(catalog.branches[0].name, "Branch α");
    assert!(catalog.selected.is_none());
    let branch = rmrsln::read(&bytes, Some("0/1")).unwrap().selected.unwrap();
    assert_eq!(branch.measurement.x[39], 13.9);
    assert_eq!(branch.measurement.y[39], 139.);
    assert_eq!(
        branch.measurement.sigma.as_ref().unwrap()[0].to_bits(),
        1.2345678901234567_f64.to_bits()
    );
    assert_eq!(branch.settings["WPPF/Rwp[0]"], "0.042");
    assert_eq!(branch.settings["WPPF/@RootUnit"], "degrees");
    assert!(
        branch
            .report
            .iter()
            .any(|r| r.path == "WPPF/Macros" && r.status == "unsupported")
    );
    assert!(rmrsln::read(&bytes, Some("0/9")).is_err());
}
#[test]
fn preserves_nonmonotone_and_processed_data_as_archive_with_visible_diagnostics() {
    let bytes = archive("2.0.0.0", &points().replacen("10.1\t", "9.9\t", 1));
    let b = rmrsln::read(&bytes, Some("0/1")).unwrap().selected.unwrap();
    assert_eq!(b.measurement.x[1], 9.9);
    assert!(b.report.iter().any(|r| r.path == "MeasuredProfile/grid"));
}
#[test]
fn rejects_unsupported_versions_corrupt_rows_and_external_entities() {
    assert!(rmrsln::read(&archive("9.0.0.0", &points()), Some("0/1")).is_err());
    assert!(
        rmrsln::read(
            &archive("2.0.0.0", &points().replacen("100", "NaN", 1)),
            Some("0/1")
        )
        .is_err()
    );
    assert!(
        rmrsln::read(
            &archive(
                "2.0.0.0",
                &points().lines().take(39).collect::<Vec<_>>().join("\n")
            ),
            Some("0/1")
        )
        .is_err()
    );
}

#[test]
fn binary_frame_is_bounded_and_preserves_a_large_archive_without_json_expansion() {
    let bytes = archive("2.0.0.0", &points());
    let frame = rmrsln::frame(&bytes, Some("0/1")).unwrap();
    let result = rmrsln::read_frame(&frame[4..]).unwrap();
    assert_eq!(result.selected.unwrap().measurement.x.len(), 40);
    assert!(rmrsln::read_frame(&frame[4..frame.len() - 10]).is_err());
    assert!(rmrsln::frame(&bytes, Some("../secret")).is_err());
}

#[test]
fn rejects_xml_entities_and_unsafe_archive_members() {
    fn bad(name: &str, text: &str) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
        zip.finish().unwrap().into_inner()
    }
    let entity = "<!DOCTYPE RootNode [<!ENTITY file SYSTEM \"file:///C:/never-read\">]><RootNode version=\"1.0.1.0\">&file;</RootNode>";
    assert!(rmrsln::read(&bad("0Tree.xml", entity), None).is_err());
    assert!(rmrsln::read(&bad("../0Tree.xml", "<RootNode/>"), None).is_err());
}

#[test]
fn repeated_parameter_sections_keep_their_own_archive_identity() {
    let input = archive("2.0.0.0", &points());
    let mut source = zip::ZipArchive::new(Cursor::new(input)).unwrap();
    let mut target = ZipWriter::new(Cursor::new(Vec::new()));
    for i in 0..source.len() {
        let mut file = source.by_index(i).unwrap();
        let name = file.name().to_owned();
        let mut text = String::new();
        std::io::Read::read_to_string(&mut file, &mut text).unwrap();
        if name == "0/1/3/3.xml" {
            text = text.replace(
                "</NodeContent>",
                "<WPPF><Rwp>0.7</Rwp></WPPF></NodeContent>",
            );
        }
        target
            .start_file(name, SimpleFileOptions::default())
            .unwrap();
        target.write_all(text.as_bytes()).unwrap();
    }
    let b = rmrsln::read(&target.finish().unwrap().into_inner(), Some("0/1"))
        .unwrap()
        .selected
        .unwrap();
    assert_eq!(b.settings["WPPF/Rwp[0]"], "0.042");
    assert_eq!(b.settings["WPPF#2/Rwp[0]"], "0.7");
}

const RANGE: &str = "rmrs.headerRangeInfo";
const STEP: &str = "rmrs.headerStepInfo";
const COUNT: &str = "rmrs.headerInfo";
const STALE: &str = "<PositionUnit>deg</PositionUnit><Start>10.0000</Start><Stop>100.0000</Stop><Step>0.0100</Step><UnequalySpaced>false</UnequalySpaced><DataCount>9001</DataCount>";

fn select(scan: &str, points: &str, extra: &str) -> rmrsln::Branch {
    let bytes = archive_with_scan("2.0.0.0", points, points.lines().count(), scan, extra);
    rmrsln::read(&bytes, Some("0/1")).unwrap().selected.unwrap()
}

fn messages(scan: &str, points: &str) -> Vec<String> {
    select(scan, points, "")
        .report
        .into_iter()
        .filter(|r| r.detail.starts_with("rmrs.header"))
        .map(|r| r.detail)
        .collect()
}

fn rounded(n: usize, x: impl Fn(usize) -> f64) -> String {
    (0..n)
        .map(|i| format!("{:.4} {} 1.2345678901234567\n", x(i), i + 10))
        .collect()
}

#[test]
fn nominal_header_does_not_replace_exact_points_or_suppress_the_count_note() {
    let rows = rounded(5275, |i| {
        5. + i as f64 * 0.014221388 + if i == 100 { 0.0133 } else { 0. }
    });
    let branch = select(STALE, &rows, "");
    let notes: Vec<_> = branch
        .report
        .iter()
        .filter(|r| r.detail.starts_with("rmrs.header"))
        .collect();
    assert_eq!(
        notes.iter().map(|r| r.detail.as_str()).collect::<Vec<_>>(),
        [COUNT, RANGE, STEP]
    );
    assert!(
        notes
            .iter()
            .all(|r| r.status == "archive" && r.path.starts_with("MeasuredProfile/"))
    );
    assert_eq!(
        notes
            .iter()
            .map(|r| &r.path)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
    assert_eq!(
        branch.settings["MeasuredProfile/DataHeader/ScanInformation/Step[0]"],
        "0.0100"
    );
    let stored = branch.measurement;
    assert!(!stored.processed);
    assert_eq!(stored.x.len(), 5275);
    for (i, row) in rows.lines().enumerate() {
        let expected = row
            .split_whitespace()
            .map(|s| s.parse::<f64>().unwrap().to_bits())
            .collect::<Vec<_>>();
        assert_eq!(
            [
                stored.x[i].to_bits(),
                stored.y[i].to_bits(),
                stored.sigma.as_ref().unwrap()[i].to_bits()
            ],
            expected.as_slice()
        );
    }
}

#[test]
fn tolerates_rounded_display_and_unattained_final_step() {
    let rows = rounded(40, |i| 10.00004 + 0.01424 * i as f64);
    // 10.5554 is measured; 10.569 is just short of the next nominal sample.
    for stop in ["10.5554", "10.555", "10.5690"] {
        let scan = format!(
            "<PositionUnit>Degree</PositionUnit><Start>10.000</Start><Stop>{stop}</Stop><Step>1.42E-2</Step><UnequalySpaced>false</UnequalySpaced>"
        );
        assert_eq!(messages(&scan, &rows), Vec::<String>::new());
    }
}

#[test]
fn range_and_step_are_independent_and_irregular_scans_have_no_fixed_step_claim() {
    let rows = rounded(40, |i| 10. + 0.01422 * i as f64);
    let step =
        "<PositionUnit>°</PositionUnit><Step>0.0100</Step><UnequalySpaced>false</UnequalySpaced>";
    assert_eq!(messages(step, &rows), [STEP]);
    assert_eq!(
        messages(&format!("{step}<Start>bad</Start><Stop>100</Stop>"), &rows),
        [STEP]
    );
    let range = "<PositionUnit>DEGREES</PositionUnit><Start>10.0000</Start><Stop>100.0000</Stop>";
    assert_eq!(messages(range, &rows), [RANGE]);
    assert_eq!(
        messages(
            &format!("{range}<Step>NaN</Step><UnequalySpaced>false</UnequalySpaced>"),
            &rows
        ),
        [RANGE]
    );
    assert_eq!(
        messages(&STALE.replace("false", "true"), &rows),
        [COUNT, RANGE]
    );
    let mixed = rounded(40, |i| 10. + 0.01422 * i as f64 + (i % 2) as f64 * 0.003);
    assert_eq!(messages(STALE, &mixed), [COUNT, RANGE]);
}

#[test]
fn ambiguous_missing_nonangular_or_invalid_values_never_add_a_grid_claim() {
    let rows = rounded(40, |i| 10. + 0.01422 * i as f64);
    for from in [
        "",
        "<PositionUnit>rad</PositionUnit>",
        "<PositionUnit>deg</PositionUnit><PositionUnit>deg</PositionUnit>",
    ] {
        assert_eq!(
            messages(
                &STALE.replace("<PositionUnit>deg</PositionUnit>", from),
                &rows
            ),
            [COUNT]
        );
    }
    for scan in [
        "",
        "<PositionUnit>deg</PositionUnit>",
        "<PositionUnit>deg</PositionUnit><Start>20</Start><Stop>1</Stop><Step>0</Step><UnequalySpaced>false</UnequalySpaced>",
        "<PositionUnit>deg</PositionUnit><Start>4</Start><Start>5</Start><Stop>110</Stop><Step>0.0100</Step><UnequalySpaced>?</UnequalySpaced>",
    ] {
        assert!(messages(scan, &rows).is_empty());
    }
    assert_eq!(
        messages(STALE, &rows.replacen("10.0142", "10.0000", 1)),
        [COUNT]
    );
    assert_eq!(
        messages(STALE, &rows.replacen("10.0000", "-1.0000", 1)),
        [COUNT]
    );
}

#[test]
fn adding_advisories_does_not_spend_the_reader_section_budget() {
    let rows = rounded(40, |i| 10. + 0.01422 * i as f64);
    let b = select(STALE, &rows, &"<Note/>".repeat(124));
    assert!(b.report.iter().any(|r| r.detail == RANGE));
    assert!(b.report.iter().any(|r| r.detail == STEP));
    assert!(b.report.len() <= 256);
}
