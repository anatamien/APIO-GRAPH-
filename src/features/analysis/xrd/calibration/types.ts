export type Triple=[number,number,number];
export type Covariance=[Triple,Triple,Triple];
export interface WidthObservation {id:string;angle:number;value:number;sigma:number|null}
export interface CalibrationRequest {
 version:1;observations:WidthObservation[];squared_input:boolean;holdout_ids:string[];reference:Triple;
 standard:string;reference_source:string;instrument:string;conditions:string;specimen_assumption:'specified'|'negligible';
 wavelength:number;geometry:'bragg-brentano-symmetric';tolerance:number;
}
export type CalibrationParameters=Omit<CalibrationRequest,'observations'>&{use_uncertainty:boolean};
export type CalibrationScope=Pick<CalibrationRequest,'instrument'|'conditions'|'geometry'|'wavelength'>;
export interface CalibrationRow {id:string;angle:number;role:'training'|'holdout';observed_squared:number;reference_squared:number;instrument_squared:number;predicted_squared:number;residual:number;standardized:number|null}
export interface CalibrationResult {
 version:1;method:'gaussian-caglioti-v1';engine_version:'apio-xrd-calibration-1';request:CalibrationRequest;
 coefficients:Triple;covariance:Covariance|null;covariance_model:'known-sigma-linear'|'delta-method'|'residual-estimate';
 rank:number;condition:number;range:[number,number];training_count:number;holdout_count:number;training_sse:number;degrees_of_freedom:number;
 rows:CalibrationRow[];validation:{kind:'held-out-widths';relative_rms:number;maximum_standardized:number|null;within_range:boolean;passed:boolean};source_sha256:string;notes:string[];
}
