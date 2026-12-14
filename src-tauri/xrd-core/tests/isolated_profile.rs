use apio_xrd::isolated_profile::{PeakRefusal, measure_peak};
use apio_xrd::profile::voigt;

const CENTER: f64 = 40.;
const G: f64 = 0.09;

fn grid() -> Vec<f64> {
    (-100..=100).map(|k| CENTER + f64::from(k) * 0.01).collect()
}
fn line(x: &[f64], l: f64) -> Vec<f64> {
    x.iter()
        .map(|&v| 50. + 120. * voigt(v - CENTER, G, l).unwrap())
        .collect()
}
fn add_noise(y: &mut [f64]) {
    for (j, v) in y.iter_mut().enumerate() {
        let t = j as f64;
        *v += 0.45 * (0.47 * t).sin() + 0.55 * (1.67 * t).cos() + 0.11 * (0.03 * t).sin();
    }
}

#[test]
fn independent_fourier_profile_and_scipy_reference() {
    // Inverse transform of exp(-sigma_g^2 t²/2 - gamma |t|), independent
    // of the production Faddeeva kernel. Truncate at a Gaussian exponent of -72.
    let x = grid();
    let sigma = G / (8. * std::f64::consts::LN_2).sqrt();
    let steps = 8192;
    let dt = 12. / (sigma * f64::from(steps));
    let mut y: Vec<_> = x
        .iter()
        .map(|v| {
            let integral: f64 = (0..=steps)
                .map(|j| {
                    let t = dt * f64::from(j);
                    let weight = if j == 0 || j == steps {
                        1.
                    } else if j % 2 == 0 {
                        2.
                    } else {
                        4.
                    };
                    weight
                        * (-0.5 * (sigma * t).powi(2) - 0.17 * t).exp()
                        * ((v - CENTER) * t).cos()
                })
                .sum();
            50. + 120. * integral * dt / (3. * std::f64::consts::PI)
        })
        .collect();
    let sd = vec![0.8; x.len()];
    let fit = measure_peak(&x, &y, &sd, CENTER, G).unwrap();
    assert!((fit.lorentz_fwhm_deg - 0.34).abs() < 1e-8);
    assert!((fit.voigt_fwhm_deg - 0.3638753251604058).abs() < 1e-8);
    assert!((fit.background - 50.).abs() < 1e-5);
    assert!((fit.area - 120.).abs() < 1e-5);
    assert!(fit.reduced_chi_square < 1e-9);
    add_noise(&mut y);
    let fit = measure_peak(&x, &y, &sd, CENTER, G).unwrap();
    // Independently calculated with scipy.special.voigt_profile, Brent, and QR.
    assert!((fit.lorentz_fwhm_deg - 0.3400315566876959).abs() < 1e-8);
    assert!((fit.conditional_variance_deg2 - 4.977488259310923e-7).abs() < 1e-13);
    assert!((fit.d_lorentz_d_gaussian_square + 2.5930439276816935).abs() < 1e-6);
    assert!((fit.reduced_chi_square - 0.40949847052242827).abs() < 1e-6);
}

#[test]
fn unequal_known_errors_and_implicit_sensitivity_match_refits() {
    let x = grid();
    let mut y = line(&x, 0.34);
    add_noise(&mut y);
    let sd: Vec<f64> = (0..x.len())
        .map(|i| 0.75 + 0.125 * (i % 5) as f64)
        .collect();
    let got = measure_peak(&x, &y, &sd, CENTER, G).unwrap();
    // Weighted scipy.optimize.least_squares with independent Voigt profiles.
    assert!((got.lorentz_fwhm_deg - 0.3400183543252545).abs() < 1e-8);
    assert!((got.conditional_variance_deg2 - 7.035884404152644e-7).abs() < 2e-13);
    assert!((got.reduced_chi_square - 0.2949066129835969).abs() < 1e-8);
    for step in [1e-6, 1e-7] {
        let f = |delta: f64| {
            measure_peak(&x, &y, &sd, CENTER, (G * G + delta).sqrt())
                .unwrap()
                .lorentz_fwhm_deg
        };
        let fd = (f(step) - f(-step)) / (2. * step);
        assert!((fd - got.d_lorentz_d_gaussian_square).abs() < 1e-6);
    }
    let scaled: Vec<_> = sd.iter().map(|s| s * 2.).collect();
    let wider = measure_peak(&x, &y, &scaled, CENTER, G).unwrap();
    assert_eq!(got.lorentz_fwhm_deg, wider.lorentz_fwhm_deg);
    assert_eq!(
        4. * got.conditional_variance_deg2,
        wider.conditional_variance_deg2
    );
    assert_eq!(got.reduced_chi_square, 4. * wider.reduced_chi_square);
}

