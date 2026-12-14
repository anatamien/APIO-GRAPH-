import {it,expect,vi} from 'vitest';
import {refinedXrdFixture} from '../fixtures/xrdRefinement';
import {applyXrdFit,xrdRequest} from '../../src/features/analysis/xrd/operations';
import {deserialize,serialize,validateProject} from '../../src/domain/project';
import {readWorkspace,writeWorkspace} from '../../src/features/workspace/archive';
import {History} from '../../src/domain/commands';
import {id} from '../../src/domain/model';
import {tableObject} from '../../src/domain/diagramTable';
import {writeFile} from 'node:fs/promises';
import {assertProfileModel} from '../../src/features/analysis/xrd/profile';
import {recomputeWithXrd} from '../../src/features/analysis/xrd/recompute';
import {XrdClient} from '../../src/features/analysis/xrd/client';
import {applyCalculationPatches} from '../../src/features/analysis/recalculation';

/** Transport/document fixture; numerical Voigt values are tested by Rust against independent references. */
function fixture(){
 const f=refinedXrdFixture();
 f.parameters.settings.profile_model='voigt';f.parameters.settings.instrument=[0,0,.04];
 f.result.engine_version='apio-xrd-4';f.result.refinement!.warm_start='voigt-pattern-search-v1';
 return f;
}
it('validates instrument variance at contributing neighbor reflections, including high-angle support',()=>{
 const {parameters}=fixture();parameters.settings.min_angle=20;parameters.settings.max_angle=30;parameters.settings.instrument=[0,1,-.16];
 // At selected 20 degrees the variance is positive; the retained17.7246degree reflection has negative variance.
 expect(()=>assertProfileModel(parameters)).toThrow('XRD_PROFILE_INSTRUMENT');
 parameters.settings.instrument=[0,0,.04];parameters.settings.max_angle=170;
 expect(()=>assertProfileModel(parameters)).not.toThrow();
});
it('retains explicit Voigt recipes and source identity through APH1.9, workspace and Undo/Redo',async()=>{
 const {project,parameters,result}=fixture();project.objects=[tableObject([{mode:'page',pageX:.2,pageY:.2}])];
 expect(xrdRequest(project,project.series[0].id,parameters).request.settings.profile_model).toBe('voigt');
 const history=new History(project);history.execute('AddCalculation',p=>applyXrdFit(p,p.series[0].id,parameters,result,'Voigt'));
 const next=history.current;
 expect(next.schemaVersion).toBe('1.9.0');expect(next.calculations[0].algorithmVersion).toBe(4);
 expect(validateProject(next).errors).toEqual([]);
 const restored=deserialize(serialize(next)).project;
 expect(restored.calculations[0].parameters.settings).toEqual(parameters.settings);
 expect(restored.datasets[0].points).toEqual(project.datasets[0].points);
 expect(restored.objects).toEqual(project.objects);
 history.undo();expect(history.current).toBe(project);history.redo();expect(history.current).toBe(next);
 const tab=id(),bytes=await writeWorkspace({id:id(),activeId:tab,tabs:[{id:tab,label:'Voigt',project:next}]});
 const workspace=await readWorkspace(bytes);
 if(process.env.APIO_VOIGT_WORKSPACE_FIXTURE)await writeFile(process.env.APIO_VOIGT_WORKSPACE_FIXTURE,bytes);
 expect(workspace.manifest.required).toContain('graph-1.9');
 expect(workspace.graph(tab).calculations[0].algorithmVersion).toBe(4);
});
it('rejects unknown profiles, missing instrument/control and mismatched engine or old schema',()=>{
 const {project,parameters,result}=fixture();
 const apply=()=>applyXrdFit(project,project.series[0].id,parameters,result,'Voigt');
 expect(()=>applyXrdFit(project,project.series[0].id,parameters,{...result,engine_version:'apio-xrd-2'},'Mismatch')).toThrow('XRD_ENGINE_MISMATCH');
 parameters.settings.instrument=null;expect(apply).toThrow('XRD_PROFILE_INSTRUMENT');
 parameters.settings.instrument=[1,-2,.99];parameters.settings.min_angle=20;parameters.settings.max_angle=140;
 expect(apply).toThrow('XRD_PROFILE_INSTRUMENT');
 parameters.settings.instrument=[0,0,.04];delete parameters.refinement;expect(apply).toThrow('XRD_PROFILE_REQUIRES_CONTROL');
 const valid=fixture(),next=applyXrdFit(valid.project,valid.project.series[0].id,valid.parameters,valid.result,'Voigt');
 next.schemaVersion='1.8.0';expect(validateProject(next).errors.length).toBeGreaterThan(0);
 next.schemaVersion='1.9.0';(next.calculations[0].parameters.settings as Record<string,unknown>).profile_model='future';
 expect(validateProject(next).errors.length).toBeGreaterThan(0);
});
it('retains the Voigt recipe and output identities on recompute and reports inapplicable profiles explicitly',async()=>{
 const {project,parameters,result}=fixture(),next=applyXrdFit(project,project.series[0].id,parameters,result,'Voigt');
 const master=next.calculations[0],before=next.datasets.map(d=>d.id),mock=vi.spyOn(XrdClient.prototype,'run').mockResolvedValue(result as never);
 try{
  const patches=await recomputeWithXrd(next,[master.id],new AbortController().signal),updated=applyCalculationPatches(next,next,patches);
  expect(updated.datasets.map(d=>d.id)).toEqual(before);expect(updated.calculations[0].algorithmVersion).toBe(4);
  expect(validateProject(updated).errors).toEqual([]);expect(updated.datasets[0].points).toEqual(project.datasets[0].points);
  mock.mockClear();(next.calculations[0].parameters.settings as {instrument:unknown}).instrument=null;
  const failed=await recomputeWithXrd(next,[master.id],new AbortController().signal);
  expect(mock).not.toHaveBeenCalled();expect(failed[0].calculation.summary.errorCode).toBe('XRD_PROFILE_INSTRUMENT');
  expect(failed.every(p=>p.points===undefined&&p.calculation.status==='invalid')).toBe(true);
 }finally{mock.mockRestore()}
});
