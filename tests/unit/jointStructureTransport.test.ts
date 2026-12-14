import {wireJointStructureCifCopy} from '../../src/features/analysis/xrd/structureCifCopy';
import {addPairs,createProject,type ProjectDocument} from '../../src/domain/model';
import {getJointStructureSnapshot,saveJointStructureSnapshot} from '../../src/features/analysis/xrd/jointStructureProject';
import {describe,expect,it} from 'vitest';
import {assertJointStructureReport,parseReviewedJointRecipe,wireJointStructureRequest,type JointStructureRequest} from '../../src/features/analysis/xrd/jointStructureTransport';

const sourceA='a'.repeat(64), sourceB='b'.repeat(64), ops='c'.repeat(64);
const phase=(source:string)=>({cif:'data_demo',source_sha256:source,operation_sha256:ops,
 dilation_bounds:[.99,1.01] as [number,number],reflections:[{hkl:[1,0,0] as [number,number,number],lorentz_polarization:1}]});
function fixture():JointStructureRequest{
 const x=Array.from({length:24},(_,i)=>10+i*.1);
 return {version:1,phases:[phase(sourceA),phase(sourceB)],x_deg:x,intensity:x.map(()=>9),
  sigma:x.map(()=>2),fixed_background:x.map(()=>-0),held_out:x.map((_,i)=>i>=20),
  geometry:{wavelength_a:1.5406,gaussian_fwhm_deg:.2,lorentzian_fwhm_deg:0},
  coordinate:{phase:0,site:1,direction:0,bounds:[-.02,.02]}};
}
const result=()=>({
 version:1,method:'joint-structure-pilot-v1',source_sha256:[sourceA,sourceB],operation_sha256:[ops,ops],
 request_sha256:'d'.repeat(64),result:{status:'supported-local',estimate:{dilation:[1,1],coordinate_offset:0,scales:[1,2]},
  calculated:Array(24).fill(9),train_chi2:0,holdout_chi2:0,fixed_holdout_chi2:1,at_numerical_floor:true,
  projected_rank:3,condition:1,train_points:20,held_points:4,profile_calls:23,solver_trials:['step','step','step']}
});
describe('joint structure transport',()=>{
 it('serializes every geometry value deliberately and rejects missing holdout points',()=>{
  const r=fixture();
  const wire=wireJointStructureRequest(r);
  expect(wire.action).toBe('fit-joint-structure-v1');
  expect(wire.request.fixed_background[0]).toBe('-0');
  expect(wire.request.geometry.wavelength_a).toBe('1.5406');
  expect(wire.request.phases[1].dilation_bounds).toEqual(['0.99','1.01']);
  expect(wire.request.phases[0].reflections[0].lorentz_polarization).toBe('1');
  r.held_out.fill(false);
  expect(()=>wireJointStructureRequest(r)).toThrow('XRD_JOINT_STRUCTURE_REQUEST');
 });
 it('binds the reviewed recipe to exact selected points, CIF order and wavelength',()=>{
  const r=fixture();
  const context={points:r.x_deg.map((x,i)=>({x,y:r.intensity[i]})),phases:r.phases.map(p=>({text:p.cif})),wavelength:1.5406};
  expect(parseReviewedJointRecipe(JSON.stringify(r),context)).toEqual(JSON.parse(JSON.stringify(r)));
  expect(()=>parseReviewedJointRecipe(JSON.stringify(r),{...context,wavelength:1.54439})).toThrow('XRD_JOINT_RECIPE_SOURCE');
  context.points[0].y=19;
  expect(()=>parseReviewedJointRecipe(JSON.stringify(r),context)).toThrow('XRD_JOINT_RECIPE_SOURCE');
 });
 it('binds ordered results and only exposes locally supported estimates',()=>{
  const r=fixture();
  expect(()=>assertJointStructureReport(result(),r)).not.toThrow();
  const stale=result();stale.source_sha256.reverse();
  expect(()=>assertJointStructureReport(stale,r)).toThrow('XRD_JOINT_STRUCTURE_RESULT');
  const absent=result();absent.result.status='not-separated';
  expect(()=>assertJointStructureReport(absent,r)).toThrow('XRD_JOINT_STRUCTURE_RESULT');
  expect(()=>assertJointStructureReport({...absent,result:{...absent.result,estimate:null,calculated:null}},r)).not.toThrow();
 });
});


