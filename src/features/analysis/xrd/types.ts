export interface XrdCif {id:string;name:string;text:string}
export interface XrdAnchor {two_theta_deg:number;level:number;tolerance:number}
export type XrdExclusionRange=[number,number];
export interface XrdExclusionSummary {ranges:XrdExclusionRange[];included_count:number;excluded_count:number}
export interface XrdDecompositionSettings {method:'pawley'|'le-bail';solver?:'large-fixed-v1'|'large-fixed-le-bail-v1';gaussian_fwhm_deg:number;lorentzian_fwhm_deg:number;refine_cell:boolean;refine_zero:boolean;refine_width:boolean}
export interface XrdRadiationLine {wavelength_a:number;relative_intensity:number}
export interface XrdSettings {
 radiation_lines?:XrdRadiationLine[];
 decomposition?:XrdDecompositionSettings;
 profile_model?:'voigt'|'split-voigt'|'fcj-voigt';
 fcj_geometry?:import('./fcj').XrdFcjGeometry;
 min_angle:number;max_angle:number;wavelength:number;wavelength2:number|null;ratio:number;
 background_step:number;background_flex:number;cell_range:number;zero_range:number;layered:boolean;instrument:[number,number,number]|null;wpd:boolean;
 anchors:{anchors:XrdAnchor[];reviewed:boolean;source:string;independent_of_profile:boolean}|null;
 excluded_ranges?:XrdExclusionRange[];
}
export interface XrdParameterSpec {id:string;label:string;unit:string;value:number;lower:number;upper:number;scale:number;refine:boolean}
export interface XrdParameterOverride {id:string;value?:number;lower?:number;upper?:number;refine?:boolean}
export interface XrdParameterLink {target:string;source:string;factor:number;offset:number}
export interface XrdRefinementRecipe {version:1;algorithm:'bounded-lm-v1';overrides:XrdParameterOverride[];links:XrdParameterLink[]}
export interface XrdRefinementReport {
 version:1;algorithm:'bounded-lm-v1';warm_start:'apio-xrd-1'|'masked-pattern-search-v1'|'voigt-pattern-search-v1'|'split-voigt-pattern-search-v1'|'fcj-voigt-pattern-search-v1';stop:'gradient'|'step'|'objective'|'iteration-limit'|'stalled'|'fixed';
 iterations:number;evaluations:number;independent_ids:string[];parameters:(XrdParameterSpec&{state:'fixed'|'refined'|'linked';at_bound:boolean})[];
 objective_sse:number;observation_sse:number;rank:number;condition:number|null;correlations:number[][]|null;
}
export interface XrdParameters {calibrationId?:string;calibrationConditionsConfirmed?:boolean;calibrationScope?:import('./calibration/types').CalibrationScope;phases:XrdCif[];settings:XrdSettings;weightMode:'counting'|'uncertainty';refinement?:XrdRefinementRecipe}
export interface XrdCell {a:number;b:number;c:number;alpha:number;beta:number;gamma:number}
export interface XrdDecompositionReport {
 method:'pawley'|'le-bail';intensity_constraint:'nonnegative';stop:'converged'|'iteration-limit'|'fixed'|'stalled';iterations:number;evaluations:number;
 phases:{id:string;name:string;space_group:string;cell:XrdCell;diagnostics:string[]}[];
 groups:{id:string;phase_id:string;hkls:number[][];two_theta_deg:number;integrated_intensity:number;sigma:number|null;inseparable:boolean}[];
 intensity_rank:number|null;intensity_condition:number|null;correlations:{first:string;second:string;value:number}[]|null;
 gaussian_fwhm_deg:number;lorentzian_fwhm_deg:number;notes:string[];
}
export interface XrdPhase {
 name:string;cif:string;space_group:string;cell:XrdCell;cell_sigma:(number|null)[];volume_a3:number;size_a:number|null;size_sigma_a:number|null;size_001_a:number|null;size_001_sigma_a:number|null;weight_pct:number;active:boolean;weight_sigma_pp:number|null;weight_background_shift_pp:number;weight_nearby_fit_range_pct:[number,number];cif_diagnostics:string[];
}
export interface XrdDiagnostics {method:string;source:string;reviewed:boolean;anchors:XrdAnchor[];maximum_initial_support_error_in_tolerances:number;maximum_refined_shift_in_tolerances:number;maximum_refined_support_error_in_tolerances:number;restraints_are_hard_bounds:boolean;relative_restraint_scale_pct:number}
export interface XrdWpdSummary {
 rwp_pct:number;cif_rwp_pct:number;zero_shift_deg:number;fwhm_reference_angles_deg:number[];starts:number;asymmetric:boolean;
 phases:{name:string;cell:XrdCell;apparent_size_a:number;fwhm_at_2theta_deg:number[];active_lines:number;reached_bound:boolean}[];
 reflections:{phase:number;hkl:number[];two_theta_deg:number;fwhm_deg:number;scherrer_apparent_a:number;integrated_intensity:number}[];
}
export interface XrdData {version:1;engine_version:string;phases:XrdPhase[];rwp_pct:number;zero_shift_deg:number;notes:string[];composition_sensitive:boolean;background_diagnostics:XrdDiagnostics|null;elapsed_ms:number;wpd:XrdWpdSummary|null;refinement?:XrdRefinementReport;exclusions?:XrdExclusionSummary;decomposition?:XrdDecompositionReport}
export type XrdValues=number[]|Float64Array;
export interface XrdResult extends Omit<XrdData,'version'|'wpd'> {
 x:XrdValues;observed:XrdValues;calculated:XrdValues;background:XrdValues;residual:XrdValues;weights:XrdValues;
 contributions:{phase_id:string;name:string;values:XrdValues}[];
 wpd:{summary:XrdWpdSummary;profile:XrdValues;background:XrdValues;residual:XrdValues}|null;
}
export interface ImportedXrdScan {bank:number|null;x:number[];y:number[];weights:number[];radiation:{wavelengths_a:number[];relative_intensity:number[];source:string};meta:Record<string,string>}
export type XrdRequest=
 | {action:'fit-structure-fixed-adp-catalog-v1';request:import('./structureTransport').CatalogBoundStructureFitRequest}
 | {action:'inspect-structure-fixed-adp-v1';request:import('./structureInspectTransport').StructureInspectRequest}
 | {action:'fit-joint-structure-v1';request:import('./jointStructureTransport').JointStructureRequest}
 | {action:'fit-structure-fixed-adp-v1';request:import('./structureTransport').StructureFitRequest}
 | {action:'preview-vesta-operations-v1';request:import('./structureInspectTransport').StructureInspectRequest}|{action:'summarize-structure-catalog-fixed-adp-v1';request:import('./structureCatalogTransport').StructureCatalogRequest}|{action:'summarize-structure-catalog-v1';request:import('./structureCatalogTransport').StructureCatalogRequest}|{action:'inspect-structure-v1';request:import('./structureInspectTransport').StructureInspectRequest}|{action:'fit-structure-v1';request:import('./structureTransport').StructureFitRequest}|{action:'estimate-broadening-v1';request:import('./broadening/types').BroadeningRequest}|{action:'rmrsln';bytes:Uint8Array;branch:string|null}|{action:'rmrsln-preview-v1';request:import('./rmrsln/replayTransport').ArchiveReplayRequest}|{action:'calibrate-widths';request:import('./calibration/types').CalibrationRequest}|{action:'fit';request:{x:number[];y:number[];weights:number[]|null;phases:XrdCif[];settings:XrdSettings;refinement?:XrdRefinementRecipe}}|{action:'read';name:string;bytes:number[]}|{action:'parameters';phases:XrdCif[];settings:XrdSettings};
export const initialXrdSettings=():XrdSettings=>({min_angle:5.5,max_angle:75,wavelength:0,wavelength2:null,ratio:.497,background_step:3,background_flex:1,cell_range:.04,zero_range:.15,layered:false,instrument:null,wpd:false,anchors:null});
