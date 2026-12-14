//! Extract exact stored inputs for the separate archive-only WPD diagnostic.
//! No fitting, missing-field substitution, coordinate shifts or file writes.
use super::{Branch, Curve};
use anyhow::{Context, Result, ensure};
use std::collections::{BTreeMap, BTreeSet};

const UNSUPPORTED: &str = "RMRS_REPLAY_UNSUPPORTED";
const GRID: &str = "RMRS_REPLAY_GRID";
const PHASE: &str = "RMRS_REPLAY_PHASE";
const LIMIT: &str = "RMRS_REPLAY_LIMIT";
const BASE: &str = "PDSample/PhaseArray[0]/";
const OPTICS: &str = "PDInstrumentModel/Optics[0]/";

#[derive(Debug)]
pub struct ArchiveReflection {
    pub location_deg: f64,
    pub d_a: f64,
    pub fwhm_deg: f64,
    pub asymmetry: f64,
    pub eta_low: f64,
    pub eta_high: f64,
    pub intensity_obs: f64,
}

#[derive(Debug)]
pub struct ArchivePhase<'a> {
    pub index: usize,
    pub rows: Vec<ArchiveReflection>,
    pub target: &'a [f64],
}

#[derive(Debug)]
pub struct ArchiveReplayInput<'a> {
    pub x_deg: &'a [f64],
    pub sigma: &'a [f64],
    pub target: &'a [f64],
    pub lambda1_a: f64,
    pub lambda2_a: f64,
    pub ka2_over_ka1: f64,
    pub t0_deg: f64,
    pub phases: Vec<ArchivePhase<'a>>,
}

fn at<'a>(s: &'a BTreeMap<String, String>, k: &str) -> Option<&'a str> {
    s.get(k).map(String::as_str)
}

fn num(s: &BTreeMap<String, String>, k: &str) -> Result<f64> {
    let v = at(s, k).with_context(|| format!("{UNSUPPORTED}: {k}"))?;
    let v: f64 = v.parse().with_context(|| format!("{UNSUPPORTED}: {k}"))?;
    ensure!(v.is_finite(), "{UNSUPPORTED}: {k}");
    Ok(v)
}

fn indexed<'a>(path: &'a str, tag: &str) -> Option<(usize, &'a str)> {
    let (idx, tail) = path
        .strip_prefix(tag)?
        .strip_prefix('[')?
        .split_once("]/")?;
    let num: usize = idx.parse().ok()?;
    (num.to_string() == idx).then_some((num, tail))
}

fn curve<'a>(branch: &'a Branch, path: &str, x: &[f64]) -> Result<&'a Curve> {
    let mut found = branch.curves.iter().filter(|curve| curve.path == path);
    let Some(c) = found.next() else {
        anyhow::bail!("{GRID}: {path}");
    };
    ensure!(
        found.next().is_none()
            && c.x.len() == x.len()
            && c.y.len() == x.len()
            && c.y.iter().all(|v| v.is_finite())
            && c.x.iter().zip(x).all(|(a, b)| a.to_bits() == b.to_bits()),
        "{GRID}: {path}"
    );
    Ok(c)
}

