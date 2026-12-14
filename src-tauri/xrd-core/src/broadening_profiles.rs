//! Conditional pipeline from reviewed isolated, monochromatic peak windows
//! to Lorentzian specimen widths and a size–strain estimate.
//! This is not a peak search, spectrum fitter, or instrument calibration.
use crate::{
    broadening::{self, Refusal, ResultWh, WidthSeries},
    calibration::CalibrationResult,
    isolated_profile::{PeakRefusal, PeakWidth, measure_peak},
    profile,
};
use nalgebra::DMatrix;

#[derive(Clone, Copy, Debug)]
pub struct AssignedPeak {
    pub center_deg: f64,
    pub range_deg: [f64; 2],
}

/// Input arrays retain the original coordinate order and observed intensities.
/// Sigma is a known per-point standard deviation for independent observation errors, not an arbitrary fit weight.
/// The calibration must be independent of all input peak windows. This mode
/// accepts no omitted points, automatic assignment, or split spectral lines.
#[derive(Clone, Copy, Debug)]
pub struct CalibratedScan<'a> {
    pub x_deg: &'a [f64],
    pub intensity: &'a [f64],
    pub sigma: &'a [f64],
    pub peaks: &'a [AssignedPeak],
    pub held_out: &'a [usize],
    pub phase_id: &'a str,
    pub reviewed_isolated: bool,
    pub geometry: &'a str,
    pub instrument: &'a str,
    pub conditions: &'a str,
    pub wavelengths_a: &'a [f64],
    pub zero_bound_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileRefusal {
    SingleLineRequired,
    Observations,
    Window { index: usize },
    Peak { index: usize, reason: PeakRefusal },
    CalibrationCovariance,
    UnresolvedWidth { index: usize },
    Model(Refusal),
}

#[derive(Debug)]
pub struct ProfileEstimate {
    /// Entries match the supplied peak-window order, including held-out peaks.
    pub peaks: Vec<PeakWidth>,
    pub calibration_covariance_deg2: DMatrix<f64>,
    pub total_covariance_deg2: DMatrix<f64>,
    pub estimate: ResultWh,
}

fn validate_windows(i: &CalibratedScan<'_>) -> Result<Vec<(usize, usize)>, ProfileRefusal> {
    let n = i.x_deg.len();
    if !(41..=crate::MAX_POINTS).contains(&n)
        || i.intensity.len() != n
        || i.sigma.len() != n
        || i.x_deg.iter().any(|a| !(0. ..=170.).contains(a))
        || i.x_deg.windows(2).any(|p| p[0] >= p[1])
        || i.intensity.iter().any(|v| !v.is_finite())
        || i.sigma.iter().any(|v| !v.is_finite() || *v <= 0.)
    {
        return Err(ProfileRefusal::Observations);
    }
    if !(5..=512).contains(&i.peaks.len()) {
        return Err(ProfileRefusal::Model(Refusal::Widths));
    }
    i.peaks
        .iter()
        .enumerate()
        .map(|(index, peak)| {
            let [lo, hi] = peak.range_deg;
            let err = ProfileRefusal::Window { index };
            if !lo.is_finite()
                || !hi.is_finite()
                || !peak.center_deg.is_finite()
                || lo < i.x_deg[0]
                || hi > i.x_deg[n - 1]
                || lo >= peak.center_deg
                || peak.center_deg >= hi
                || (index > 0 && lo <= i.peaks[index - 1].range_deg[1])
            {
                return Err(err);
            }
            let start = i.x_deg.partition_point(|&x| x < lo);
            let end = i.x_deg.partition_point(|&x| x <= hi);
            if !(41..=8192).contains(&(end - start)) {
                return Err(err);
            }
            Ok((start, end))
        })
        .collect()
}

fn absolute_calibration_covariance(
    cal: &CalibrationResult,
) -> Result<DMatrix<f64>, ProfileRefusal> {
    let mat = cal
        .covariance
        .as_ref()
        .ok_or(ProfileRefusal::CalibrationCovariance)?;
    for r in 0..3 {
        if !mat[r][r].is_finite() || mat[r][r] <= 0. {
            return Err(ProfileRefusal::CalibrationCovariance);
        }
        for s in 0..r {
            let a = mat[r][s];
            let b = mat[s][r];
            let tolerance = 1e-12 * mat[r][r].sqrt() * mat[s][s].sqrt();
            if !a.is_finite() || !b.is_finite() || (a - b).abs() > tolerance {
                return Err(ProfileRefusal::CalibrationCovariance);
            }
        }
    }
    let covariance = DMatrix::from_fn(3, 3, |r, s| 0.5 * mat[r][s] + 0.5 * mat[s][r]);
    if covariance.clone().cholesky().is_none() {
        return Err(ProfileRefusal::CalibrationCovariance);
    }
    Ok(covariance)
}

