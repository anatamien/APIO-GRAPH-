export interface XrdCif {id:string;name:string;text:string}
export interface XrdAnchor {two_theta_deg:number;level:number;tolerance:number}
export interface XrdSettings {
 min_angle:number;max_angle:number;wavelength:number;wavelength2:number|null;ratio:number;
 background_step:number;background_flex:number;cell_range:number;zero_range:number;layered:boolean;instrument:[number,number,number]|null;wpd:boolean;
 anchors:{anchors:XrdAnchor[];reviewed:boolean;source:string;independent_of_profile:boolean}|null;
}
export interface XrdParameters {phases:XrdCif[];settings:XrdSettings;weightMode:'counting'|'uncertainty'}
export interface XrdCell {a:number;b:number;c:number;alpha:number;beta:number;gamma:number}
export interface XrdPhase {
 name:string;cif:string;space_group:string;cell:XrdCell;cell_sigma:(number|null)[];volume_a3:number;size_a:number;size_sigma_a:number|null;size_001_a:number|null;size_001_sigma_a:number|null;weight_pct:number;active:boolean;weight_sigma_pp:number|null;weight_background_shift_pp:number;weight_nearby_fit_range_pct:[number,number];cif_diagnostics:string[];
}
export interface XrdDiagnostics {method:string;source:string;reviewed:boolean;anchors:XrdAnchor[];maximum_initial_support_error_in_tolerances:number;maximum_refined_shift_in_tolerances:number;maximum_refined_support_error_in_tolerances:number;restraints_are_hard_bounds:boolean;relative_restraint_scale_pct:number}
export interface XrdWpdSummary {
 rwp_pct:number;cif_rwp_pct:number;zero_shift_deg:number;fwhm_reference_angles_deg:number[];starts:number;asymmetric:boolean;
 phases:{name:string;cell:XrdCell;apparent_size_a:number;fwhm_at_2theta_deg:number[];active_lines:number;reached_bound:boolean}[];
 reflections:{phase:number;hkl:number[];two_theta_deg:number;fwhm_deg:number;scherrer_apparent_a:number;integrated_intensity:number}[];
}
export interface XrdData {version:1;engine_version:string;phases:XrdPhase[];rwp_pct:number;zero_shift_deg:number;notes:string[];composition_sensitive:boolean;background_diagnostics:XrdDiagnostics|null;elapsed_ms:number;wpd:XrdWpdSummary|null}
export type XrdValues=number[]|Float64Array;
export interface XrdResult extends Omit<XrdData,'version'|'wpd'> {
 x:XrdValues;observed:XrdValues;calculated:XrdValues;background:XrdValues;residual:XrdValues;weights:XrdValues;
 contributions:{phase_id:string;name:string;values:XrdValues}[];
 wpd:{summary:XrdWpdSummary;profile:XrdValues;background:XrdValues;residual:XrdValues}|null;
}
export interface ImportedXrdScan {bank:number|null;x:number[];y:number[];weights:number[];radiation:{wavelengths_a:number[];relative_intensity:number[];source:string};meta:Record<string,string>}
export type XrdRequest={action:'fit';request:{x:number[];y:number[];weights:number[]|null;phases:XrdCif[];settings:XrdSettings}}|{action:'read';name:string;bytes:number[]};
export const initialXrdSettings=():XrdSettings=>({min_angle:5.5,max_angle:75,wavelength:0,wavelength2:null,ratio:.497,background_step:3,background_flex:1,cell_range:.04,zero_range:.15,layered:false,instrument:null,wpd:false,anchors:null});
