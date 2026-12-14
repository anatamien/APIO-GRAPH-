import {it,expect} from 'vitest';
import {excludedXrdFixture} from '../fixtures/xrdExclusions';
import {applyXrdFit,xrdRequest} from '../../src/features/analysis/xrd/operations';
import {serialize,deserialize,validateProject,validateEdit} from '../../src/domain/project';
import {writeWorkspace,readWorkspace} from '../../src/features/workspace/archive';
import {History} from '../../src/domain/commands';
import {id} from '../../src/domain/model';
import {tableObject} from '../../src/domain/diagramTable';
import {recomputeWithXrd} from '../../src/features/analysis/xrd/recompute';

it('persists exclusion provenance through APH1.7, workspace and one-step Undo/Redo',async()=>{
 const {project,parameters,result}=excludedXrdFixture();project.objects=[tableObject([{mode:'page',pageX:.2,pageY:.2}])];
 const request=xrdRequest(project,project.series[0].id,parameters);expect(request.request.y).toEqual(project.datasets[0].points.map(p=>p.y));expect(request.request.settings.excluded_ranges).toEqual([[12,13],[15,16]]);
 const history=new History(project);history.execute('AddCalculation',p=>applyXrdFit(p,p.series[0].id,parameters,result,'Excluded'));
 const next=history.current;expect(next.schemaVersion).toBe('1.7.0');expect(next.calculations[0].algorithmVersion).toBe(3);expect(validateProject(next).errors).toEqual([]);
 const reopened=deserialize(serialize(next)).project;expect(reopened.calculations[0].data?.xrd?.exclusions).toEqual(result.exclusions);expect(reopened.datasets[0].points).toEqual(project.datasets[0].points);expect(reopened.objects).toEqual(project.objects);
 history.undo();expect(history.current).toBe(project);history.redo();expect(history.current).toBe(next);
 const tab=id(),archive=await readWorkspace(await writeWorkspace({id:id(),activeId:tab,tabs:[{id:tab,label:'Excluded',project:next}]}));expect(archive.manifest.required).toContain('graph-1.7');expect(archive.graph(tab).calculations[0].parameters.settings).toEqual(parameters.settings);
});

it('rejects forged exclusion counts, intervals and engine pairs in valid and outdated files',()=>{
 const {project,parameters,result}=excludedXrdFixture(),next=applyXrdFit(project,project.series[0].id,parameters,result,'Excluded');
 for(const status of ['valid','outdated'] as const)for(const kind of ['counts','ranges','engine','version']){
  const bad=structuredClone(next),c=bad.calculations[0];c.status=status;
  if(kind==='counts'){c.data!.xrd!.exclusions!.included_count++;c.data!.xrd!.exclusions!.excluded_count--;}
  if(kind==='ranges')c.data!.xrd!.exclusions!.ranges=[[11,12],[15,16]];
  if(kind==='engine')c.data!.xrd!.engine_version='apio-xrd-2';
  if(kind==='version')c.algorithmVersion=2;
  expect(validateProject(bad).errors.length,`${status} ${kind}`).toBeGreaterThan(0);
 }
 const bad=structuredClone(next);bad.datasets.find(d=>d.id===bad.calculations[0].resultDatasetId)!.points[20].x=11.9;
 expect(validateEdit(next,bad).errors.length).toBeGreaterThan(0);
});

it('requires control, retains original positive input weights and rejects a mislabeled native mask',()=>{
 const {project,parameters,result}=excludedXrdFixture();parameters.weightMode='uncertainty';
 const request=xrdRequest(project,project.series[0].id,parameters);expect(request.request.weights).toEqual(project.datasets[0].points.map(()=>.25));
 const legacy=structuredClone(parameters);delete legacy.refinement;expect(()=>xrdRequest(project,project.series[0].id,legacy)).toThrow('XRD_EXCLUSION_REQUIRES_CONTROL');
 const bad=structuredClone(result);bad.exclusions!.included_count++;expect(()=>applyXrdFit(project,project.series[0].id,parameters,bad,'Bad')).toThrow('XRD_EXCLUSION_SUMMARY');
 const badWeights=structuredClone(result);badWeights.weights=Array.from(result.weights);badWeights.weights[20]=1;expect(()=>applyXrdFit(project,project.series[0].id,parameters,badWeights,'Bad')).toThrow('XRD_EXCLUSION_WEIGHTS');
});

it('does not silently recompute an outdated result against different exclusions',async()=>{
 const {project,parameters,result}=excludedXrdFixture(),next=applyXrdFit(project,project.series[0].id,parameters,result,'Excluded');
 (next.calculations[0].parameters.settings as typeof parameters.settings).excluded_ranges=[[11,12]];next.calculations[0].status='outdated';
 const patches=await recomputeWithXrd(next,[next.calculations[0].id],new AbortController().signal);
 expect(patches[0].calculation.summary.errorCode).toBe('XRD_EXCLUSION_SUMMARY');
});

it('rejects native observations or coordinates that do not exactly match the source snapshot',()=>{
 const {project,parameters,result}=excludedXrdFixture();
 for(const field of ['x','observed'] as const){
  const bad=structuredClone(result);bad[field]=Array.from(bad[field]);bad[field][21]=field==='x'?12.15:bad.observed[21]+100;
  expect(()=>applyXrdFit(project,project.series[0].id,parameters,bad,'Wrong source')).toThrow('XRD_EXCLUSION_SOURCE');
 }
});

it('checks current masked grids against the source, without comparing historical results to an edited source',()=>{
 const {project,parameters,result}=excludedXrdFixture(),next=applyXrdFit(project,project.series[0].id,parameters,result,'Excluded');
 const bad=structuredClone(next),master=bad.calculations[0];bad.datasets.find(d=>d.id===master.resultDatasetId)!.points[21].x=12.15;
 expect(validateProject(bad).errors.some(e=>e.includes('XRD_EXCLUSION_SOURCE'))).toBe(true);
 for(const c of bad.calculations)c.status='outdated';expect(validateProject(bad).errors).toEqual([]);
 const edited={...next,datasets:next.datasets.map((d,i)=>i?d:{...d,points:d.points.map((p,j)=>j===21?{...p,x:12.15}:p)})};
 expect(validateEdit(next,edited).errors.some(e=>e.includes('XRD_EXCLUSION_SOURCE'))).toBe(true);
 const outdated={...edited,calculations:edited.calculations.map(c=>({...c,status:'outdated' as const}))};expect(validateProject(outdated).errors).toEqual([]);
});
