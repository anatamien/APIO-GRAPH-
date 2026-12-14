import {expect,it} from 'vitest';
import validate from '../../src/domain/generated/aphValidator.js';
import {validateProject} from '../../src/domain/project';
import {createProject,id} from '../../src/domain/model';
import {readWorkspace,writeWorkspace} from '../../src/features/workspace/archive';
import {xrdFixture} from '../fixtures/xrd';

// Wire-format fixture: check the standalone schema independently of runtime XRD guards.
function sample(){
 const {project,parameters}=xrdFixture();
 const phase=parameters.phases[0];
 const widths={gaussian_fwhm_deg:.15,lorentzian_fwhm_deg:.1};
 const recipe={method:'pawley',solver:'large-fixed-v1',...widths,refine_cell:false,refine_zero:false,refine_width:false};
 const settings={...parameters.settings,wpd:false,layered:false,profile_model:'voigt',decomposition:recipe,wavelength2:null,ratio:0,
  radiation_lines:[{wavelength_a:parameters.settings.wavelength,relative_intensity:1}]};
 const report={
  method:'pawley',intensity_constraint:'nonnegative',stop:'converged',iterations:5,evaluations:1,...widths,notes:[],
  phases:[{id:phase.id,name:phase.name,space_group:'P 1',cell:{a:5,b:5,c:5,alpha:90,beta:90,gamma:90},diagnostics:[]}],
  groups:[{id:'g0',phase_id:phase.id,hkls:[[1,0,0]],two_theta_deg:15,integrated_intensity:2,sigma:null,inseparable:false}],
  intensity_rank:null,intensity_condition:null,correlations:null
 };
 const xrd={version:1,engine_version:'apio-xrd-9',phases:[],rwp_pct:.2,zero_shift_deg:0,notes:[],composition_sensitive:false,
  background_diagnostics:null,elapsed_ms:1,wpd:null,decomposition:report};
 const fit={id:id(),kind:'xrd-fit',sourceDatasetIds:[project.datasets[0].id],resultDatasetId:id(),
  parameters:{...parameters,settings},algorithmVersion:9,status:'valid',summary:{rwp:.2},data:{xrd}};
 const document={...project,schemaVersion:'1.14.0',calculations:[fit]};
 return {document,fit,settings,recipe,xrd,report};
}

it('routes only fixed Pawley 9 through APH 1.14 and keeps the APH 1.13 spectral branch intact',()=>{
 const {document,fit,recipe,xrd,report}=sample();
 expect(validate(document)).toBe(true);
 for(const schemaVersion of ['1.12.0','1.13.0','1.17.0'])expect(validate({...document,schemaVersion})).toBe(false);
 const legacy=structuredClone(fit);
 legacy.algorithmVersion=7;
 legacy.data.xrd.engine_version='apio-xrd-7';
 Reflect.deleteProperty(legacy.parameters.settings.decomposition,'solver');
 Object.assign(legacy.data.xrd.decomposition,{intensity_rank:1,intensity_condition:1,correlations:[]});
 expect(validate({...document,schemaVersion:'1.13.0',calculations:[legacy]})).toBe(true);
 expect(validate({...document,calculations:[legacy,fit]})).toBe(true);
 fit.algorithmVersion=7;expect(validate(document)).toBe(false);fit.algorithmVersion=9;
 xrd.engine_version='apio-xrd-7';expect(validate(document)).toBe(false);xrd.engine_version='apio-xrd-9';
 Reflect.deleteProperty(recipe,'solver');expect(validate(document)).toBe(false);
 Object.assign(recipe,{solver:'large-fixed-v1'});Object.assign(report,{solver:'large-fixed-v1'});
 expect(validate(document)).toBe(false);
});

it('requires explicit null diagnostics and converged, fixed, nonstructural Pawley data',()=>{
 for(const change of [{method:'le-bail'},{solver:'other'},{refine_cell:true},{refine_width:true},{refine_zero:true}]){
  const {document,recipe}=sample();Object.assign(recipe,change);expect(validate(document)).toBe(false);
 }
 for(const change of [{method:'le-bail'},{stop:'iteration-limit'},{correlations:[]},{intensity_condition:1},{intensity_rank:0}]){
  const {document,report}=sample();Object.assign(report,change);expect(validate(document)).toBe(false);
 }
 for(const key of ['intensity_rank','intensity_condition','correlations']){
  const {document,report}=sample();Reflect.deleteProperty(report,key);expect(validate(document)).toBe(false);
 }
 for(const change of [{profile_model:'split-voigt'},{wpd:true},{layered:true},{radiation_lines:[]},{ratio:1}]){
  const {document,settings}=sample();Object.assign(settings,change);expect(validate(document)).toBe(false);
 }
 const {document,fit}=sample();
 Reflect.deleteProperty(fit,'data');expect(validate(document)).toBe(false);
 fit.status='outdated';expect(validate(document)).toBe(true);
});

it('bounds large Pawley reports at 1024 groups with no invented standard errors',()=>{
 const {document,report}=sample(),group=report.groups[0];
 report.groups=Array.from({length:1024},(_,i)=>({...group,id:String(i)}));
 expect(validate(document)).toBe(true);
 report.groups.push(group);expect(validate(document)).toBe(false);
 report.groups.pop();
 Object.assign(report.groups[0],{sigma:0});expect(validate(document)).toBe(false);
 Reflect.deleteProperty(report.groups[0],'sigma');expect(validate(document)).toBe(false);
});

