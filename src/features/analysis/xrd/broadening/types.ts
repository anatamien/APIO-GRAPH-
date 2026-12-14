import type { CalibrationRequest, CalibrationScope } from '../calibration/types';

type Pair = [number, number];

export interface AssignedPeak {
    center_deg: number;
    range_deg: Pair;
}

/** Raw observations and the independent calibration inputs, never a pre-approved fit. */
export interface BroadeningRequest extends Omit<CalibrationScope, 'wavelength'> {
    version: 1;
    x_deg: number[];
    intensity: number[];
    sigma: number[];
    peaks: AssignedPeak[];
    held_out: number[];
    phase_id: string;
    reviewed_isolated: boolean;
    wavelengths_a: number[];
    zero_bound_deg: number;
    calibration_source_sha256: string;
    calibration: CalibrationRequest;
}

export interface BroadeningPeakReport extends AssignedPeak {
    lorentz_fwhm_deg: number;
    conditional_variance_deg2: number;
    d_lorentz_d_gaussian_square: number;
    area: number;
    background: number;
    voigt_fwhm_deg: number;
    reduced_chi_square: number;
}

export type SizeEstimate =
    | { kind: 'interior'; angstrom: number; interval95: Pair }
    | { kind: 'lower-only'; lower95_nominal: number };

export type NonnegativeEstimate =
    | { kind: 'interior'; value: number; interval95: Pair }
    | { kind: 'upper-only'; upper95_nominal: number };

export interface BroadeningResult {
    version: 1;
    engine_version: 'apio-xrd-broadening-1';
    method: 'lorentzian-size-strain-v1';
    phase_id: string;
    source_sha256: string;
    calibration_source_sha256: string;
    peaks: BroadeningPeakReport[];
    held_out: number[];
    size: SizeEstimate;
    inverse_size_per_a: NonnegativeEstimate;
    strain: NonnegativeEstimate;
    conditional_covariance: [Pair, Pair];
    calibration_covariance_deg2: number[][];
    total_covariance_deg2: number[][];
    held_covariance_deg2: number[][];
    held_residual_deg: number[];
    scaled_condition: number;
    training_chi_square: number;
    training_degrees_of_freedom: number;
    max_held_z: number;
    notes: string[];
}
