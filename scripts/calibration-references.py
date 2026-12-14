"""Independent P1.2 numerical experiments; no product modules are imported.

Run with the already available Python environment:
    python generate_references.py
Only writes sibling calibration-profile-references.json.

mpmath (80 decimal digits) supplies profile integrals and physical weighted
linear estimates. SciPy's independent pivoted-QR least-squares implementation
checks ordinary well-conditioned estimates. Repeated sampling uses a separate
NumPy reduced-QR estimator and a fixed PCG64 seed.
"""

from __future__ import annotations

import json
import math
import platform
from pathlib import Path

import mpmath as mp
import numpy as np
import scipy
import scipy.linalg
import scipy.stats


mp.mp.dps = 80
OUT = Path(__file__).resolve().parents[1] / "tests" / "fixtures" / "calibration-profile-references.json"
INSTRUMENT = [0.012, -0.009, 0.008]
REFERENCE = [0.002, 0.0, 0.001]
TRAIN = [15.0, 25.0, 40.0, 60.0, 80.0, 100.0, 120.0, 140.0]
HOLDOUT = [35.0, 90.0, 130.0]
SIGMA2 = 5e-5
SEED = 20261206
REPETITIONS = 1000


def m(v: float | int | str) -> mp.mpf:
    # Float inputs are converted as their exact binary64 values, not rounded
    # decimal approximations. This also makes the numerical input contract clear.
    return mp.mpf(v)


def numbers(v):
    if isinstance(v, mp.matrix):
        return [[float(v[i, j]) for j in range(v.cols)] for i in range(v.rows)]
    if isinstance(v, np.ndarray):
        return v.tolist()
    return float(v)


def decimal(v: mp.mpf) -> str:
    return mp.nstr(v, 65)


def design_mp(angle: float) -> list[mp.mpf]:
    t = mp.tan(m(angle) * mp.pi / 360)
    return [t * t, t, mp.mpf(1)]


def design_np(angles) -> np.ndarray:
    t = np.tan(np.deg2rad(np.asarray(angles, dtype=float)) / 2)
    return np.column_stack((t * t, t, np.ones_like(t)))


def polynomial(angle: float, coeffs) -> mp.mpf:
    return sum(a * m(b) for a, b in zip(design_mp(angle), coeffs))


def kernel_references() -> dict:
    cases = []
    for width, eta in [(0.6, 0.0), (0.6, 0.37), (0.6, 1.0), (7.0, 0.37)]:
        h, e = m(width), m(eta)

        def gaussian(x):
            return 2 * mp.sqrt(mp.log(2) / mp.pi) / h * mp.exp(-4 * mp.log(2) * (x / h) ** 2)

        def lorentzian(x):
            return 2 / (mp.pi * h * (1 + 4 * (x / h) ** 2))

        def density(x):
            return (1 - e) * gaussian(x) + e * lorentzian(x)

        samples = []
        for factor in [-2.0, -0.5, 0.0, 0.5, 2.0]:
            x = m(factor) * h
            samples.append({"offset_deg": float(x), "offset_in_fwhm": factor,
                            "gaussian": decimal(gaussian(x)), "lorentzian": decimal(lorentzian(x)),
                            "pseudo_voigt": decimal(density(x))})
        tails = []
        for half in [h / 2, h, 6 * h, 8 * h, m(10)]:
            central_g = mp.erf(2 * mp.sqrt(mp.log(2)) * half / h)
            central_l = 2 / mp.pi * mp.atan(2 * half / h)
            central_p = (1 - e) * central_g + e * central_l
            # Direct survival expressions avoid catastrophic subtraction for
            # very small Gaussian tails (e.g. 10 degrees at FWHM 0.6 degrees).
            tail_g = mp.erfc(2 * mp.sqrt(mp.log(2)) * half / h)
            tail_l = 2 / mp.pi * mp.atan(h / (2 * half))
            tail_p = (1 - e) * tail_g + e * tail_l
            # quadrature is independent of the erf/atan analytic expressions.
            quad_p = 2 * mp.quad(density, [0, min(h, half), half]) if half > h else 2 * mp.quad(density, [0, half])
            assert abs(quad_p - central_p) < m("1e-70")
            tails.append({"symmetric_half_range_deg": float(half),
                          "gaussian_central_mass": decimal(central_g), "gaussian_outside_mass": decimal(tail_g),
                          "lorentzian_central_mass": decimal(central_l), "lorentzian_outside_mass": decimal(tail_l),
                          "pseudo_voigt_central_mass": decimal(central_p), "pseudo_voigt_outside_mass": decimal(tail_p),
                          "pseudo_voigt_central_mass_quadrature": decimal(quad_p)})
        total = 2 * mp.quad(density, [0, h, mp.inf])
        assert abs(total - 1) < m("1e-70")
        fwhm = 2 * mp.findroot(lambda x: density(x) - density(0) / 2, (h / 3, 2 * h / 3))
        assert abs(fwhm - h) < m("1e-70")
        cases.append({"fwhm_deg": width, "lorentzian_area_fraction": eta,
                      "density_unit": "degree^-1", "densities": samples,
                      "fwhm_from_numeric_half_maximum": decimal(fwhm),
                      "total_mass_quadrature": decimal(total), "tails": tails})
    return {"convention": "area-normalized; pseudo_voigt=(1-eta)*Gaussian+eta*Lorentzian, same FWHM",
            "gaussian_sigma_relation": "sigma=FWHM/(2*sqrt(2*ln(2)))",
            "tail_definition": "central integral over [-a,+a]; outside mass is both tails combined",
            "cases": cases}


