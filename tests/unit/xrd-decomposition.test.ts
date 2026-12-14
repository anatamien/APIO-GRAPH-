import {it,expect,vi} from 'vitest';
import {xrdFixture} from '../fixtures/xrd';
import type {XrdDecompositionReport} from '../../src/features/analysis/xrd/types';
import {applyXrdFit,xrdRequest} from '../../src/features/analysis/xrd/operations';
import {deserialize,serialize,validateProject} from '../../src/domain/project';
import checkSchema from '../../src/domain/generated/aphValidator.js';
import {writeWorkspace,readWorkspace} from '../../src/features/workspace/archive';
import {History} from '../../src/domain/commands';
import {id} from '../../src/domain/model';
import {XrdClient} from '../../src/features/analysis/xrd/client';
import {recomputeWithXrd} from '../../src/features/analysis/xrd/recompute';
import {applyCalculationPatches} from '../../src/features/analysis/recalculation';
import {writeFile} from 'node:fs/promises';
function fixture(method:'pawley'|'le-bail'='pawley'){
 const f=xrdFixture();f.parameters.settings.profile_model='voigt';f.parameters.settings.wpd=false;f.parameters.settings.layered=false;f.parameters.settings.decomposition={method,gaussian_fwhm_deg:.15,lorentzian_fwhm_deg:.1,refine_cell:false,refine_zero:false,refine_width:false};
 f.result.engine_version=method==='pawley'?'apio-xrd-7':'apio-xrd-8';f.result.phases=[];f.result.composition_sensitive=false;f.result.wpd=null;
 f.result.decomposition={method,intensity_constraint:'nonnegative',stop:'fixed',iterations:5,evaluations:1,phases:[{id:f.parameters.phases[0].id,name:'Reference',space_group:'P 1',cell:{a:5,b:5,c:5,alpha:90,beta:90,gamma:90},diagnostics:[]}],groups:[{id:'g0',phase_id:f.parameters.phases[0].id,hkls:[[1,0,0]],two_theta_deg:20,integrated_intensity:50,sigma:null,inseparable:false}],intensity_rank:1,intensity_condition:1,correlations:[],gaussian_fwhm_deg:.15,lorentzian_fwhm_deg:.1,notes:['Fixed independently estimated background.']} satisfies XrdDecompositionReport;
 return f;
}
for(const method of ['pawley','le-bail'] as const)it(`${method} survives APH/workspace and Undo without structural phase weights`,async()=>{
 const f=fixture(method),h=new History(f.project);h.execute('AddCalculation',p=>applyXrdFit(p,p.series[0].id,f.parameters,f.result,method));const next=h.current;
 expect(next.schemaVersion).toBe('1.12.0');expect(next.calculations[0].summary).toMatchObject({phaseCount:1,rwp:f.result.rwp_pct});expect(next.calculations[0].summary).not.toHaveProperty('wpdRwp');expect(next.calculations[0].algorithmVersion).toBe(method==='pawley'?7:8);expect(validateProject(next).errors).toEqual([]);
 const restored=deserialize(serialize(next)).project;expect(restored.calculations[0].data!.xrd!.decomposition).toEqual(f.result.decomposition);expect(restored.datasets[0].points).toEqual(f.project.datasets[0].points);
 h.undo();expect(h.current).toBe(f.project);h.redo();expect(h.current).toBe(next);
 const tab=id(),bytes=await writeWorkspace({id:id(),activeId:tab,tabs:[{id:tab,label:method,project:next}]}),workspace=await readWorkspace(bytes);
 if(process.env.APIO_DECOMPOSITION_WORKSPACE_FIXTURE)await writeFile(process.env.APIO_DECOMPOSITION_WORKSPACE_FIXTURE,bytes);
 expect(workspace.manifest.required).toContain('graph-1.12');expect(workspace.graph(tab).calculations[0].data!.xrd!.decomposition!.method).toBe(method);
 next.schemaVersion='1.11.0';expect(validateProject(next).errors.length).toBeGreaterThan(0);
});
it('rejects mislabeled/forged decomposition results and impossible report identities',()=>{
 const f=fixture();
 expect(()=>applyXrdFit(f.project,f.project.series[0].id,f.parameters,{...f.result,engine_version:'apio-xrd-8'},'bad')).toThrow('XRD_ENGINE_MISMATCH');
 const bad=structuredClone(f.result);bad.decomposition!.groups[0].phase_id='unknown';expect(()=>applyXrdFit(f.project,f.project.series[0].id,f.parameters,bad,'bad')).toThrow('XRD_DECOMPOSITION_RESULT');
 const structural=xrdFixture();structural.result.decomposition=f.result.decomposition;expect(()=>applyXrdFit(structural.project,structural.project.series[0].id,structural.parameters,structural.result,'bad')).toThrow('XRD_DECOMPOSITION_RESULT');
});
it('validates unsupported mode/geometry and permits masks without structural refinement',()=>{
 const f=fixture();f.parameters.settings.excluded_ranges=[[25,26]];expect(()=>xrdRequest(f.project,f.project.series[0].id,f.parameters)).not.toThrow();
 f.parameters.settings.wpd=true;expect(()=>xrdRequest(f.project,f.project.series[0].id,f.parameters)).toThrow('XRD_DECOMPOSITION_MODE');f.parameters.settings.wpd=false;
 f.parameters.settings.decomposition!.gaussian_fwhm_deg=-1;expect(()=>xrdRequest(f.project,f.project.series[0].id,f.parameters)).toThrow('XRD_DECOMPOSITION_WIDTH');
});
it('keeps output identities during atomic free-intensity recomputation',async()=>{
 const f=fixture('le-bail'),next=applyXrdFit(f.project,f.project.series[0].id,f.parameters,f.result,'Le Bail'),ids=next.datasets.map(d=>d.id),mock=vi.spyOn(XrdClient.prototype,'run').mockResolvedValue(f.result as never);
 try{const patches=await recomputeWithXrd(next,[next.calculations[0].id],new AbortController().signal),updated=applyCalculationPatches(next,next,patches);expect(updated.datasets.map(d=>d.id)).toEqual(ids);expect(updated.calculations[0].algorithmVersion).toBe(8);expect(validateProject(updated).errors).toEqual([]);}finally{mock.mockRestore()}
});