it('records graph-1.14 for an inactive workspace tab alongside older documents',async()=>{
 const active=id(),other=id(),older={...createProject(),schemaVersion:'1.13.0'},newer={...createProject(),schemaVersion:'1.14.0'};
 const archive=await readWorkspace(await writeWorkspace({id:id(),activeId:active,tabs:[
  {id:active,label:'Previous',project:older},{id:other,label:'Large fixed',project:newer}
 ]}));
 expect(archive.manifest.required).toEqual(expect.arrayContaining(['graph-1.13','graph-1.14']));
 expect(archive.graph(active).schemaVersion).toBe('1.13.0');
 expect(archive.graph(other).schemaVersion).toBe('1.14.0');
});

function largeLeBail(){
 const f=sample();
 f.document.schemaVersion='1.15.0';
 f.fit.algorithmVersion=10;
 f.recipe.method=f.report.method='le-bail';
 f.recipe.solver='large-fixed-le-bail-v1';
 f.xrd.engine_version='apio-xrd-10';
 return f;
}

it('keeps dense Le Bail 8 and Pawley 9 intact beside long Le Bail 10, including its iteration limit',()=>{
 const {document,fit,report}=largeLeBail();
 expect(validate(document)).toBe(true);
 report.stop='iteration-limit';
 expect(validate(document)).toBe(true);
 for(const schemaVersion of ['1.13.0','1.14.0','1.17.0'])expect(validate({...document,schemaVersion})).toBe(false);
 const pawley=sample(),dense=largeLeBail();
 dense.fit.algorithmVersion=8;
 dense.xrd.engine_version='apio-xrd-8';
 Reflect.deleteProperty(dense.recipe,'solver');
 Object.assign(dense.report,{intensity_rank:1,intensity_condition:1,correlations:[]});
 expect(validate({...dense.document,schemaVersion:'1.13.0'})).toBe(true);
 const mixed={...document,calculations:[dense.fit,pawley.fit,fit]};
 expect(validate(mixed)).toBe(true);
 pawley.report.stop='iteration-limit';expect(validate(mixed)).toBe(false);
 pawley.report.stop='converged';Object.assign(dense.report,{intensity_rank:null});
 expect(validate(mixed)).toBe(false);
});

it('rejects crossed Le Bail solver/version pairs, refinements and fabricated diagnostics',()=>{
 for(const version of [8,9]){
  const {document,fit,xrd}=largeLeBail();
  fit.algorithmVersion=version;expect(validate(document)).toBe(false);
  fit.algorithmVersion=10;xrd.engine_version='apio-xrd-'+version;expect(validate(document)).toBe(false);
 }
 for(const change of [{method:'pawley'},{solver:'large-fixed-v1'},{solver:undefined},{refine_cell:true},{refine_zero:true},{refine_width:true}]){
  const {document,recipe}=largeLeBail();Object.assign(recipe,change);expect(validate(document)).toBe(false);
 }
 for(const change of [{method:'pawley'},{stop:'fixed'},{stop:'stalled'},{evaluations:2},{correlations:[]},{intensity_rank:0},{intensity_condition:1}]){
  const {document,report}=largeLeBail();Object.assign(report,change);expect(validate(document)).toBe(false);
 }
 for(const key of ['intensity_rank','intensity_condition','correlations']){
  const {document,report}=largeLeBail();Reflect.deleteProperty(report,key);expect(validate(document)).toBe(false);
 }
 const {document,report}=largeLeBail();
 const group=report.groups[0];
 report.groups=Array.from({length:1024},(_,i)=>({...group,id:String(i)}));
 expect(validate(document)).toBe(true);
 report.groups.push(group);expect(validate(document)).toBe(false);
 report.groups.pop();
 Object.assign(report.groups[0],{sigma:0});expect(validate(document)).toBe(false);
 Reflect.deleteProperty(report.groups[0],'sigma');expect(validate(document)).toBe(false);
});

it('blocks a version 10 recipe under APH 1.14 even when its solver and retained result are missing',()=>{
 const {document,fit,recipe}=largeLeBail();
 document.schemaVersion='1.14.0';
 fit.status='outdated';
 Reflect.deleteProperty(fit,'data');
 Reflect.deleteProperty(recipe,'solver');
 expect(validateProject(document).errors).toContain('XRD_LE_BAIL_LONG_SCHEMA');
});

it('advertises graph-1.15 for a background tab preserved as a workspace packet',async()=>{
 const active=id(),other=id(),older={...createProject(),schemaVersion:'1.14.0'},newer={...createProject(),schemaVersion:'1.15.0'};
 const previous=await readWorkspace(await writeWorkspace({id:id(),activeId:other,tabs:[{id:other,label:'Long profile',project:newer}]}));
 const archive=await readWorkspace(await writeWorkspace({id:id(),activeId:active,tabs:[
  {id:active,label:'Previous',project:older},{packet:previous.packet(other)}
 ]}));
 expect(archive.manifest.required).toEqual(expect.arrayContaining(['graph-1.14','graph-1.15']));
 expect(archive.graph(active).schemaVersion).toBe('1.14.0');
 expect(archive.graph(other).schemaVersion).toBe('1.15.0');
});