def standard_rows(*, zero_noise=False, fwhm=False):
    noise = [0.6, -0.8, 1.3, -0.4, 0.2, 0.7, -1.1, 0.4, -1.4, 0.9, 0.3]
    rows = []
    for i, angle in enumerate(TRAIN + HOLDOUT):
        true_instrument = polynomial(angle, INSTRUMENT)
        true_reference = polynomial(angle, REFERENCE)
        true_total = true_instrument + true_reference
        if fwhm:
            sigma = 0.00025
            value = float(mp.sqrt(true_total)) + sigma * (0 if zero_noise else noise[i])
        else:
            sigma = SIGMA2
            value = float(true_total) + sigma * (0 if zero_noise else noise[i])
        rows.append({"id": f"{'train' if i < len(TRAIN) else 'holdout'}-{angle:g}",
                     "angle_deg": angle, "value": value, "sigma": sigma,
                     "holdout": i >= len(TRAIN), "noise_in_sigma": 0 if zero_noise else noise[i],
                     "true_instrument_squared_width_deg2": float(true_instrument),
                     "true_reference_squared_width_deg2": float(true_reference),
                     "true_total_squared_width_deg2": float(true_total)})
    return rows


def regression(rows, *, squared=True, known_sigma=True, reference=REFERENCE, check_qr=True):
    prepared = []
    for row in rows:
        v = m(row["value"])
        transformed = v if squared else v * v
        sigma = m(row["sigma"]) if squared else 2 * v * m(row["sigma"])
        prepared.append({**row, "transformed_total_width2": float(transformed),
                         "transformed_sigma_width2": float(sigma),
                         "response_instrument_width2": float(transformed - polynomial(row["angle_deg"], reference))})
    training = [r for r in prepared if not r["holdout"]]
    A = mp.matrix([design_mp(r["angle_deg"]) for r in training])
    ys, sigmas = [], []
    for row in training:
        v = m(row["value"])
        ys.append((v if squared else v * v) - polynomial(row["angle_deg"], reference))
        sigmas.append((m(row["sigma"]) if squared else 2 * v * m(row["sigma"])) if known_sigma else mp.mpf(1))
    y = mp.matrix(ys)
    W = mp.diag([1 / s**2 for s in sigmas])
    information = A.T * W * A
    beta = mp.lu_solve(information, A.T * W * y)
    error = y - A * beta
    sse = (error.T * error)[0]
    weighted_sse = (error.T * W * error)[0]
    dof = len(training) - 3
    variance_scale = mp.mpf(1) if known_sigma else sse / dof
    covariance = information**-1 * variance_scale
    se = [mp.sqrt(covariance[i, i]) for i in range(3)]
    corr = mp.matrix(3, 3)
    for i in range(3):
        for j in range(3):
            corr[i, j] = covariance[i, j] / (se[i] * se[j])
    anp = design_np([r["angle_deg"] for r in training])
    snp = np.asarray([float(s) for s in sigmas])
    ynp = np.asarray([float(v) for v in ys])
    aw = anp / snp[:, None]
    norms = np.linalg.norm(aw, axis=0)
    singular = np.linalg.svd(aw / norms, compute_uv=False)
    rank_cutoff = singular[0] * 1e-8
    rank = int(np.count_nonzero(singular > rank_cutoff))
    qr_beta, _, qr_rank, _ = scipy.linalg.lstsq(aw, ynp / snp, lapack_driver="gelsy")
    if check_qr:
        np.testing.assert_allclose(qr_beta, np.asarray([float(v) for v in beta]), atol=2e-15, rtol=2e-12)
    result_rows = []
    holdout_relative = []
    train_lo = min(r["angle_deg"] for r in training)
    train_hi = max(r["angle_deg"] for r in training)
    for r in prepared:
        x = mp.matrix([design_mp(r["angle_deg"])])
        predicted = (x * beta)[0]
        v = m(r["value"])
        target = (v if squared else v * v) - polynomial(r["angle_deg"], reference)
        residual = target - predicted
        sig = m(r["sigma"]) if squared else 2 * v * m(r["sigma"])
        predicted_variance = (x * covariance * x.T)[0]
        relative = residual / predicted
        result_rows.append({**r, "predicted_instrument_width2": float(predicted),
                            "predicted_instrument_fwhm_deg": float(mp.sqrt(predicted)) if predicted > 0 else None,
                            "residual_width2": float(residual), "relative_residual_to_predicted_instrument_width2": float(relative),
                            "prediction_variance_width2": float(predicted_variance),
                            "z_observation_only": float(residual / sig) if known_sigma else None,
                            "z_prediction_aware": float(residual / mp.sqrt(sig**2 + predicted_variance)) if known_sigma else None,
                            "inside_training_hull": train_lo <= r["angle_deg"] <= train_hi})
        if r["holdout"]:
            holdout_relative.append(relative)
    critical = [m(train_lo), m(train_hi)]
    if beta[0] > 0:
        vertex_t = -beta[1] / (2 * beta[0])
        lo_t, hi_t = design_mp(train_lo)[1], design_mp(train_hi)[1]
        if lo_t <= vertex_t <= hi_t:
            critical.append(360 / mp.pi * mp.atan(vertex_t))
    minimum = min(sum(a * beta[j] for j, a in enumerate(design_mp(float(angle)))) for angle in critical)
    relative_rms = mp.sqrt(sum(v * v for v in holdout_relative) / len(holdout_relative)) if holdout_relative else None
    return {"squared_input": squared, "reference_coefficients_deg2": reference,
            "coefficient_order": ["U", "V", "W"], "coefficients_deg2": [float(v) for v in beta],
            "coefficients_65_digits": [decimal(v) for v in beta], "covariance_deg4": numbers(covariance),
            "covariance_65_digits": [[decimal(covariance[i, j]) for j in range(3)] for i in range(3)],
            "covariance_model": "known measurement sigma; reference coefficients treated exact" if known_sigma else "unweighted residual variance SSE/(n-3); reference coefficients treated exact",
            "standard_errors_deg2": [float(v) for v in se], "correlations": numbers(corr),
            "training_count": len(training), "holdout_count": len(prepared) - len(training),
            "training_residual_dof": dof, "training_sse_deg4": float(sse), "training_weighted_sse": float(weighted_sse),
            "residual_variance_scale": float(variance_scale),
            "column_norms_of_whitened_design": norms.tolist(), "column_scaled_singular_values": singular.tolist(),
            "relative_svd_rank_cutoff": 1e-8, "rank": rank,
            "column_scaled_condition": float(singular[0] / singular[-1]), "scipy_pivoted_qr_rank": int(qr_rank),
            "training_hull_deg": [train_lo, train_hi], "minimum_instrument_width2_on_training_hull": float(minimum),
            "heldout_relative_width2_rms_using_prediction_denominator": float(relative_rms) if relative_rms is not None else None,
            "rows": result_rows, "independent_scipy_qr_coefficients": qr_beta.tolist()}