const spectralLines=[1.5406,1.5444,1.3922,1.511,1.601].map((wavelength_a,i)=>({wavelength_a,relative_intensity:1/(i+1)}));
for(const method of ['pawley','le-bail'] as const)it(`${method} preserves ordered radiation lines in APH 1.13, workspace and recomputation`,async()=>{
 const f=fixture(method),legacy=structuredClone(f.parameters);
 const lines=spectralLines.slice(0,method==='pawley'?1:5);
 f.parameters.settings={...f.parameters.settings,radiation_lines:lines,wavelength:lines[0].wavelength_a,wavelength2:null,ratio:0};
 const next=applyXrdFit(f.project,f.project.series[0].id,f.parameters,f.result,method);
 expect(next.schemaVersion).toBe('1.13.0');
 const restored=deserialize(serialize(next)).project;
 expect(restored.calculations[0].parameters.settings).toMatchObject({radiation_lines:lines,wavelength2:null,ratio:0});
 expect(validateProject({...restored,schemaVersion:'1.12.0'}).errors).toContain('XRD_RADIATION_LINES_SCHEMA');
 const tab=id(),archive=await readWorkspace(await writeWorkspace({id:id(),activeId:tab,tabs:[{id:tab,label:method,project:restored}]}));
 expect(archive.manifest.required).toContain('graph-1.13');
 const other=id(),old=applyXrdFit(f.project,f.project.series[0].id,legacy,f.result,method);
 const mixed=await readWorkspace(await writeWorkspace({id:id(),activeId:other,tabs:[{id:other,label:'Legacy',project:old},{packet:archive.packet(tab)}]}));
 expect(mixed.manifest.required).toEqual(expect.arrayContaining(['graph-1.12','graph-1.13']));
 expect(mixed.graph(other).schemaVersion).toBe('1.12.0');
 expect(mixed.graph(tab).calculations[0].parameters.settings).toEqual(f.parameters.settings);
 const saved=archive.graph(tab),master=saved.calculations[0];
 expect(master.parameters.settings).toEqual(f.parameters.settings);
 const mock=vi.spyOn(XrdClient.prototype,'run').mockResolvedValue(f.result as never);
 try{
  const patches=await recomputeWithXrd(saved,[master.id],new AbortController().signal),updated=applyCalculationPatches(saved,saved,patches);
  expect(mock.mock.calls[0][0]).toMatchObject({request:{settings:{radiation_lines:lines}}});
  expect(updated.calculations[0]).toMatchObject({algorithmVersion:method==='pawley'?7:8,status:'valid',parameters:{settings:{radiation_lines:lines}}});
  expect(updated.schemaVersion).toBe('1.13.0');
  const edited=applyXrdFit(updated,updated.series[0].id,legacy,f.result,method,master.id);
  expect(edited.schemaVersion).toBe('1.13.0');
  expect(edited.calculations[0].parameters.settings).not.toHaveProperty('radiation_lines');
  expect(validateProject(edited).errors).toEqual([]);
 }finally{mock.mockRestore()}
});

it('APH 1.13 schema limits spectral lines to canonical decomposition settings',()=>{
 const f=fixture(),project=applyXrdFit(f.project,f.project.series[0].id,f.parameters,f.result,'Pawley');
 project.schemaVersion='1.13.0';
 const params=project.calculations[0].parameters;
 const valid={...f.parameters.settings,radiation_lines:spectralLines,wavelength2:null,ratio:0};
 params.settings=valid;
 expect(checkSchema(project)).toBe(true);
 expect(checkSchema({...project,schemaVersion:'1.17.0'})).toBe(false);
 const first=spectralLines[0];
 for(const change of [{wavelength:1.75},{radiation_lines:[first,{...first,relative_intensity:2}]}]){
  params.settings={...valid,...change};expect(validateProject(project).errors.length).toBeGreaterThan(0);
 }
 for(const lines of [[],[...spectralLines,{wavelength_a:1.75,relative_intensity:.2}],[{...first,wavelength_a:.09}],[{...first,wavelength_a:5.1}],[{...first,relative_intensity:0}],[{wavelength_a:1}],[{...first,unknown:true}],null]){
  params.settings={...valid,radiation_lines:lines};
  expect(checkSchema(project)).toBe(false);
 }
 for(const change of [{decomposition:undefined},{ratio:.5},{wavelength2:1.5444}]){
  params.settings={...valid,...change};expect(checkSchema(project)).toBe(false);
 }
});