/// Fit each independently observed fixed-center peak, propagate common
/// calibration uncertainty once, then train/validate the angle dependence.
pub fn estimate_from_profiles(
    i: &CalibratedScan<'_>,
    cal: &CalibrationResult,
) -> Result<ProfileEstimate, ProfileRefusal> {
    let [wave] = i.wavelengths_a else {
        return Err(ProfileRefusal::SingleLineRequired);
    };
    let windows = validate_windows(i)?;
    if !i.reviewed_isolated || i.phase_id.trim().is_empty() || i.phase_id.len() > 128 {
        return Err(ProfileRefusal::Model(Refusal::Widths));
    }
    let n = i.peaks.len();
    broadening::check_split(n, i.held_out).map_err(ProfileRefusal::Model)?;
    let lo = i.peaks[0].range_deg[0];
    let hi = i.peaks[n - 1].range_deg[1];
    let mut series = WidthSeries {
        phase_id: i.phase_id.into(),
        reviewed_isolated: i.reviewed_isolated,
        geometry: i.geometry.into(),
        instrument: i.instrument.into(),
        conditions: i.conditions.into(),
        wavelength_a: *wave,
        calibration_source_sha256: cal.source_sha256.clone(),
        window_deg: [lo, hi],
        zero_bound_deg: i.zero_bound_deg,
        two_theta_deg: i.peaks.iter().map(|p| p.center_deg).collect(),
        lorentz_deg: Vec::with_capacity(n),
        covariance_deg2: DMatrix::zeros(0, 0),
        held_out: i.held_out.into(),
    };
    broadening::scope(&series, cal).map_err(ProfileRefusal::Model)?;
    let cal_cov = absolute_calibration_covariance(cal)?;
    let mut peaks = Vec::with_capacity(n);
    let mut sensitivities = DMatrix::zeros(n, 3);
    for (index, (start, end)) in windows.into_iter().enumerate() {
        let center = i.peaks[index].center_deg;
        let g = profile::caglioti_squared(cal.coefficients, center)
            .map_err(|_| ProfileRefusal::Model(Refusal::Calibration))?
            .sqrt();
        let data = measure_peak(
            &i.x_deg[start..end],
            &i.intensity[start..end],
            &i.sigma[start..end],
            center,
            g,
        )
        .map_err(|reason| ProfileRefusal::Peak { index, reason })?;
        let t = (center.to_radians() / 2.).tan();
        let slope = data.d_lorentz_d_gaussian_square;
        for (c, v) in [t * t, t, 1.].into_iter().enumerate() {
            sensitivities[(index, c)] = slope * v;
        }
        series.lorentz_deg.push(data.lorentz_fwhm_deg);
        peaks.push(data);
    }
    let combined = &sensitivities * cal_cov * sensitivities.transpose();
    let calibration_covariance_deg2 =
        DMatrix::from_fn(n, n, |r, s| 0.5 * combined[(r, s)] + 0.5 * combined[(s, r)]);
    if !calibration_covariance_deg2.iter().all(|v| v.is_finite()) {
        return Err(ProfileRefusal::CalibrationCovariance);
    }
    let mut total_covariance_deg2 = calibration_covariance_deg2.clone();
    for (index, p) in peaks.iter().enumerate() {
        total_covariance_deg2[(index, index)] += p.conditional_variance_deg2;
        let deviation = total_covariance_deg2[(index, index)].sqrt();
        if !deviation.is_finite() || deviation <= 0. || p.lorentz_fwhm_deg <= 3. * deviation {
            return Err(ProfileRefusal::UnresolvedWidth { index });
        }
    }
    series.covariance_deg2 = total_covariance_deg2.clone();
    let estimate = broadening::estimate(&series, cal).map_err(ProfileRefusal::Model)?;
    Ok(ProfileEstimate {
        peaks,
        calibration_covariance_deg2,
        total_covariance_deg2,
        estimate,
    })
}