#[test]
fn cauchy_dominated_peak_keeps_a_finite_calibration_derivative() {
    let x = grid();
    let g = 0.003;
    let y: Vec<_> = x
        .iter()
        .map(|&v| 1. + 10. * voigt(v - CENTER, g, 0.20).unwrap())
        .collect();
    let sd = vec![0.1; x.len()];
    let fit = |delta: f64| measure_peak(&x, &y, &sd, CENTER, (g * g + delta).sqrt()).unwrap();
    let got = fit(0.);
    assert!((got.lorentz_fwhm_deg - 0.2).abs() < 1e-9);
    let h = 1e-8;
    let fd = (fit(h).lorentz_fwhm_deg - fit(-h).lorentz_fwhm_deg) / (2. * h);
    assert!((fd - got.d_lorentz_d_gaussian_square).abs() < 1e-5);
}

#[test]
fn rejects_bad_grid_shape_noise_and_instrument() {
    let x = grid();
    let y = line(&x, 0.34);
    let sd = vec![0.8; x.len()];
    let fail = |xs: &[f64], ys: &[f64], s: &[f64]| measure_peak(xs, ys, s, CENTER, G).unwrap_err();
    assert_eq!(fail(&x, &y[1..], &sd), PeakRefusal::Grid);
    assert_eq!(fail(&x, &y, &sd[1..]), PeakRefusal::Grid);
    assert_eq!(fail(&x[..40], &y[..40], &sd[..40]), PeakRefusal::Grid);
    let excess = vec![0.; 8193];
    assert_eq!(fail(&excess, &excess, &excess), PeakRefusal::Grid);
    for value in [x[4], x[3], f64::NAN, f64::INFINITY] {
        let mut bad = x.clone();
        bad[5] = value;
        assert_eq!(fail(&bad, &y, &sd), PeakRefusal::Grid);
    }
    for value in [0., -0.1, f64::NAN, f64::INFINITY, 1e-300, 1e300] {
        let mut bad = sd.clone();
        bad[5] = value;
        assert_eq!(fail(&x, &y, &bad), PeakRefusal::Noise);
        assert_eq!(
            measure_peak(&x, &y, &sd, CENTER, value).unwrap_err(),
            PeakRefusal::Instrument
        );
    }
    let mut bad = y.clone();
    bad[2] = f64::NAN;
    assert_eq!(fail(&x, &bad, &sd), PeakRefusal::Grid);
    assert_eq!(
        measure_peak(&x, &y, &sd, f64::NAN, G).unwrap_err(),
        PeakRefusal::Grid
    );
    assert_eq!(
        measure_peak(&x, &y, &sd, CENTER + 2., G).unwrap_err(),
        PeakRefusal::Window
    );
}

#[test]
fn rejects_truncated_undersampled_and_unresolved_lines() {
    let x = grid();
    let sd = vec![0.8; x.len()];
    let y = line(&x, 0.34);
    assert_eq!(
        measure_peak(&x[80..121], &y[80..121], &sd[80..121], CENTER, G).unwrap_err(),
        PeakRefusal::Window
    );
    assert_eq!(
        measure_peak(&x, &vec![12.; x.len()], &sd, CENTER, G).unwrap_err(),
        PeakRefusal::WeakSignal
    );
    assert_eq!(
        measure_peak(&x, &line(&x, 1e-9), &sd, CENTER, G).unwrap_err(),
        PeakRefusal::Unresolved
    );
    let sparse: Vec<_> = x.iter().copied().step_by(5).collect();
    let undersampled = line(&sparse, 0.12);
    assert_eq!(
        measure_peak(&sparse, &undersampled, &sd[..sparse.len()], CENTER, G).unwrap_err(),
        PeakRefusal::Sampling
    );
}

#[test]
fn rejects_overlapping_neighbor_and_nonconstant_baseline() {
    let x = grid();
    let sd = vec![0.8; x.len()];
    let y = line(&x, 0.34);
    for neighbor in [true, false] {
        let modified: Vec<_> = x
            .iter()
            .zip(&y)
            .map(|(&v, &signal)| {
                let u = v - CENTER;
                signal
                    + if neighbor {
                        20. * voigt(u - 0.38, 0.094, 0.10).unwrap()
                    } else {
                        10. * u
                    }
            })
            .collect();
        assert_eq!(
            measure_peak(&x, &modified, &sd, CENTER, G).unwrap_err(),
            PeakRefusal::ModelMismatch
        );
    }
}
