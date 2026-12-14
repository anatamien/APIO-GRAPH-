import {it,expect,vi} from 'vitest';
import {refinedXrdFixture} from '../fixtures/xrdRefinement';
import {applyXrdFit,xrdRequest} from '../../src/features/analysis/xrd/operations';
import {deserialize,serialize,validateProject} from '../../src/domain/project';
import {readWorkspace,writeWorkspace} from '../../src/features/workspace/archive';
import {History} from '../../src/domain/commands';
import {id} from '../../src/domain/model';
import {tableObject} from '../../src/domain/diagramTable';
import {recomputeWithXrd} from '../../src/features/analysis/xrd/recompute';
import {XrdClient} from '../../src/features/analysis/xrd/client';
import {applyCalculationPatches} from '../../src/features/analysis/recalculation';
import {writeFile} from 'node:fs/promises';

function fixture(){
 const f=refinedXrdFixture();f.parameters.settings.profile_model='split-voigt';f.parameters.settings.instrument=[0,0,.04];
 f.parameters.refinement!.overrides.push({id:'global/asymmetry',value:2,refine:true});
 f.result.engine_version='apio-xrd-5';const report=f.result.refinement!;report.warm_start='split-voigt-pattern-search-v1';
 report.parameters.push({id:'global/asymmetry',label:'Right / left half-width',unit:'1',value:2,lower:.25,upper:4,scale:.1,refine:true,state:'refined',at_bound:false});
 report.independent_ids.push('global/asymmetry');report.rank=3;report.correlations=null;
 for(const p of f.result.phases){p.size_a=null;p.size_sigma_a=null;p.size_001_a=null;p.size_001_sigma_a=null;}
 return f;
}
it('round-trips an engine5 table project through APH1.10, workspace and undo without changing old files',async()=>{
 const f=fixture();f.project.objects=[tableObject([{mode:'page',pageX:.2,pageY:.2}])];
 expect(xrdRequest(f.project,f.project.series[0].id,f.parameters).request.settings.profile_model).toBe('split-voigt');
 const history=new History(f.project);history.execute('AddCalculation',p=>applyXrdFit(p,p.series[0].id,f.parameters,f.result,'Split-Voigt'));
 const next=history.current;expect(next.schemaVersion).toBe('1.10.0');expect(next.calculations[0].algorithmVersion).toBe(5);expect(validateProject(next).errors).toEqual([]);
 const restored=deserialize(serialize(next)).project;expect(restored.objects).toEqual(f.project.objects);expect(restored.datasets[0].points).toEqual(f.project.datasets[0].points);
 expect(restored.calculations[0].parameters).toEqual(next.calculations[0].parameters);
 history.undo();expect(history.current).toBe(f.project);history.redo();expect(history.current).toBe(next);
 const tab=id(),bytes=await writeWorkspace({id:id(),activeId:tab,tabs:[{id:tab,label:'Asymmetry',project:next}]}),workspace=await readWorkspace(bytes);
 if(process.env.APIO_SPLIT_WORKSPACE_FIXTURE)await writeFile(process.env.APIO_SPLIT_WORKSPACE_FIXTURE,bytes);
 expect(workspace.manifest.required).toContain('graph-1.10');expect(workspace.graph(tab).calculations[0].algorithmVersion).toBe(5);
 const old=refinedXrdFixture(),previous=applyXrdFit(old.project,old.project.series[0].id,old.parameters,old.result,'Old');
 expect(previous.schemaVersion).toBe('1.6.0');expect(deserialize(serialize(previous)).project.schemaVersion).toBe('1.6.0');
});
it('rejects asymmetry in old modes and requires engine5-only null physical sizes',()=>{
 const f=fixture(),apply=()=>applyXrdFit(f.project,f.project.series[0].id,f.parameters,f.result,'Asymmetry');
 expect(()=>{f.parameters.settings.profile_model='voigt';xrdRequest(f.project,f.project.series[0].id,f.parameters)}).toThrow('XRD_REFINEMENT');
 f.parameters.settings.profile_model='split-voigt';const next=apply();
 next.schemaVersion='1.9.0';expect(validateProject(next).errors.length).toBeGreaterThan(0);
 next.schemaVersion='1.10.0';next.calculations[0].data!.xrd!.phases[0].size_a=100;expect(validateProject(next).errors.length).toBeGreaterThan(0);
 const old=refinedXrdFixture(),previous=applyXrdFit(old.project,old.project.series[0].id,old.parameters,old.result,'Old');previous.schemaVersion='1.10.0';previous.calculations[0].data!.xrd!.phases[0].size_a=null;
 expect(validateProject(previous).errors.length).toBeGreaterThan(0);
});
it('recomputes the asymmetric recipe atomically with output identities and source values retained',async()=>{
 const f=fixture(),next=applyXrdFit(f.project,f.project.series[0].id,f.parameters,f.result,'Asymmetry'),before=next.datasets.map(d=>d.id);
 const mock=vi.spyOn(XrdClient.prototype,'run').mockResolvedValue(f.result as never);
 try{const patches=await recomputeWithXrd(next,[next.calculations[0].id],new AbortController().signal),updated=applyCalculationPatches(next,next,patches);
 expect(updated.datasets.map(d=>d.id)).toEqual(before);expect(updated.calculations[0].algorithmVersion).toBe(5);expect(validateProject(updated).errors).toEqual([]);expect(updated.datasets[0].points).toEqual(f.project.datasets[0].points);
 }finally{mock.mockRestore()}
});
