use apio_xrd::rmrsln::{self, replay_preview::preview_v1};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::{Cursor, Write};
use std::process::{Command, Stdio};
use zip::{ZipWriter, write::SimpleFileOptions};

const BRANCH: &str = "0/1";

fn archive(ka2_eliminated: bool) -> Vec<u8> {
    let tree = r#"<RootNode version="1.0.1.0"><TreeNodes><TreeNode>
        <NodeText>Private label</NodeText><TreeNodes><TreeNode>
        <NodeObjectType>Rigaku.MeasuredProfileNode</NodeObjectType>
        </TreeNode></TreeNodes></TreeNode></TreeNodes></RootNode>"#;
    let mut raw = String::new();
    let mut peaks = String::new();
    for i in 0..40 {
        let x = (10. + i as f64 / 10.).next_up();
        raw.push_str(&format!("{x} 201.25 {}\n", i + 1));
        peaks.push_str(&format!("{x} {}\n", (2. + i as f64 / 10.).next_down()));
    }
    let curve = format!(
        "<Profile><NumberOfPoints>40</NumberOfPoints><NumberOfValues>1</NumberOfValues><Points>{peaks}</Points></Profile>"
    );
    let row = |location, area| {
        format!(
            "<DiffractionDetail>
        <Location><Value>{location}</Value></Location>
        <Dvalue><Value>7.72</Value></Dvalue><FWHM><Value>0.34</Value></FWHM>
        <Asymmetry><Value>0.68</Value></Asymmetry>
        <EtaL><Value>-0.34</Value></EtaL><EtaH><Value>0.98</Value></EtaH>
        <IntensityObs><Value>{area}</Value></IntensityObs>
        </DiffractionDetail>"
        )
    };
    let xml = format!(
        r#"<NodeContent version="2.0.0.0">
      <MeasuredProfile><Ka2Eliminated>{ka2_eliminated}</Ka2Eliminated><RawProf>
        <Profile><NumberOfPoints>40</NumberOfPoints><NumberOfValues>2</NumberOfValues>
        <Points>{raw}</Points></Profile></RawProf>
        <DataHeader><ScanInformation><PositionUnit>deg</PositionUnit>
        <IntensityUnit>counts</IntensityUnit><AxisName>TwoThetaTheta</AxisName>
        </ScanInformation></DataHeader></MeasuredProfile>
      <WPPF><ProfileModelType>PSEUDO_VOIGT</ProfileModelType>
        <DoneAutoWPPFRefinement>true</DoneAutoWPPFRefinement>{curve}</WPPF>
      <PDInstrumentModel><Optics><WaveType>KAlpha</WaveType><Target>Cu</Target>
        <WavelengthKa1>1.5406</WavelengthKa1><WavelengthKa2>1.5444</WavelengthKa2>
        <Ka12Ratio>0.497</Ka12Ratio></Optics>
        <AngleCorrection><Type>SHIFT_AXIAL_DISPLACE</Type><Params>
        <RPRefinableParam><Value>-0.042</Value></RPRefinableParam>
        <RPRefinableParam><Value>0</Value></RPRefinableParam>
        <RPRefinableParam><Value>0</Value></RPRefinableParam>
        </Params></AngleCorrection></PDInstrumentModel>
      <PDSample><PhaseArray><Phase><Initialized>true</Initialized>
        <WPFModelWPD>true</WPFModelWPD><WPDRefined>true</WPDRefined>
        <ModelType>PATTERN</ModelType><SizeStrainMethod>NONE</SizeStrainMethod>
        <ProfileModel><Type>PSEUDO_VOIGT</Type></ProfileModel><WPFProfile>{curve}</WPFProfile>
        <DiffractionArray>{}{}</DiffractionArray>
      </Phase></PhaseArray></PDSample>
    </NodeContent>"#,
        row(12., 1.),
        row(17., 0.)
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in [("0Tree.xml", tree), ("0/1/2/2.xml", xml.as_str())] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

// Independent client serialization; this tests dispatch as well as the frame.
fn packet(archive: &[u8], branch: &str, hash: &str) -> Vec<u8> {
    let mut out = b"APRV".to_vec();
    out.extend_from_slice(&1u32.to_le_bytes());
    out.extend_from_slice(&(branch.len() as u32).to_le_bytes());
    out.extend_from_slice(&(archive.len() as u32).to_le_bytes());
    out.extend_from_slice(hash.as_bytes());
    out.extend_from_slice(branch.as_bytes());
    out.extend_from_slice(archive);
    out
}

fn run(frame: &[u8]) -> (bool, String) {
    let mut worker = Command::new(env!("CARGO_BIN_EXE_apio-xrd"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    worker.stdin.take().unwrap().write_all(frame).unwrap();
    let output = worker.wait_with_output().unwrap();
    (
        output.status.success(),
        String::from_utf8(output.stdout).unwrap(),
    )
}

fn refused(frame: &[u8], code: &str) {
    let (ok, text) = run(frame);
    assert!(!ok && text.lines().eq([format!("E{code}")]), "{text}");
}

#[test]
fn aprv_replays_the_selected_original_archive_with_exact_grid_and_signed_diagnostics() {
    let bytes = archive(false);
    let hash = digest(&bytes);
    let expected = preview_v1(&bytes, BRANCH, &hash).unwrap();
    let (ok, text) = run(&packet(&bytes, BRANCH, &hash));
    assert!(ok, "{text}");
    let result: Value = serde_json::from_str(text.strip_prefix('R').unwrap()).unwrap();
    assert_eq!(result.as_object().unwrap().len(), 19);
    assert_eq!(result["version"], 1);
    assert_eq!(result["method"], "archived-signed-eq17-obs-doublet-t0-v1");
    assert_eq!(result["branch_id"], BRANCH);
    assert_eq!(result["archive_sha256"], hash);
    assert_eq!(result["request_sha256"], expected.replay.request_sha256);
    // Compare serialized arrays directly. No lossy JSON parser round trip.
    for (name, values) in [
        ("x_deg", &expected.x_deg),
        ("archived_peaks", &expected.archived_peaks),
        ("projected", &expected.replay.projected),
    ] {
        let exact = serde_json::to_string(values).unwrap();
        assert!(text.contains(&format!("\"{name}\":{exact}")));
    }
    for (name, value) in [
        ("weighted_rel_pct", expected.replay.weighted_rel_pct),
        ("max_abs_error", expected.replay.max_abs_error),
    ] {
        assert!(text.contains(&format!(
            "\"{name}\":{}",
            serde_json::to_string(&value).unwrap()
        )));
    }
    assert_eq!(result["max_point_index"], expected.replay.max_point_index);
    assert_eq!(result["points"], 40);
    assert_eq!(result["rows"], 2);
    assert_eq!(result["out_of_domain_eta_rows"], 2);
    assert_eq!(result["negative_eta_rows"], 2);
    assert_eq!(result["zero_area_rows"], 1);
    assert_eq!(result["outside_grid_rows"], 1);
    assert!(expected.replay.negative_points > 0);
    assert_eq!(result["negative_points"], expected.replay.negative_points);
    assert_eq!(
        result["negative_line_terms"],
        expected.replay.negative_line_terms
    );
    assert!(!text.contains("Private label"));
}

#[test]
fn aprv_never_falls_back_to_catalog_import_or_substitutes_a_stale_source() {
    let bytes = archive(false);
    let hash = digest(&bytes);
    refused(&packet(&bytes, "", &hash), "RMRS_REPLAY_BRANCH");
    refused(&packet(&bytes, "0/9", &hash), "RMRS_BRANCH");
    let other = archive(true);
    refused(&packet(&other, BRANCH, &hash), "RMRS_REPLAY_STALE");
    refused(
        &packet(&other, BRANCH, &digest(&other)),
        "RMRS_REPLAY_UNSUPPORTED",
    );
    // APRM is still a catalog request when no branch is given.
    let (ok, text) = run(&rmrsln::frame(&bytes, None).unwrap());
    assert!(ok);
    let catalog: Value = serde_json::from_str(text.strip_prefix('R').unwrap()).unwrap();
    assert!(catalog["selected"].is_null());
    assert_eq!(catalog["branches"][0]["id"], BRANCH);
    assert!(catalog.get("projected").is_none());
}

#[test]
fn aprv_exact_lengths_version_and_lowercase_identity_are_enforced_by_both_peers() {
    use rmrsln::replay_wire::frame_v1;
    let bytes = archive(false);
    let hash = digest(&bytes);
    let valid = packet(&bytes, BRANCH, &hash);
    assert_eq!(frame_v1(&bytes, BRANCH, &hash).unwrap(), valid);

    for branch in [
        "",
        "/",
        "0//1",
        "0/",
        "/0",
        "005",
        "../x",
        "0/١",
        &"1".repeat(513),
    ] {
        assert!(frame_v1(&bytes, branch, &hash).is_err());
        refused(&packet(&bytes, branch, &hash), "RMRS_REPLAY_BRANCH");
    }
    for hash in ["A".repeat(64), "z".repeat(64), "\0".repeat(64)] {
        assert!(frame_v1(&bytes, BRANCH, &hash).is_err());
        refused(&packet(&bytes, BRANCH, &hash), "RMRS_REPLAY_SHA256");
    }
    assert!(frame_v1(&bytes, BRANCH, &hash[..63]).is_err());
    assert!(frame_v1(&[], BRANCH, &hash).is_err());
    assert!(frame_v1(&vec![0; rmrsln::MAX_ARCHIVE + 1], BRANCH, &hash).is_err());
    for (offset, number, code) in [
        (4, 2u32, "RMRS_REPLAY_VERSION"),
        (8, u32::MAX, "RMRS_REPLAY_BRANCH"),
        (12, u32::MAX, "RMRS_REPLAY_LIMIT"),
        (12, 0, "RMRS_REPLAY_LIMIT"),
        (12, bytes.len() as u32 + 1, "RMRS_REPLAY_FRAME"),
        (12, bytes.len() as u32 - 1, "RMRS_REPLAY_FRAME"),
    ] {
        let mut bad = valid.clone();
        bad[offset..offset + 4].copy_from_slice(&number.to_le_bytes());
        refused(&bad, code);
    }
    for length in [4, 75, 80, 81, valid.len() - 1] {
        refused(&valid[..length], "RMRS_REPLAY_FRAME");
    }
    let mut bad = valid.clone();
    bad.push(0);
    refused(&bad, "RMRS_REPLAY_FRAME");
    let mut bad = valid;
    bad[80] = 0xff;
    refused(&bad, "RMRS_REPLAY_BRANCH");
}

#[test]
fn malformed_binary_never_places_payload_or_parser_detail_on_the_error_channel() {
    let bad = b"not a zip\nR{payload}";
    refused(&packet(bad, BRANCH, &digest(bad)), "RMRS_ZIP");
}
