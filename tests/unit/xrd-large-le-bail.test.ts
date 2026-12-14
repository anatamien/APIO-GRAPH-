import {describe,expect,it,vi} from 'vitest';
import {xrdFixture} from '../fixtures/xrd';
import {applyXrdFit,xrdRequest} from '../../src/features/analysis/xrd/operations';
import {changeXrdMethod} from '../../src/features/analysis/xrd/decompositionMode';
import {XrdClient} from '../../src/features/analysis/xrd/client';
import {recomputeWithXrd} from '../../src/features/analysis/xrd/recompute';
import {applyCalculationPatches} from '../../src/features/analysis/recalculation';

function fixture(stop:'converged'|'iteration-limit'='iteration-limit'){
 const {project,parameters:base,result}=xrdFixture();
 const parameters=changeXrdMethod(base,'le-bail');
 parameters.settings.decomposition!.solver='large-fixed-le-bail-v1';
 parameters.settings.radiation_lines=[{wavelength_a:1.5406,relative_intensity:100},{wavelength_a:1.5444,relative_intensity:49}];
 parameters.settings.ratio=0;
 result.engine_version='apio-xrd-10';
 result.phases=[];result.composition_sensitive=false;result.wpd=null;
 result.decomposition={
  method:'le-bail',intensity_constraint:'nonnegative',stop,iterations:stop==='converged'?32:5000,evaluations:1,
  phases:[{id:'reference',name:'Reference',space_group:'P m -3 m',cell:{a:5,b:5,c:5,alpha:90,beta:90,gamma:90},diagnostics:[]}],
  groups:[{id:'reference/1',phase_id:'reference',hkls:[[1,0,0]],two_theta_deg:17.72,integrated_intensity:50,sigma:null,inseparable:false}],
  intensity_rank:null,intensity_condition:null,correlations:null,gaussian_fwhm_deg:.15,lorentzian_fwhm_deg:.1,notes:[],
 };
 return {project,parameters,result,src:project.series[0].id};
}

describe('large fixed Le Bail',()=>{
 for(const stop of ['converged','iteration-limit'] as const)it(`persists the real ${stop} status, explicit spectrum and null diagnostics`,()=>{
  const {project,src,parameters,result}=fixture(stop);
  const doc=applyXrdFit(project,src,parameters,result,'Large Le Bail');
  expect(doc.schemaVersion).toBe('1.15.0');
  expect(doc.calculations[0]).toMatchObject({algorithmVersion:10,parameters:{settings:parameters.settings},
   data:{xrd:{engine_version:'apio-xrd-10',decomposition:{stop,intensity_rank:null,intensity_condition:null,correlations:null}}}});
  expect(doc.datasets[0].points).toEqual(project.datasets[0].points);
 });
 it('rejects mismatched solvers, legacy engines and any refinement',()=>{
  const {project,src,parameters,result}=fixture();
  const recipe=parameters.settings.decomposition!;
  for(const incompatible of [{method:'pawley'},{solver:'large-fixed-v1'},{refine_cell:true},{refine_zero:true},{refine_width:true}] as const){
   const invalid={...parameters,settings:{...parameters.settings,decomposition:{...recipe,...incompatible}}};
   expect(()=>xrdRequest(project,src,invalid)).toThrow('solver' in incompatible&&incompatible.solver==='large-fixed-v1'?'XRD_DECOMPOSITION_LONG_MODE':'XRD_DECOMPOSITION_LONG_SHARING_MODE');
  }
  for(const engine_version of ['apio-xrd-8','apio-xrd-9']){
   expect(()=>applyXrdFit(project,src,parameters,{...result,engine_version},'bad')).toThrow('XRD_ENGINE_MISMATCH');
  }
 });
 it('rejects synthetic uncertainty, rank, correlations and incorrect termination',()=>{
  const {project,src,parameters,result}=fixture(),report=result.decomposition!;
  for(const fake of [{intensity_rank:0},{intensity_condition:1},{correlations:[]},{stop:'fixed'},{stop:'stalled'},{evaluations:2},
   {groups:report.groups.map(g=>({...g,sigma:0}))}] as const){
   const bad={...result,decomposition:{...report,...fake}} as typeof result;
   expect(()=>applyXrdFit(project,src,parameters,bad,'bad')).toThrow('XRD_DECOMPOSITION_RESULT');
  }
 });
 it('recomputes the same recipe without changing dataset IDs or upgrading a limit to convergence',async()=>{
  const {project,src,parameters,result}=fixture();
  const original=applyXrdFit(project,src,parameters,result,'Large Le Bail'),master=original.calculations[0];
  const mock=vi.spyOn(XrdClient.prototype,'run').mockResolvedValue(result as never);
  try{
   const patches=await recomputeWithXrd(original,[master.id],new AbortController().signal);
   const updated=applyCalculationPatches(original,original,patches);
   expect(mock.mock.calls[0][0]).toMatchObject({request:{settings:{decomposition:{method:'le-bail',solver:'large-fixed-le-bail-v1'}}}});
   expect(updated.calculations[0]).toMatchObject({id:master.id,algorithmVersion:10,status:'valid',data:{xrd:{decomposition:{stop:'iteration-limit'}}}});
   expect(updated.datasets.map(d=>d.id)).toEqual(original.datasets.map(d=>d.id));
  }finally{mock.mockRestore()}
 });
});