function largeFixture(){
 const f=fixture();
 Object.assign(f.parameters.settings.decomposition!,{solver:'large-fixed-v1'});
 f.result.engine_version='apio-xrd-9';
 Object.assign(f.result.decomposition!,{stop:'converged',intensity_rank:null,intensity_condition:null,correlations:null});
 return f;
}
it('large fixed Pawley encodes its recipe and rejects synthetic diagnostics or legacy engine',()=>{
 const f=largeFixture(),src=f.project.series[0].id;
 expect(xrdRequest(f.project,src,f.parameters)).toMatchObject({request:{settings:{decomposition:{solver:'large-fixed-v1'}}}});
 const doc=applyXrdFit(f.project,src,f.parameters,f.result,'Large Pawley');
 expect(doc.schemaVersion).toBe('1.14.0');
 expect(doc.calculations[0]).toMatchObject({algorithmVersion:9,data:{xrd:{engine_version:'apio-xrd-9',decomposition:{intensity_rank:null,correlations:null}}}});
 for(const fake of [{intensity_rank:0},{intensity_condition:1},{correlations:[]},{stop:'iteration-limit'},{evaluations:2},
  {groups:f.result.decomposition!.groups.map(g=>({...g,sigma:1}))}]){
  const corrupt={...f.result,decomposition:{...f.result.decomposition!,...fake}} as typeof f.result;
  expect(()=>applyXrdFit(f.project,src,f.parameters,corrupt,'invalid')).toThrow('XRD_DECOMPOSITION_RESULT');
 }
 expect(()=>applyXrdFit(f.project,src,f.parameters,{...f.result,engine_version:'apio-xrd-7'},'invalid')).toThrow('XRD_ENGINE_MISMATCH');
});
it('large fixed Pawley rejects Le Bail or any refined geometry',()=>{
 const f=largeFixture(),src=f.project.series[0].id,d=f.parameters.settings.decomposition!;
 for(const invalid of [{method:'le-bail'},{refine_cell:true},{refine_zero:true},{refine_width:true}]){
  const p={...f.parameters,settings:{...f.parameters.settings,decomposition:{...d,...invalid}}} as typeof f.parameters;
  expect(()=>xrdRequest(f.project,src,p)).toThrow('XRD_DECOMPOSITION_LONG_MODE');
 }
});


it('large fixed Pawley round-trips through APH and recomputation, retaining original data and IDs',async()=>{
 const f=largeFixture(),src=f.project.series[0].id,h=new History(f.project);
 h.execute('AddCalculation',p=>applyXrdFit(p,src,f.parameters,f.result,'Large Pawley'));
 const next=h.current,master=next.calculations[0],tab=id();
 const restored=deserialize(serialize(next)).project;
 expect(restored.calculations[0].parameters.settings).toEqual(f.parameters.settings);
 expect(restored.datasets[0].points).toEqual(f.project.datasets[0].points);
 expect(validateProject({...restored,schemaVersion:'1.13.0'}).errors.length).toBeGreaterThan(0);
 h.undo();expect(h.current).toBe(f.project);h.redo();expect(h.current).toBe(next);
 const bytes=await writeWorkspace({id:id(),activeId:tab,tabs:[{id:tab,label:'Large Pawley',project:restored}]});
 if(process.env.APIO_LARGE_PAWLEY_WORKSPACE_FIXTURE)await writeFile(process.env.APIO_LARGE_PAWLEY_WORKSPACE_FIXTURE,bytes);
 const archive=await readWorkspace(bytes);
 expect(archive.manifest.required).toContain('graph-1.14');
 const saved=archive.graph(tab),mock=vi.spyOn(XrdClient.prototype,'run').mockResolvedValue(f.result as never);
 try{
  const patches=await recomputeWithXrd(saved,[master.id],new AbortController().signal),updated=applyCalculationPatches(saved,saved,patches);
  expect(mock.mock.calls[0][0]).toMatchObject({request:{settings:{decomposition:{solver:'large-fixed-v1'}}}});
  expect(updated.calculations[0]).toMatchObject({id:master.id,algorithmVersion:9,status:'valid'});
  expect(updated.datasets.map(d=>d.id)).toEqual(saved.datasets.map(d=>d.id));
  expect(validateProject(updated).errors).toEqual([]);
 }finally{mock.mockRestore()}
});
