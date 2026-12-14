import {largeSolverFor} from './decomposition';
import {clearRadiationLines} from './spectrum';
import type {XrdDecompositionSettings,XrdParameters,XrdSettings} from './types';

export type XrdAnalysisMethod='structural'|XrdDecompositionSettings['method'];
export type StructuralModeSnapshot=Pick<XrdParameters,'calibrationId'|'calibrationConditionsConfirmed'|'calibrationScope'|'refinement'>&{settings:Pick<XrdSettings,'profile_model'|'fcj_geometry'|'layered'|'instrument'|'wpd'>};
export function captureStructuralMode(p:XrdParameters):StructuralModeSnapshot{
 return structuredClone({settings:{profile_model:p.settings.profile_model,fcj_geometry:p.settings.fcj_geometry,layered:p.settings.layered,instrument:p.settings.instrument,wpd:p.settings.wpd},calibrationId:p.calibrationId,calibrationConditionsConfirmed:p.calibrationConditionsConfirmed,calibrationScope:p.calibrationScope,refinement:p.refinement});
}

/** Only an explicit opt-in may select the fixed solver for the active method. */
export function setLargeDecomposition(recipe:XrdDecompositionSettings,enabled:boolean):XrdDecompositionSettings{
 if(enabled)return {...recipe,solver:largeSolverFor(recipe.method),refine_cell:false,refine_zero:false,refine_width:false};
 const legacy={...recipe};
 delete legacy.solver;
 return legacy;
}

/** Preserve shared data/radiation/background edits, while changing only method-specific settings. */
export function changeXrdMethod(p:XrdParameters,method:XrdAnalysisMethod,structural?:StructuralModeSnapshot,decomposition?:XrdDecompositionSettings):XrdParameters{
 const next={...p,settings:{...(method==='structural'?clearRadiationLines(p.settings):p.settings)}};
 delete next.calibrationId;delete next.calibrationConditionsConfirmed;delete next.calibrationScope;delete next.refinement;
 delete next.settings.fcj_geometry;delete next.settings.profile_model;
 if(method==='structural'){
  delete next.settings.decomposition;
  Object.assign(next.settings,structural?.settings??{layered:false,instrument:null,wpd:false});
  if(structural){const {settings:_settings,...rest}=structuredClone(structural);Object.assign(next,rest)}
  // Historical masked structural fits still require the controlled branch.
  if(next.settings.excluded_ranges?.length&&!next.refinement)next.refinement={version:1,algorithm:'bounded-lm-v1',overrides:[],links:[]};
 }else{
  next.settings.decomposition={...(p.settings.decomposition??decomposition??{gaussian_fwhm_deg:.15,lorentzian_fwhm_deg:.1,refine_cell:false,refine_zero:false,refine_width:false}),method};
  // Widths can be restored from method history, but a solver must not be inherited.
  if(method!==p.settings.decomposition?.method)delete next.settings.decomposition.solver;
  next.settings.profile_model='voigt';next.settings.layered=false;next.settings.wpd=false;
  if(!p.settings.decomposition)next.settings.instrument=null;
 }
 return next;
}