def repetitions(main) -> dict:
    A = design_np(TRAIN)
    Q, R = np.linalg.qr(A / SIGMA2, mode="reduced")
    truth = np.asarray(INSTRUMENT)
    mean = A @ (truth + np.asarray(REFERENCE))
    rng = np.random.Generator(np.random.PCG64(SEED))
    noise = rng.normal(0.0, SIGMA2, size=(REPETITIONS, len(TRAIN)))
    total_observations = mean[None, :] + noise
    responses = total_observations - A @ np.asarray(REFERENCE)
    estimates = scipy.linalg.solve_triangular(R, Q.T @ (responses / SIGMA2).T).T
    covariance = np.asarray(main["covariance_deg4"])
    errors = estimates - truth
    standard_errors = np.sqrt(np.diag(covariance))
    z = errors / standard_errors
    q95 = float(scipy.stats.norm.ppf(0.975))
    covered = np.abs(z) <= q95
    counts = covered.sum(axis=0)
    expected_mc_se = math.sqrt(.95 * .05 / REPETITIONS)
    empirical_covariance = np.cov(estimates, rowvar=False, ddof=1)
    mahalanobis = np.einsum("ni,ij,nj->n", errors, np.linalg.inv(covariance), errors)
    return {"seed": SEED, "generator": "NumPy Generator(PCG64)", "repetitions": REPETITIONS,
            "noise_model": "independent Gaussian additive errors on total squared widths, sigma=5e-5 deg2",
            "training_angle_order_deg": TRAIN,
            "training_id_order": [f"train-{angle:g}" for angle in TRAIN],
            "training_sigma_width2_deg2": SIGMA2,
            "all_training_total_width2_deg2": total_observations.tolist(),
            "interval": "estimate +/- normal.ppf(0.975)*known_sigma_parameter; not fitted residual scaling",
            "normal_critical_value": q95, "coverage_counts": counts.tolist(),
            "per_coefficient_95_percent_coverage": (counts / REPETITIONS).tolist(),
            "expected_monte_carlo_standard_error_at_95_percent": expected_mc_se,
            "expected_binomial_central_99_percent_count_interval": list(scipy.stats.binom.interval(.99, REPETITIONS, .95)),
            "coefficient_mean_errors_deg2": errors.mean(axis=0).tolist(),
            "standardized_estimate_mean": z.mean(axis=0).tolist(),
            "standardized_estimate_std_ddof1": z.std(axis=0, ddof=1).tolist(),
            "empirical_covariance_deg4": empirical_covariance.tolist(),
            "empirical_to_analytic_variance_ratios": (np.diag(empirical_covariance) / np.diag(covariance)).tolist(),
            "joint_95_percent_ellipsoid_coverage": float(np.mean(mahalanobis <= scipy.stats.chi2.ppf(.95, 3))),
            "all_coefficient_estimates_deg2": estimates.tolist(),
            "scope": "conditional mathematical covariance experiment; no instrument or experimental population is validated"}


