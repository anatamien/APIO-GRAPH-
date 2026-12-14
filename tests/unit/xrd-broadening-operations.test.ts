import raw from '../fixtures/broadening-raw-reference.json' with {type:'json'};
import {expect,it,vi} from 'vitest';
import {calibrationFixture} from '../fixtures/xrdCalibration';
import {addPairs} from '../../src/domain/model';
import {dependencyIndex,invalidateDependents,invalidateDataEdit} from '../../src/domain/dependencies';
import {applyCalibration} from '../../src/features/analysis/xrd/calibration/operations';
import {assertBroadeningResult} from '../../src/features/analysis/xrd/broadening/validation';
import {applyBroadening,broadeningRequest,type BroadeningParameters} from '../../src/features/analysis/xrd/broadening/operations';
import type {BroadeningResult} from '../../src/features/analysis/xrd/broadening/types';
import {recomputeIds} from '../../src/features/analysis/recalculation';
import {validateProject} from '../../src/domain/project';
import {recomputeWithXrd} from '../../src/features/analysis/xrd/recompute';
import {XrdClient} from '../../src/features/analysis/xrd/client';

function fixture(){
 const f=calibrationFixture();
 const withCalibration=applyCalibration(f.project,f.project.series[0].id,f.parameters,f.result,'Fixture standard');
 const c=withCalibration.calculations[0],source=raw.centers_deg.flatMap((center,i)=>raw.offsets_deg.map((x,j)=>({x:center+x,y:raw.profiles[i][j],errorY:raw.sigma})));
 const project=addPairs(withCalibration,source,'Independent synthetic sample');
 const sourceId='dataset:'+project.datasets.at(-1)!.id;
 const {request:r}=f.result;
 const params:BroadeningParameters={version:1,calibrationId:c.id,calibrationSourceSha256:f.result.source_sha256,phaseId:'Sample',reviewedIsolated:true,
  scope:{instrument:r.instrument,conditions:r.conditions,geometry:r.geometry,wavelength:r.wavelength},zeroBound:.15,
  peaks:raw.centers_deg.map(center_deg=>({center_deg,range_deg:[center_deg-1,center_deg+1]})),heldOut:raw.holdout_indices,
  sigma:{kind:'dataset'}};
 const diag=(n:number,v:number)=>Array.from({length:n},(_,i)=>Array.from({length:n},(_,j)=>i===j?v:0));
 const result:BroadeningResult={version:1,engine_version:'apio-xrd-broadening-1',method:'lorentzian-size-strain-v1',phase_id:params.phaseId,source_sha256:'a'.repeat(64),calibration_source_sha256:params.calibrationSourceSha256,
  peaks:params.peaks.map(p=>({...p,lorentz_fwhm_deg:.1,conditional_variance_deg2:1e-6,d_lorentz_d_gaussian_square:-1,area:90,background:50,voigt_fwhm_deg:.2,reduced_chi_square:1})),
  held_out:[...params.heldOut],size:{kind:'interior',angstrom:250,interval95:[200,1/.003]},inverse_size_per_a:{kind:'interior',value:.004,interval95:[.003,.005]},
  strain:{kind:'upper-only',upper95_nominal:.001},conditional_covariance:[[1e-7,0],[0,1e-7]],calibration_covariance_deg2:diag(10,1e-6),total_covariance_deg2:diag(10,2e-6),
  held_covariance_deg2:diag(3,1e-6),held_residual_deg:[.001,.001,.001],scaled_condition:10,training_chi_square:1,training_degrees_of_freedom:5,max_held_z:1,notes:[]};
 return{project,sourceId,params,result,c};
}

