import type {Calculation,Dataset,ProjectDocument} from './model';
import type {XrdParameters} from '../features/analysis/xrd/types';
import {assertRefinementRecipe,assertRefinementReport,assertXrdAlgorithmVersion} from '../features/analysis/xrd/refinementValidation';
import {assertExclusionSummary,assertExclusionCoordinates,assertExclusionSource} from '../features/analysis/xrd/exclusions';
import {assertDecompositionParameters,assertDecompositionReport} from '../features/analysis/xrd/decomposition';
import {assertCalibrationLink} from '../features/analysis/xrd/calibration/link';
const finite=(v:unknown):v is number=>typeof v==='number'&&Number.isFinite(v);
const checkedCifs=new WeakSet<object>();
const checkedResults=new WeakSet<object>();
export function validateXrdCalculation(c:Calculation,calculations:Map<string,Calculation>,datasets:Map<string,Dataset>,previous?:ProjectDocument):string[]{
 const errors:string[]=[],bad=(code:string)=>errors.push(`/calculations/${c.id}: ${code}`);
 if(c.kind==='xrd-fit'){
  if(!c.resultDatasetId||c.status==='valid'&&!c.data?.xrd)bad('XRD_RESULT_MISSING');
  try{assertCalibrationLink(c,calculations,datasets,previous)}catch(e){bad(e instanceof Error?e.message:'XRD_CALIBRATION_LINK')}
  const p=c.parameters as unknown as XrdParameters,s=p.settings,phases=p.phases;
  if(!Array.isArray(phases)||!phases.length||phases.length>6)bad('XRD_CIF_INVALID');
  else if(!checkedCifs.has(phases)){if(phases.some(p=>!p||typeof p.id!=='string'||!/^[a-zA-Z0-9_-]{1,128}$/.test(p.id)||typeof p.name!=='string'||!p.name.trim()||p.name.length>300||typeof p.text!=='string'||new TextEncoder().encode(p.text).length>1024*1024)||new Set(phases.map(p=>p.id)).size!==phases.length)bad('XRD_CIF_INVALID');else checkedCifs.add(phases);}
  if(!s||typeof s!=='object'||!['counting','uncertainty'].includes(p.weightMode))bad('XRD_PARAMETERS_INVALID');
  else{
   if(![s.min_angle,s.max_angle,s.wavelength,s.ratio,s.background_step,s.background_flex,s.cell_range,s.zero_range].every(finite)||s.min_angle<0||s.max_angle>170||s.min_angle>=s.max_angle||s.wavelength<.1||s.wavelength>5||s.wavelength2!==null&&(!finite(s.wavelength2)||s.wavelength2<.1||s.wavelength2>5)||s.ratio<0||s.ratio>100||s.background_step<2||s.background_step>180||s.background_flex<0||s.background_flex>10||s.cell_range<0||s.cell_range>.5||s.zero_range<0||s.zero_range>1||typeof s.layered!=='boolean'||typeof s.wpd!=='boolean')bad('XRD_PARAMETERS_INVALID');
   if(s.instrument!==null&&(!Array.isArray(s.instrument)||s.instrument.length!==3||!s.instrument.every(finite)))bad('XRD_INSTRUMENT_INVALID');
   if(s.anchors!==null){const a=s.anchors;if(!a||typeof a.reviewed!=='boolean'||typeof a.source!=='string'||typeof a.independent_of_profile!=='boolean'||!Array.isArray(a.anchors)||a.anchors.length<4||a.anchors.length>64||a.anchors.some((v,i)=>!v||![v.two_theta_deg,v.level,v.tolerance].every(finite)||v.level<0||v.tolerance<=0||i>0&&v.two_theta_deg<=a.anchors[i-1].two_theta_deg))bad('XRD_ANCHORS_INVALID');}
  }
  const data=c.data?.xrd;
  try{assertDecompositionParameters(p);assertXrdAlgorithmVersion(p,c.algorithmVersion);if(p.refinement)assertRefinementRecipe(p.refinement,Array.isArray(phases)?phases.map(p=>p.id):[],undefined,s?.profile_model==='split-voigt');if(data){assertDecompositionReport(p,data);assertRefinementReport(p,data.engine_version,data.refinement);assertExclusionSummary(p,data.exclusions);}}catch(error){bad(error instanceof Error&&error.message.startsWith('XRD_EXCLUSION_')?error.message:'XRD_REFINEMENT');}
  if(data){if(c.status==='valid'&&(data.phases.length!==(s?.decomposition?0:phases?.length)||c.summary.rwp!==data.rwp_pct||Boolean(data.wpd)!==Boolean(s?.wpd)))bad('XRD_RESULT_INVALID');if(!checkedResults.has(data)){const before=errors.length;if(!s?.decomposition&&(Math.abs(data.phases.reduce((v,p)=>v+p.weight_pct,0)-100)>1e-6||data.phases.some(p=>p.weight_pct<0||(data.engine_version==='apio-xrd-5'?[p.size_a,p.size_sigma_a,p.size_001_a,p.size_001_sigma_a].some(v=>v!==null):!finite(p.size_a)||p.size_a<=0)||p.volume_a3<=0)))bad('XRD_RESULT_INVALID');if(data.wpd?.reflections.some(r=>r.phase>=data.wpd!.phases.length||r.integrated_intensity<0||r.fwhm_deg<=0))bad('XRD_REFLECTION_INVALID');if(errors.length===before)checkedResults.add(data);}}
  const d=datasets.get(c.resultDatasetId??'');if(c.status==='valid'&&(!d||d.points.length<40||d.points.length>200000||c.summary.n!==d.points.length))bad('XRD_GRID_INVALID');
  if(data?.exclusions&&d){
   const old=previous?.calculations.find(o=>o.id===c.id),oldPoints=previous?.datasets.find(o=>o.id===c.resultDatasetId)?.points,source=datasets.get(c.sourceDatasetIds[0]),oldSource=previous?.datasets.find(o=>o.id===c.sourceDatasetIds[0])?.points;
   // Only validateEdit supplies a previously validated immutable document.
   // An untrusted load/save always verifies every result coordinate.
   const same=old?.parameters===c.parameters&&old?.data===c.data&&oldPoints===d.points;
   if(!same)try{assertExclusionCoordinates(p,data.exclusions,d.points)}catch{bad('XRD_EXCLUSION_SUMMARY')}
   if(c.status==='valid'&&(!same||oldSource!==source?.points))try{assertExclusionSource(p,source?.points??[],d.points)}catch{bad('XRD_EXCLUSION_SOURCE')}
  }
 }else if(c.data?.xrd)bad('XRD_DATA_OWNER');
 if(c.kind==='xrd-output'){
  const master=calculations.get(String(c.parameters.masterCalculationId)),key=c.parameters.output,phases=Array.isArray(master?.parameters.phases)?master.parameters.phases as XrdParameters['phases']:[];
  if(!master||master.kind!=='xrd-fit'||!c.resultDatasetId||c.sourceDatasetIds.length!==2||c.sourceDatasetIds[0]!==master.resultDatasetId||c.sourceDatasetIds[1]!==master.sourceDatasetIds[0]||typeof key!=='string'||!['background','residual','wpd','wpd-residual'].includes(key)&&!phases.some(p=>p&&key===`phase:${p.id}`))bad('XRD_OUTPUT_DEPENDENCY');
 }
 return errors;
}
