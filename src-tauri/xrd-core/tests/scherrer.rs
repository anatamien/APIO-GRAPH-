use apio_xrd::scherrer::{EstimateInput, Refusal, Spectrum, estimate_v1};

fn reviewed() -> EstimateInput {
    EstimateInput {
        k: 0.9,
        spectrum: Spectrum::SingleLine {
            wavelength_a: 1.5405981,
        },
        two_theta_deg: 30.0,
        observed_fwhm_deg: 0.2,
        max_step_deg: 0.01,
        reviewed_isolated: true,
    }
}

#[test]
fn matches_independent_nanometer_controls() {
    for (angle, width, expected) in [
        (30.0, 0.2, 41.122615209230204),
        (30.0, 0.4, 20.561307604615102),
        (60.0, 0.2, 45.866317433143216),
        (8.9, 0.45, 17.707333939814717),
    ] {
        let out = estimate_v1(EstimateInput {
            two_theta_deg: angle,
            observed_fwhm_deg: width,
            ..reviewed()
        })
        .unwrap();
        assert!((out.apparent_size_nm - expected).abs() < 3e-13);
        assert_eq!(out.two_theta_deg, angle);
        assert_eq!(out.observed_fwhm_deg, width);
        assert_eq!(out.k, 0.9);
        assert_eq!(out.wavelength_a, 1.5405981);
        assert_eq!(out.method, "scherrer-no-instrument-correction-v1");
        assert_eq!(out.width_kind, "observed-fwhm-2theta-degrees");
        assert_eq!(
            out.limitations,
            [
                "instrument-broadening-not-removed",
                "microstrain-not-separated",
                "not-particle-size"
            ]
        );
    }
}

#[test]
fn refuses_nonreviewed_unknown_or_unresolved_inputs() {
    for (input, refusal) in [
        (
            EstimateInput {
                reviewed_isolated: false,
                ..reviewed()
            },
            Refusal::Isolation,
        ),
        (
            EstimateInput {
                spectrum: Spectrum::UnknownOrUnresolved,
                ..reviewed()
            },
            Refusal::Spectrum,
        ),
        (
            EstimateInput {
                max_step_deg: 0.06,
                ..reviewed()
            },
            Refusal::Sampling,
        ),
        (
            EstimateInput {
                max_step_deg: 0.0,
                ..reviewed()
            },
            Refusal::Sampling,
        ),
        (
            EstimateInput {
                observed_fwhm_deg: -0.5,
                ..reviewed()
            },
            Refusal::Width,
        ),
        (
            EstimateInput {
                observed_fwhm_deg: f64::NAN,
                ..reviewed()
            },
            Refusal::Width,
        ),
        (
            EstimateInput {
                two_theta_deg: 180.0,
                ..reviewed()
            },
            Refusal::Angle,
        ),
        (
            EstimateInput {
                k: f64::INFINITY,
                ..reviewed()
            },
            Refusal::ShapeFactor,
        ),
        (
            EstimateInput {
                spectrum: Spectrum::SingleLine { wavelength_a: 0.0 },
                ..reviewed()
            },
            Refusal::Spectrum,
        ),
    ] {
        assert_eq!(estimate_v1(input).unwrap_err(), refusal);
    }
}