it('builds a precise raw recipe and stores a scalar dependent on the calibration curve',()=>{
 const {project,sourceId,params,result,c}=fixture();
 const req=broadeningRequest(project,sourceId,params);
 expect(req.request.calibration).toEqual(c.data!.xrdCalibration!.request);
 expect(req.request.sigma.every(s=>s===raw.sigma)).toBe(true);
 assertBroadeningResult(result,req.request);
 const next=applyBroadening(project,sourceId,params,result);
 const calculated=next.calculations.at(-1)!;
 expect(next.schemaVersion).toBe('1.16.0');
 expect(calculated).toMatchObject({kind:'xrd-broadening',resultDatasetId:null,data:{xrdBroadening:result},summary:{formula:'conditional-size-strain'}});
 expect(calculated.sourceDatasetIds).toEqual([project.datasets.at(-1)!.id,c.resultDatasetId]);
 expect(next.datasets).toBe(project.datasets);
 const dirty=invalidateDependents(next,[c.sourceDatasetIds[0]]);
 expect(dependencyIndex(dirty).calculations.get(calculated.id)?.status).toBe('outdated');
 expect([...recomputeIds(dirty,[calculated.id])]).toEqual(expect.arrayContaining([c.id,calculated.id]));
 expect(applyBroadening(next,sourceId,params,result,calculated.id).calculations.at(-1)?.id).toBe(calculated.id);
});

it('refuses known doublets, stale calibration and unavailable absolute point noise',()=>{
 const {project,sourceId,params,c}=fixture();
 const sample=project.datasets.at(-1)!.id;
 const doublet={...project,extensions:{...project.extensions,diffractionRadiation:{[sample]:{wavelengths_a:[1.5406,1.5444]}}}};
 expect(()=>broadeningRequest(doublet,sourceId,params)).toThrow('XRD_BROADENING_SINGLE_LINE');
 const stale={...project,calculations:[{...c,status:'outdated' as const}]};
 expect(()=>broadeningRequest(stale,sourceId,params)).toThrow('XRD_BROADENING_CALIBRATION_STALE');
 const noNoise={...project,datasets:project.datasets.map(d=>d.id===sample?{...d,uncertainty:undefined,points:d.points.map(({x,y,id})=>({x,y,id}))}:d)};
 expect(()=>broadeningRequest(noNoise,sourceId,params)).toThrow('XRD_BROADENING_OBSERVATIONS');
 expect(broadeningRequest(noNoise,sourceId,{...params,sigma:{kind:'constant',value:.8}}).request.sigma[0]).toBe(.8);
});
it('recomputes the scalar using its existing calibration and invalidates on changed measurement uncertainty',async()=>{
 const {project,sourceId,params,result,c}=fixture();
 const saved=applyBroadening(project,sourceId,params,result);
 const calculation=saved.calculations.at(-1)!;
 expect(validateProject(saved).errors).toEqual([]);
 const sampleId=calculation.sourceDatasetIds[0];
 const dirty=invalidateDataEdit(saved,{...saved,datasets:saved.datasets.map(d=>d.id===sampleId?{...d,uncertainty:{x:{mode:'none'},y:{mode:'constant',value:.9}}}:d)},'Uncertainty');
 expect(dirty.calculations.at(-1)?.status).toBe('outdated');
 const run=vi.spyOn(XrdClient.prototype,'run').mockResolvedValue(result as never);
 try{
  const patches=await recomputeWithXrd(dirty,[calculation.id],new AbortController().signal);
  expect(run).toHaveBeenCalledWith(expect.objectContaining({action:'estimate-broadening-v1',request:expect.objectContaining({sigma:expect.arrayContaining([.9])})}),undefined);
  expect(patches).toEqual([{calculation:expect.objectContaining({id:calculation.id,status:'valid',resultDatasetId:null,data:{xrdBroadening:result}})}]);
  const mismatched={...dirty,calculations:dirty.calculations.map(a=>a.id===c.id?{...a,data:{xrdCalibration:{...a.data!.xrdCalibration!,source_sha256:'b'.repeat(64)}}}:a)};
  run.mockClear();
  const rejected=await recomputeWithXrd(mismatched,[calculation.id],new AbortController().signal);
  expect(run).not.toHaveBeenCalled();
  expect(rejected[0].calculation).toMatchObject({status:'invalid',summary:{errorCode:'XRD_BROADENING_CALIBRATION_STALE'}});
 }finally{run.mockRestore();}
});