describe('joint structural APH snapshot',()=>{
 it('round-trips the reviewed recipe and report without changing data or requiring a schema bump',()=>{
  const r=fixture();
  const p=addPairs(createProject(),r.x_deg.map((x,i)=>({x,y:r.intensity[i]})),'Control');
  const id=p.datasets[0].id;
  const saved=saveJointStructureSnapshot(p,id,r,result(),['First','Second']);
  expect(saved.datasets).toBe(p.datasets);
  expect(saved.series).toBe(p.series);
  expect(saved.calculations).toBe(p.calculations);
  expect(saved.schemaVersion).toBe(p.schemaVersion);
  const reopened=JSON.parse(JSON.stringify(saved)) as ProjectDocument;
  const restored=getJointStructureSnapshot(reopened);
  expect(restored?.status).toBe('linked');
  expect(Object.is(restored?.request.fixed_background[0],-0)).toBe(true);
  expect(restored?.report).toEqual(result());
  expect(restored?.phaseNames).toEqual(['First','Second']);
  expect(getJointStructureSnapshot(p)).toBeUndefined();
  reopened.datasets[0].points[0].y+=1;
  expect(getJointStructureSnapshot(reopened)?.status).toBe('stale');
  expect(()=>saveJointStructureSnapshot(reopened,id,r,result(),['First','Second'])).toThrow('XRD_JOINT_RECIPE_SOURCE');
 });
 it('does not save a refused result and ignores malformed or mismatched APH records',()=>{
  const r=fixture();
  const p=addPairs(createProject(),r.x_deg.map((x,i)=>({x,y:r.intensity[i]})),'Control');
  const rejected=result();rejected.result.status='not-separated';
  const refused={...rejected,result:{...rejected.result,estimate:null,calculated:null}};
  expect(()=>saveJointStructureSnapshot(p,p.datasets[0].id,r,refused,['First','Second'])).toThrow('XRD_JOINT_REPORT_UNSUPPORTED');
  const clean=saveJointStructureSnapshot(p,p.datasets[0].id,r,result(),['First','Second']);
  const key='apioJointStructurePilotV1';
  const raw=clean.extensions[key] as {request:Record<string,unknown>;report:ReturnType<typeof result>};
  const corrupt={...clean,extensions:{...clean.extensions,[key]:{...raw,request:{...raw.request,sigma:['NaN']}}}};
  expect(getJointStructureSnapshot(corrupt)).toBeUndefined();
  const swapped={...clean,extensions:{...clean.extensions,[key]:{...raw,report:{...raw.report,source_sha256:[sourceB,sourceA]}}}};
  expect(getJointStructureSnapshot(swapped)).toBeUndefined();
 });
});


it('can authorize one selected reviewed phase without handing the broker a path or estimate',()=>{
 const r=fixture();
 const job=wireJointStructureCifCopy(r,result(),1);
 expect(job).toEqual({action:'export-joint-structure-cif-v1',request:{
  version:1,phase:1,fit:wireJointStructureRequest(r).request,fit_request_sha256:'d'.repeat(64),
 }});
 r.phases[1].cif='changed after snapshot';
 expect(job.request.fit.phases[1].cif).toBe('data_demo');
 const bad=result();bad.result.status='active-bound';
 expect(()=>wireJointStructureCifCopy(fixture(),{...bad,result:{...bad.result,estimate:null,calculated:null}},0))
  .toThrow('XRD_STRUCTURE_EXPORT_UNSUPPORTED_FIT');
});