/// Collect only an unprocessed, explicit Cu K-alpha doublet WPD branch
/// with zero-only archived shift. Each phase peak curve is already
/// background-free; the stored phase sum must match the overall target.
pub fn extract(branch: &Branch) -> Result<ArchiveReplayInput<'_>> {
    let m = &branch.measurement;
    let s = &branch.settings;
    ensure!(
        !m.processed
            && m.x_unit == "deg"
            && m.y_unit == "counts"
            && [
                (
                    "MeasuredProfile/DataHeader/ScanInformation/AxisName[0]",
                    "TwoThetaTheta"
                ),
                ("MeasuredProfile/Ka2Eliminated", "false"),
                ("WPPF/DoneAutoWPPFRefinement[0]", "true"),
                ("WPPF/ProfileModelType[0]", "PSEUDO_VOIGT"),
                (
                    "PDInstrumentModel/AngleCorrection[0]/Type[0]",
                    "SHIFT_AXIAL_DISPLACE"
                ),
                ("PDInstrumentModel/Optics[0]/WaveType[0]", "KAlpha"),
                ("PDInstrumentModel/Optics[0]/Target[0]", "Cu"),
            ]
            .into_iter()
            .all(|(k, v)| at(s, k) == Some(v)),
        UNSUPPORTED
    );
    ensure!(
        !s.keys().any(|k| {
            ["PDInstrumentModel#", "WPPF#", "PDSample#"]
                .iter()
                .any(|q| k.starts_with(q))
                || (k.starts_with("PDSample/PhaseArray[") && !k.starts_with(BASE))
                || (k.starts_with("PDInstrumentModel/AngleCorrection[")
                    && !k.starts_with("PDInstrumentModel/AngleCorrection[0]/"))
                || (k.starts_with("PDInstrumentModel/Optics[") && !k.starts_with(OPTICS))
                || k.strip_prefix("PDInstrumentModel/AngleCorrection[0]/Params[")
                    .is_some_and(|tail| {
                        let Some(rest) = tail.strip_prefix("0]/") else {
                            return true;
                        };
                        if rest.starts_with("RPRefinableParam[") {
                            return !["0]/", "1]/", "2]/"].iter().any(|key| {
                                rest.strip_prefix("RPRefinableParam[")
                                    .is_some_and(|value| value.starts_with(key))
                            });
                        }
                        false
                    })
        }),
        UNSUPPORTED
    );
    let (lambda1_a, lambda2_a, ka2_over_ka1) = (
        num(s, &format!("{OPTICS}WavelengthKa1[0]"))?,
        num(s, &format!("{OPTICS}WavelengthKa2[0]"))?,
        num(s, &format!("{OPTICS}Ka12Ratio[0]"))?,
    );
    let correction = |i| {
        num(
            s,
            &format!(
                "PDInstrumentModel/AngleCorrection[0]/Params[0]/RPRefinableParam[{i}]/Value[0]"
            ),
        )
    };
    let t0_deg = correction(0)?;
    ensure!(
        (0.1..=5.).contains(&lambda1_a)
            && (0.1..=5.).contains(&lambda2_a)
            && lambda2_a > lambda1_a
            && ka2_over_ka1 > 0.
            && ka2_over_ka1 <= 1.
            && correction(1)? == 0.
            && correction(2)? == 0.
            && t0_deg.abs() <= 5.,
        UNSUPPORTED
    );
    let x = &m.x;
    let sigma = m.sigma.as_ref().context(GRID)?;
    ensure!(
        (2..=crate::MAX_POINTS).contains(&x.len())
            && sigma.len() == x.len()
            && m.y.len() == x.len()
            && m.y.iter().all(|v| v.is_finite() && *v >= 0.)
            && sigma.iter().all(|v| v.is_finite() && *v > 0.)
            && x.iter().all(|v| (0. ..180.).contains(v))
            && x.windows(2).all(|ab| ab[0] < ab[1]),
        GRID
    );
    let target = &curve(branch, "WPPF/Profile", x)?.y;
    let mut phase_rows = BTreeMap::<usize, BTreeSet<usize>>::new();
    for k in s.keys().filter_map(|k| k.strip_prefix(BASE)) {
        let (i, tail) = indexed(k, "Phase").context(PHASE)?;
        let rows = phase_rows.entry(i).or_default();
        if let Some(tail) = tail.strip_prefix("DiffractionArray[") {
            let item = tail.strip_prefix("0]/").context(PHASE)?;
            let (j, _) = indexed(item, "DiffractionDetail").context(PHASE)?;
            rows.insert(j);
        }
    }
    ensure!((1..=64).contains(&phase_rows.len()), LIMIT);
    ensure!(phase_rows.keys().copied().eq(0..phase_rows.len()), PHASE);

    let mut phases = Vec::new();
    let mut rows_seen = 0usize;
    let mut peak_sum = vec![0.; x.len()];
    for (i, indices) in phase_rows {
        let prefix = format!("{BASE}Phase[{i}]/");
        let value = |key| at(s, &format!("{prefix}{key}"));
        let phase_path = format!("PDSample/Phase[{i}]/WPFProfile");
        let flags = (
            value("Initialized[0]"),
            value("WPFModelWPD[0]"),
            value("WPDRefined[0]"),
        );
        if flags == (Some("false"), Some("false"), Some("false"))
            && value("ModelType[0]") == Some("PEAKS")
            && !branch.curves.iter().any(|c| c.path == phase_path)
        {
            // The archive explicitly declares an unused unknown-peaks placeholder.
            continue;
        }
        ensure!(
            flags == (Some("true"), Some("true"), Some("true"))
                && value("ModelType[0]") == Some("PATTERN")
                && value("SizeStrainMethod[0]") == Some("NONE")
                && value("ProfileModel[0]/Type[0]") == Some("PSEUDO_VOIGT")
                && !indices.is_empty()
                && indices.iter().copied().eq(0..indices.len()),
            "{PHASE}: {i}"
        );
        let phase_target = &curve(branch, &phase_path, x)?.y;
        rows_seen = rows_seen.checked_add(indices.len()).context(LIMIT)?;
        ensure!(
            rows_seen <= 65_536
                && rows_seen
                    .checked_mul(x.len())
                    .and_then(|n| n.checked_mul(2))
                    .is_some_and(|n| n <= 16_000_000),
            LIMIT
        );
        let mut rows = Vec::with_capacity(indices.len());
        for j in indices {
            let prefix = format!("{prefix}DiffractionArray[0]/DiffractionDetail[{j}]/");
            let get = |key| num(s, &format!("{prefix}{key}[0]/Value[0]"));
            let row = ArchiveReflection {
                location_deg: get("Location")?,
                d_a: get("Dvalue")?,
                fwhm_deg: get("FWHM")?,
                asymmetry: get("Asymmetry")?,
                eta_low: get("EtaL")?,
                eta_high: get("EtaH")?,
                intensity_obs: get("IntensityObs")?,
            };
            ensure!(
                (0. ..180.).contains(&row.location_deg)
                    && row.location_deg > 0.
                    && row.d_a > 0.
                    && row.fwhm_deg > 0.
                    && row.asymmetry > 0.
                    && row.intensity_obs >= 0.,
                "{PHASE}: {i}/{j}"
            );
            rows.push(row);
        }
        for (sum, ordinate) in peak_sum.iter_mut().zip(phase_target) {
            *sum += ordinate;
        }
        phases.push(ArchivePhase {
            index: i,
            rows,
            target: phase_target,
        });
    }
    ensure!(
        !phases.is_empty()
            && branch
                .curves
                .iter()
                .filter(|c| c.path.ends_with("/WPFProfile"))
                .count()
                == phases.len()
            && peak_sum
                .iter()
                .zip(target)
                .all(|(sum, ordinate)| { (sum - ordinate).abs() <= 1e-8 * ordinate.abs().max(1.) }),
        "{GRID}: phase sum"
    );
    Ok(ArchiveReplayInput {
        x_deg: x,
        sigma,
        target,
        lambda1_a,
        lambda2_a,
        ka2_over_ka1,
        t0_deg,
        phases,
    })
}
