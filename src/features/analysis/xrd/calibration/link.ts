import type {ProjectDocument,Calculation,Dataset} from '../../../../domain/model';
import {dependencyIndex,dependentCalculations} from '../../../../domain/dependencies';
import type {XrdParameters} from '../types';
import {assertCalibrationResult,validateCalibrationCalculation} from './validation';
import type {CalibrationRequest,CalibrationScope} from './types';
import {assertProfileCalibrationRange} from '../profile';
export function calibrationScopeOf(r:CalibrationRequest):CalibrationScope{return{instrument:r.instrument,conditions:r.conditions,geometry:r.geometry,wavelength:r.wavelength}}
function validScope(scope:CalibrationScope|undefined):scope is CalibrationScope{return!!scope&&typeof scope.instrument==='string'&&!!scope.instrument.trim()&&[...scope.instrument].length<=1000&&typeof scope.conditions==='string'&&!!scope.conditions.trim()&&[...scope.conditions].length<=1000&&scope.geometry==='bragg-brentano-symmetric'&&Number.isFinite(scope.wavelength)&&scope.wavelength>=.1&&scope.wavelength<=5}
export function calibrationScopeMatches(scope:CalibrationScope|undefined,r:CalibrationRequest):boolean{return validScope(scope)&&scope.instrument===r.instrument&&scope.conditions===r.conditions&&scope.geometry===r.geometry&&scope.wavelength===r.wavelength}
export function resolveXrdParameters(p:ProjectDocument,params:XrdParameters,editingId?:string):XrdParameters{
 if(params.settings.profile_model==='fcj-voigt'&&params.calibrationId!==undefined)throw new Error('XRD_FCJ_CALIBRATION_UNSUPPORTED');
 if(params.calibrationId===undefined)return params;
 const c=p.calculations.find(c=>c.id===params.calibrationId);
 if(!c||c.kind!=='xrd-calibration'||c.status!=='valid'||!c.resultDatasetId||!c.data?.xrdCalibration)throw new Error('XRD_CALIBRATION_STALE');
 const errors=validateCalibrationCalculation(c,new Map(p.datasets.map(d=>[d.id,d])));if(errors.length)throw new Error('XRD_CALIBRATION_RECORD');
 const r=c.data.xrdCalibration;assertCalibrationResult(r);
 if(!r.validation.passed||params.calibrationConditionsConfirmed!==true||!calibrationScopeMatches(params.calibrationScope,r.request))throw new Error('XRD_CALIBRATION_CONFIRM');
 const s=params.settings;if(s.wavelength!==r.request.wavelength||s.wavelength2!==null&&s.ratio>0||s.min_angle<r.range[0]||s.max_angle>r.range[1])throw new Error('XRD_CALIBRATION_SCOPE');
 assertProfileCalibrationRange(params,r.range);
 if(editingId){const own=p.calculations.find(v=>v.id===editingId)?.resultDatasetId;if(own&&dependentCalculations(dependencyIndex(p),[own]).has(c.id))throw new Error('MATH_CYCLIC_CALCULATION');}
 return{...params,settings:{...s,instrument:[...r.coefficients]}};
}
export function assertCalibrationLink(c:Calculation,calculations:Map<string,Calculation>,datasets:Map<string,Dataset>,previous?:ProjectDocument){
 const p=c.parameters as unknown as XrdParameters;
 if(p.settings?.profile_model==='fcj-voigt'&&p.calibrationId!==undefined)throw new Error('XRD_FCJ_CALIBRATION_UNSUPPORTED');
 if(p.calibrationId===undefined){if(c.sourceDatasetIds.length!==1||p.calibrationConditionsConfirmed!==undefined||p.calibrationScope!==undefined)throw new Error('XRD_CALIBRATION_LINK');return}
 const calibration=calculations.get(p.calibrationId),r=calibration?.data?.xrdCalibration;
 if(!calibration||calibration.kind!=='xrd-calibration'||!r||c.sourceDatasetIds.length!==2||c.sourceDatasetIds[1]!==calibration.resultDatasetId||c.sourceDatasetIds[0]===c.sourceDatasetIds[1]||p.calibrationConditionsConfirmed!==true||!validScope(p.calibrationScope))throw new Error('XRD_CALIBRATION_LINK');
 if(c.status==='valid'){
  if(calibration.status!=='valid'||validateCalibrationCalculation(calibration,datasets,previous).length||!r.validation.passed)throw new Error('XRD_CALIBRATION_STALE');
  if(!calibrationScopeMatches(p.calibrationScope,r.request))throw new Error('XRD_CALIBRATION_CONFIRM');
  assertProfileCalibrationRange(p,r.range);
  if(!p.settings.instrument||p.settings.instrument.some((v,i)=>v!==r.coefficients[i])||p.settings.wavelength!==r.request.wavelength||p.settings.wavelength2!==null&&p.settings.ratio>0||p.settings.min_angle<r.range[0]||p.settings.max_angle>r.range[1])throw new Error('XRD_CALIBRATION_SCOPE');
 }
}

export function manualXrdInstrument(q:XrdParameters):XrdParameters{
 const {calibrationId:_,calibrationConditionsConfirmed:__,calibrationScope:___,...manual}=q;void _;void __;void ___;
 return q.settings.profile_model==='fcj-voigt'?{...manual,settings:{...manual.settings,instrument:null}}:manual;
}
