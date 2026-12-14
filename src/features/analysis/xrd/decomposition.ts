import {assertRadiationLines} from './spectrum';
import type {XrdParameters,XrdData,XrdDecompositionSettings} from './types';

const finite=(v:unknown):v is number=>typeof v==='number'&&Number.isFinite(v);
const keys=(v:object,allowed:string[])=>Object.keys(v).every(k=>allowed.includes(k));
export function largeSolverFor(method:XrdDecompositionSettings['method']){
 return method==='pawley'?'large-fixed-v1':'large-fixed-le-bail-v1';
}
export function decompositionAlgorithm(d:XrdDecompositionSettings):7|8|9|10{
 if(d.solver===undefined)return d.method==='pawley'?7:8;
 if(d.solver!==largeSolverFor(d.method)||d.refine_cell!==false||d.refine_zero!==false||d.refine_width!==false){
  throw new Error(d.solver==='large-fixed-le-bail-v1'?'XRD_DECOMPOSITION_LONG_SHARING_MODE':'XRD_DECOMPOSITION_LONG_MODE');
 }
 return d.method==='pawley'?9:10;
}
/** Dedicated free-intensity recipes cannot inherit structural or WPD controls. */
export function assertDecompositionParameters(p:XrdParameters):void{
 const s=p.settings,d=s.decomposition;assertRadiationLines(s);if(d===undefined)return;
 if(!d||!keys(d,['method','solver','gaussian_fwhm_deg','lorentzian_fwhm_deg','refine_cell','refine_zero','refine_width'])||!['pawley','le-bail'].includes(d.method)||s.profile_model!=='voigt'||s.fcj_geometry!==undefined||s.wpd||s.layered||p.refinement!==undefined||p.calibrationId!==undefined)throw new Error('XRD_DECOMPOSITION_MODE');
 decompositionAlgorithm(d);
 const g=d.gaussian_fwhm_deg,l=d.lorentzian_fwhm_deg;
 if(!finite(g)||!finite(l)||g<0||l<0||g>7||l>7||g+l<.045||g+l>7)throw new Error('XRD_DECOMPOSITION_WIDTH');
 if(['refine_cell','refine_zero','refine_width'].some(k=>typeof d[k as 'refine_cell']!=='boolean'))throw new Error('XRD_DECOMPOSITION_MODE');
}
/** These reports contain no structural scales, phase fractions or Scherrer sizes. */
export function assertDecompositionReport(p:XrdParameters,data:Pick<XrdData,'engine_version'|'decomposition'|'phases'|'composition_sensitive'|'refinement'>&{wpd:unknown}):void{
 const d=p.settings.decomposition,r=data.decomposition;
 if(!d){if(r!==undefined)throw new Error('XRD_DECOMPOSITION_RESULT');return}
 assertDecompositionParameters(p);
 const large=d.solver!==undefined;
 if(data.engine_version!==`apio-xrd-${decompositionAlgorithm(d)}`)throw new Error('XRD_ENGINE_MISMATCH');
 const bad=()=>{throw new Error('XRD_DECOMPOSITION_RESULT')};
 if(!r||r.method!==d.method||r.intensity_constraint!=='nonnegative'||data.phases.length||data.wpd!==null||data.refinement!==undefined||data.composition_sensitive||!['converged','iteration-limit','fixed','stalled'].includes(r.stop)||!Number.isInteger(r.iterations)||r.iterations<0||!Number.isInteger(r.evaluations)||r.evaluations<1||!Array.isArray(r.phases)||r.phases.length!==p.phases.length||!Array.isArray(r.groups)||r.groups.length<1||r.groups.length>1024||!Array.isArray(r.notes))return bad();
 const phaseIds=new Set(p.phases.map(p=>p.id)),seenPhases=new Set<string>(),groupIds=new Set<string>();
 for(const phase of r.phases){
  if(!phase||!phaseIds.has(phase.id)||seenPhases.has(phase.id)||typeof phase.name!=='string'||typeof phase.space_group!=='string'||!phase.cell||!Array.isArray(phase.diagnostics)||phase.diagnostics.some(n=>typeof n!=='string'))return bad();
  seenPhases.add(phase.id);const c=phase.cell;
  if(![c.a,c.b,c.c,c.alpha,c.beta,c.gamma].every(finite)||Math.min(c.a,c.b,c.c)<=0||[c.alpha,c.beta,c.gamma].some(a=>a<=0||a>=180))return bad();
  const [a,b,g]=[c.alpha,c.beta,c.gamma].map(a=>Math.cos(a*Math.PI/180));if(1+2*a*b*g-a*a-b*b-g*g<=0)return bad();
 }
 for(const group of r.groups){
  if(!group||typeof group.id!=='string'||!group.id||groupIds.has(group.id)||!phaseIds.has(group.phase_id)||!Array.isArray(group.hkls)||!group.hkls.length||group.hkls.some(h=>!Array.isArray(h)||h.length!==3||!h.every(Number.isSafeInteger)||h.every(v=>v===0))||!finite(group.two_theta_deg)||!finite(group.integrated_intensity)||group.integrated_intensity<0||typeof group.inseparable!=='boolean'||group.sigma!==null&&(!finite(group.sigma)||group.sigma<0||d.method==='le-bail'||large))return bad();
  groupIds.add(group.id);
 }
 const n=r.groups.length;
 const rank=r.intensity_rank;
 if(large){
  // Le Bail can exhaust its sharing budget; never present that iterate as convergence.
  const allowedStop=r.stop==='converged'||(d.method==='le-bail'&&r.stop==='iteration-limit');
  if(rank!==null||r.intensity_condition!==null||r.correlations!==null||!allowedStop||r.evaluations!==1)return bad();
 }else if(rank===null||!Number.isInteger(rank)||rank<0||rank>n||(rank<n?r.intensity_condition!==null:!finite(r.intensity_condition)||r.intensity_condition<1)||!Array.isArray(r.correlations))return bad();
 if(![r.gaussian_fwhm_deg,r.lorentzian_fwhm_deg].every(v=>finite(v)&&v>=0&&v<=7)||r.gaussian_fwhm_deg+r.lorentzian_fwhm_deg<.045||r.gaussian_fwhm_deg+r.lorentzian_fwhm_deg>7||r.notes.some(n=>typeof n!=='string'))return bad();
 if(!d.refine_width&&(r.gaussian_fwhm_deg!==d.gaussian_fwhm_deg||r.lorentzian_fwhm_deg!==d.lorentzian_fwhm_deg))return bad();
 const pairs=new Set<string>();
 for(const pair of r.correlations??[]){const key=[pair.first,pair.second].sort().join('\0');if(!groupIds.has(pair.first)||!groupIds.has(pair.second)||pair.first===pair.second||pairs.has(key)||!finite(pair.value)||Math.abs(pair.value)>1+1e-12)return bad();pairs.add(key)}
}
