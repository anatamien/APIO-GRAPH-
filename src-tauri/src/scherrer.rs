use apio_xrd::scherrer::{estimate_v1, Estimate, EstimateInput, Refusal, Spectrum};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    k: f64,
    wavelength_a: f64,
    two_theta_deg: f64,
    observed_fwhm_deg: f64,
    max_step_deg: f64,
    reviewed_isolated: bool,
    single_line: bool,
}

#[tauri::command]
pub(crate) fn xrd_scherrer_v1(request: Request) -> Result<Estimate, &'static str> {
    estimate_v1(EstimateInput {
        k: request.k,
        spectrum: if request.single_line {
            Spectrum::SingleLine {
                wavelength_a: request.wavelength_a,
            }
        } else {
            Spectrum::UnknownOrUnresolved
        },
        two_theta_deg: request.two_theta_deg,
        observed_fwhm_deg: request.observed_fwhm_deg,
        max_step_deg: request.max_step_deg,
        reviewed_isolated: request.reviewed_isolated,
    })
    .map_err(|why| match why {
        Refusal::Isolation | Refusal::Spectrum => "SCHERRER_REVIEW",
        Refusal::Sampling => "SCHERRER_SAMPLING",
        Refusal::ShapeFactor | Refusal::Angle | Refusal::Width => "SCHERRER_INPUT",
        Refusal::Numeric => "SCHERRER_RESULT",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn checks_input_and_serializes_limits() {
        let mut v = json!({
            "k": 0.9, "wavelength_a": 1.5405981, "two_theta_deg": 30.0,
            "observed_fwhm_deg": 0.2, "max_step_deg": 0.01,
            "reviewed_isolated": true, "single_line": true
        });
        let result =
            xrd_scherrer_v1(serde_json::from_value::<Request>(v.clone()).unwrap()).unwrap();
        let value = serde_json::to_value(result).unwrap();
        assert_eq!(value["limitations"].as_array().unwrap().len(), 3);
        assert!(value.get("uncertainty").is_none());
        v["single_line"] = json!(false);
        assert_eq!(
            xrd_scherrer_v1(serde_json::from_value::<Request>(v.clone()).unwrap()).unwrap_err(),
            "SCHERRER_REVIEW"
        );
        v["path"] = json!("anything");
        assert!(serde_json::from_value::<Request>(v).is_err());
    }
}
