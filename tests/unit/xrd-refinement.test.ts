import {it,expect} from 'vitest';
import {refinedXrdFixture} from '../fixtures/xrdRefinement';
import {xrdFixture} from '../fixtures/xrd';
import {applyXrdFit,xrdRequest} from '../../src/features/analysis/xrd/operations';
import {deserialize,serialize,validateProject} from '../../src/domain/project';
import {readWorkspace,writeWorkspace} from '../../src/features/workspace/archive';
import {History} from '../../src/domain/commands';
import {id} from '../../src/domain/model';
import {tableObject} from '../../src/domain/diagramTable';
import {recomputeWithXrd} from '../../src/features/analysis/xrd/recompute';

it('preserves explicit refinement recipes and diagnostics through request, APH and workspace',async()=>{
 const {project,parameters,result}=refinedXrdFixture();
 expect(xrdRequest(project,project.series[0].id,parameters).request.refinement).toEqual(parameters.refinement);
 const next=applyXrdFit(project,project.series[0].id,parameters,result,'Controlled refinement');
 expect(next.schemaVersion).toBe('1.6.0');expect(next.calculations[0].algorithmVersion).toBe(2);
 expect(validateProject(next).errors).toEqual([]);
 const restored=deserialize(serialize(next)).project;
 expect(restored.calculations[0].data?.xrd?.refinement).toEqual(result.refinement);
 expect(restored.datasets[0].points).toEqual(project.datasets[0].points);
 const tab=id(),archive=await readWorkspace(await writeWorkspace({id:id(),activeId:tab,tabs:[{id:tab,label:'Controlled',project:next}]}));
 expect(archive.manifest.required).toContain('graph-1.6');
 expect(archive.graph(tab).calculations[0].parameters.refinement).toEqual(parameters.refinement);
});

it('rejects unknown recipes and a result produced by another engine',()=>{
 const {project,parameters,result}=refinedXrdFixture();
 const invalid={...parameters,refinement:{...parameters.refinement!,version:99}};
 expect(()=>xrdRequest(project,project.series[0].id,invalid as typeof parameters)).toThrow('XRD_RECIPE_VERSION');
 expect(()=>applyXrdFit(project,project.series[0].id,parameters,{...result,engine_version:'apio-xrd-1'},'Mismatch')).toThrow('XRD_ENGINE_MISMATCH');
 const old=xrdFixture();expect(()=>applyXrdFit(project,project.series[0].id,old.parameters,result,'Mismatch')).toThrow('XRD_ENGINE_MISMATCH');
});

it('rejects contradictory report rank, missing diagnostics and cyclic saved links',()=>{
 const {project,parameters,result}=refinedXrdFixture();
 const next=applyXrdFit(project,project.series[0].id,parameters,result,'Controlled');
 let bad=structuredClone(next);bad.calculations[0].data!.xrd!.refinement!.rank=3;
 expect(validateProject(bad).errors.join()).toContain('XRD_REFINEMENT');
 bad=structuredClone(next);delete bad.calculations[0].data!.xrd!.refinement;
 expect(validateProject(bad).errors.length).toBeGreaterThan(0);
 bad=structuredClone(next);(bad.calculations[0].parameters.refinement as typeof parameters.refinement)!.links=[{target:'global/zero',source:'phase/reference/width',factor:1,offset:0},{target:'phase/reference/width',source:'global/zero',factor:1,offset:0}];
 expect(validateProject(bad).errors.join()).toContain('XRD_REFINEMENT');
});

it('retains existing diagram tables when a document gains a new XRD recipe',()=>{
 const {project,parameters,result}=refinedXrdFixture();project.objects=[tableObject([{mode:'page',pageX:.2,pageY:.2}])];
 const next=applyXrdFit(project,project.series[0].id,parameters,result,'Controlled');
 expect(validateProject(next).errors).toEqual([]);
 expect(deserialize(serialize(next)).project.objects).toEqual(project.objects);
});

it('rejects diagnostics for another phase and bounds that contradict the saved recipe',()=>{
 const {project,parameters,result}=refinedXrdFixture(),next=applyXrdFit(project,project.series[0].id,parameters,result,'Controlled');
 let bad=structuredClone(next);const report=bad.calculations[0].data!.xrd!.refinement!;
 report.parameters[1].id='phase/missing/width';report.independent_ids[0]='phase/missing/width';
 expect(validateProject(bad).errors.join()).toContain('XRD_REFINEMENT');
 bad=structuredClone(next);(bad.calculations[0].parameters.refinement as typeof parameters.refinement)!.overrides[0].lower=4.99;
 expect(validateProject(bad).errors.join()).toContain('XRD_REFINEMENT');
});

it('retains legacy mode by omission and makes new results undoable in one step',()=>{
 const {project,parameters,result}=refinedXrdFixture(),history=new History(project);
 history.execute('AddCalculation',p=>applyXrdFit(p,p.series[0].id,parameters,result,'Controlled'));
 expect(history.current.calculations[0].data!.xrd!.refinement).toEqual(result.refinement);
 history.undo();expect(history.current).toBe(project);history.redo();expect(history.current.schemaVersion).toBe('1.6.0');
 const legacy=xrdFixture(),request=xrdRequest(legacy.project,legacy.project.series[0].id,legacy.parameters);
 expect('refinement' in request.request).toBe(false);
 expect(applyXrdFit(legacy.project,legacy.project.series[0].id,legacy.parameters,legacy.result,'Legacy').schemaVersion).toBe('1.5.0');
});

it('rejects unsupported saved calculation versions and engines in valid and stale records',()=>{
 const {project,parameters,result}=xrdFixture(),next=applyXrdFit(project,project.series[0].id,parameters,result,'Legacy');
 for(const status of ['valid','outdated'] as const)for(const kind of ['version','engine']){
  const bad=structuredClone(next);bad.calculations[0].status=status;
  if(kind==='version')bad.calculations[0].algorithmVersion=99;else bad.calculations[0].data!.xrd!.engine_version='apio-xrd-99';
  expect(validateProject(bad).errors.length,`${status} ${kind}`).toBeGreaterThan(0);
 }
 expect(()=>applyXrdFit(project,project.series[0].id,parameters,{...result,engine_version:'apio-xrd-99'},'Unknown')).toThrow('XRD_ENGINE_MISMATCH');
});

it('does not send an unsupported saved algorithm to the native legacy solver',async()=>{
 const {project,parameters,result}=xrdFixture(),next=applyXrdFit(project,project.series[0].id,parameters,result,'Legacy');
 next.calculations[0].algorithmVersion=99;next.calculations[0].status='outdated';
 const patches=await recomputeWithXrd(next,[next.calculations[0].id],new AbortController().signal);
 expect(patches[0].calculation.summary.errorCode).toBe('XRD_RECIPE_VERSION');
});

it('rejects contradictory fixed-stop, condition and linked-state diagnostics',()=>{
 const {project,parameters,result}=refinedXrdFixture(),next=applyXrdFit(project,project.series[0].id,parameters,result,'Controlled');
 for(const kind of ['fixed-stop','condition','linked-state']){
  const bad=structuredClone(next),r=bad.calculations[0].data!.xrd!.refinement!;
  if(kind==='fixed-stop')r.stop='fixed';
  if(kind==='condition'){r.rank=0;r.correlations=null;r.condition=10;}
  if(kind==='linked-state')r.parameters[0].state='linked';
  expect(validateProject(bad).errors.join(),kind).toContain('XRD_REFINEMENT');
 }
});