def main():
    broad = regression(standard_rows())
    exact = regression(standard_rows(zero_noise=True))
    fwhm = regression(standard_rows(fwhm=True), squared=False)
    unknown = regression(standard_rows(), known_sigma=False)
    narrow_angles = [60.0 + .00002 * (i - 3.5) for i in range(8)]
    narrow_rows = [{"id": f"narrow-{i}", "angle_deg": angle,
                    "value": float(polynomial(angle, INSTRUMENT) + polynomial(angle, REFERENCE)) + SIGMA2 * (.2 if i % 2 else -.2),
                    "sigma": SIGMA2, "holdout": False} for i, angle in enumerate(narrow_angles)]
    narrow_rows.extend({"id": f"narrow-holdout-{i}", "angle_deg": angle,
                        "value": float(polynomial(angle, INSTRUMENT) + polynomial(angle, REFERENCE)),
                        "sigma": SIGMA2, "holdout": True}
                       for i, angle in enumerate([59.99996, 60.00004]))
    narrow = regression(narrow_rows, check_qr=False)
    assert broad["rank"] == 3 and narrow["rank"] < 3
    np.testing.assert_allclose(exact["coefficients_deg2"], INSTRUMENT, atol=2e-17, rtol=1e-14)
    # Deliberately changing held-out Y/sigma must not touch the fit or covariance.
    changed = standard_rows()
    for row in changed:
        if row["holdout"]:
            row["value"] *= 1.4
            row["sigma"] *= 3
    changed_fit = regression(changed)
    assert changed_fit["coefficients_65_digits"] == broad["coefficients_65_digits"]
    assert changed_fit["covariance_65_digits"] == broad["covariance_65_digits"]
    conditional = repetitions(broad)
    # Inspectable illustrative failure of the first-order square transform.
    mu, sigma_h = m("0.01"), m("0.005")
    stress = {"true_mean_fwhm_deg": float(mu), "sigma_fwhm_deg": float(sigma_h),
              "true_mean_squared_width_deg2": float(mu**2),
              "expectation_of_squared_observation_deg2": float(mu**2 + sigma_h**2),
              "first_order_sigma_width2_at_mean": float(2 * mu * sigma_h),
              "exact_sigma_width2_for_gaussian_width_errors": float(mp.sqrt(4 * mu**2 * sigma_h**2 + 2 * sigma_h**4)),
              "note": "For Gaussian width errors the square has bias sigma_H^2 and variance 4*mu^2*sigma_H^2+2*sigma_H^4. Delta propagation is a local approximation, not an exact squared-width error law."}
    output = {"format": "APIO_P12_INDEPENDENT_NUMERICAL_REFERENCES", "version": 1,
              "environment": {"python": platform.python_version(), "numpy": np.__version__, "scipy": scipy.__version__, "mpmath": mp.__version__, "mpmath_decimal_digits": mp.mp.dps},
              "fixture_contract": {"angle": "2theta degrees; trigonometry uses theta=angle*pi/360",
                                   "value": "Gaussian FWHM or Gaussian FWHM squared; not total pseudo-Voigt widths",
                                   "instrument_coefficients_deg2": INSTRUMENT, "reference_coefficients_deg2": REFERENCE,
                                   "reference_uncertainty": "treated exactly known for these fixtures; no reference covariance propagated",
                                   "holdout_residual_sign": "observed intrinsic-corrected width2 minus predicted instrument width2",
                                   "relative_error_denominator": "predicted instrumental width2, not total width2 and not observed width2",
                                   "z_observation_only": "residual/sigma_observation_transformed",
                                   "z_prediction_aware": "residual/sqrt(sigma_observation_transformed^2+x*coefficient_covariance*xT)",
                                   "provenance": "synthetic mathematical reference only; not a measured user-instrument calibration"},
              "profile_primitives": kernel_references(), "noise_free_squared_width_case": exact,
              "known_sigma_squared_width_case": broad, "fwhm_delta_error_case": fwhm,
              "unknown_sigma_residual_variance_case": unknown,
              "narrow_angle_deficient_case": {**narrow, "expected_applicability": "reject at rank cutoff 1e-8; never publish huge unstable coefficients as an applicable calibrated function"},
              "holdout_independence_check": {"changed_holdout_value_factor": 1.4, "changed_holdout_sigma_factor": 3,
                                            "coefficients_identical_at_65_digits": True, "covariance_identical_at_65_digits": True},
              "delta_transform_large_relative_error_counterexample": stress,
              "known_noise_repetitions": conditional,
              "recommended_comparison_tolerances": {"density_relative": 5e-13, "density_absolute_degree_inverse": 2e-14,
                    "fwhm_relative": 2e-13, "central_tail_mass_absolute": 3e-14,
                    "broad_coefficients_deg2_absolute": 2e-13, "broad_coefficients_relative": 2e-10,
                    "broad_predicted_width2_deg2_absolute": 5e-14,
                    "physical_covariance_relative": 3e-9, "physical_covariance_deg4_absolute": 2e-17,
                    "heldout_residual_width2_deg2_absolute": 5e-14, "standardized_residual_absolute": 2e-8,
                    "empirical_95_percent_coverage_per_coefficient_range_for_1000_repetitions": [.92, .98],
                    "note": "Use absolute+relative comparisons. Numerical tolerances are far below declared measurement errors; statistical tolerance concerns this synthetic experiment only. Different Gaussian PRNG implementations must not be required to reproduce PCG64 sample estimates bit-for-bit."}}
    OUT.write_text(json.dumps(output, ensure_ascii=False, indent=2, allow_nan=False) + "\n", encoding="utf-8")
    print(json.dumps({"output": str(OUT), "coefficients": broad["coefficients_deg2"],
                      "standard_errors": broad["standard_errors_deg2"],
                      "scaled_condition": broad["column_scaled_condition"],
                      "narrow_rank": narrow["rank"], "narrow_scaled_condition": narrow["column_scaled_condition"],
                      "coverage": conditional["per_coefficient_95_percent_coverage"],
                      "replicates": REPETITIONS}, indent=2))


if __name__ == "__main__":
    main()
