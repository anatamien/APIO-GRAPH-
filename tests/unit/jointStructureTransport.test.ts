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
