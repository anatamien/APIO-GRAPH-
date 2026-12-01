import {describe,it,expect} from 'vitest';
import {xrdFixture} from '../fixtures/xrd';
import {applyXrdFit,xrdRequest} from '../../src/features/analysis/xrd/operations';
import {validateProject,serialize,deserialize} from '../../src/domain/project';
import {History,editPoint} from '../../src/domain/commands';
import {removeDataNode,datasetUnits} from '../../src/domain/dependencies';
import {recomputeIds,applyCalculationPatches} from '../../src/features/analysis/recalculation';
import {readWorkspace,writeWorkspace} from '../../src/features/workspace/archive';
import {renderSvg} from '../../src/features/export/svgRenderer';
import {id,makeObject} from '../../src/domain/model';
import {calculationInputsUnchanged} from '../../src/features/analysis/recalculation';
describe('full-profile scientific document integration',()=>{
 it('rejects disabled or overflowing uncertainty weights and invalidates a preview when weight settings change',()=>{
  const {project:p,parameters}=xrdFixture();const disabled={...p,datasets:p.datasets.map(d=>({...d,uncertainty:{x:{mode:'none' as const},y:{mode:'none' as const}}}))};
  expect(()=>xrdRequest(disabled,p.series[0].id,{...parameters,weightMode:'uncertainty'})).toThrow('XRD_WEIGHTS');
  const constant={...p,datasets:p.datasets.map(d=>({...d,uncertainty:{x:{mode:'none' as const},y:{mode:'constant' as const,value:3}}}))};
  expect(xrdRequest(constant,p.series[0].id,{...parameters,weightMode:'uncertainty'}).request.weights?.[0]).toBe(1/9);expect(calculationInputsUnchanged(constant,p)).toBe(false);
  const overflow={...constant,datasets:constant.datasets.map(d=>({...d,uncertainty:{...d.uncertainty,y:{mode:'constant' as const,value:1e-300}}}))};expect(()=>xrdRequest(overflow,p.series[0].id,{...parameters,weightMode:'uncertainty'})).toThrow('XRD_WEIGHTS');
 });
 it('adds independent numerical outputs without changing a source, and preserves every result in APH',async()=>{
  const {project:p,parameters,result}=xrdFixture(),next=applyXrdFit(p,p.series[0].id,parameters,result,'Refinement');
  expect(next.schemaVersion).toBe('1.5.0');expect(next.datasets[0]).toBe(p.datasets[0]);expect(next.calculations.filter(c=>c.kind==='xrd-output')).toHaveLength(5);expect(validateProject(next).errors).toEqual([]);
  const restored=deserialize(serialize(next)).project;expect(restored.calculations[0].data?.xrd).toEqual(next.calculations[0].data?.xrd);expect(restored.calculations[0].parameters.phases).toEqual(parameters.phases);expect(restored.datasets.map(d=>d.points)).toEqual(next.datasets.map(d=>d.points));
  const tab=id(),archive=await readWorkspace(await writeWorkspace({id:id(),activeId:tab,tabs:[{id:tab,label:'Refinement',project:next}]}));expect(archive.manifest.required).toContain('graph-1.5');expect(archive.graph(tab).calculations[0].data?.xrd?.wpd?.reflections).toHaveLength(1);
 });
 it('preserves IDs and independent styling on parameter updates and source recalculation',()=>{
  const {project:p,parameters,result}=xrdFixture(),first=applyXrdFit(p,p.series[0].id,parameters,result,'Refinement');first.series[2].style.stroke='#123456';first.series[2].visible=false;
  const changed=editPoint(first,p.datasets[0].id,p.datasets[0].points[0].id,{x:10,y:60});expect(changed.calculations.every(c=>c.status==='outdated')).toBe(true);
  const next=applyXrdFit(changed,`dataset:${p.datasets[0].id}`,parameters,result,'Updated',first.calculations[0].id);expect(next.calculations.every(c=>c.status==='valid')).toBe(true);expect(next.calculations.map(c=>c.id)).toEqual(first.calculations.map(c=>c.id));expect(next.datasets.map(d=>d.points.map(p=>p.id))).toEqual(first.datasets.map(d=>d.points.map(p=>p.id)));expect(next.series[2]).toBe(changed.series[2]);expect(validateProject(next).errors).toEqual([]);
 });
 it('supports one-step Undo/Redo and the existing cascade dependency graph',()=>{
  const {project:p,parameters,result}=xrdFixture(),history=new History(p);history.execute('AddCalculation',q=>applyXrdFit(q,q.series[0].id,parameters,result,'Refinement'));expect(history.current.calculations).toHaveLength(6);history.undo();expect(history.current).toBe(p);history.redo();const next=history.current;expect(recomputeIds(next,[next.calculations[0].id]).size).toBe(6);const removed=removeDataNode(next,`calculation:${next.calculations[0].id}`,true);expect(removed.datasets).toEqual(p.datasets);expect(removed.calculations).toHaveLength(0);
 });
 it('keeps output anchors and refuses to discard an output still in use',()=>{
  const {project:p,parameters,result}=xrdFixture(),next=applyXrdFit(p,p.series[0].id,parameters,result,'Refinement'),output=next.datasets.at(-1)!;next.objects=[makeObject('text',[{mode:'point',datasetId:output.id,pointId:output.points[0].id,fallbackX:output.points[0].x,fallbackY:output.points[0].y,offsetXpx:0,offsetYpx:0}],'Linked')];
  expect(()=>applyXrdFit(next,p.series[0].id,{...parameters,settings:{...parameters.settings,wpd:false}},{...result,wpd:null},'Refinement',next.calculations[0].id)).toThrow('PEAK_FIT_OUTPUT_IN_USE');
 });
 it('retains the current view and appearance when merging completed calculation patches',()=>{
  const {project:p,parameters,result}=xrdFixture(),snapshot=applyXrdFit(p,p.series[0].id,parameters,result,'Refinement'),updated=applyXrdFit(snapshot,p.series[0].id,parameters,{...result,rwp_pct:.3},'Refinement',snapshot.calculations[0].id),current={...snapshot,viewport:{xMin:11,xMax:13,yMin:40,yMax:60},series:snapshot.series.map(s=>({...s,visible:false}))};
  const patches=updated.calculations.map(calculation=>({calculation,datasetId:calculation.resultDatasetId!,points:updated.datasets.find(d=>d.id===calculation.resultDatasetId)!.points})),merged=applyCalculationPatches(current,snapshot,patches);expect(merged.viewport).toBe(current.viewport);expect(merged.series).toBe(current.series);expect(merged.calculations[0].summary.rwp).toBe(.3);
 });
 it('uses explicit uncertainty weights and keeps original units for every output',()=>{
  const {project:p,parameters,result}=xrdFixture(),request=xrdRequest(p,p.series[0].id,{...parameters,weightMode:'uncertainty'});expect(request.request.weights).toEqual(p.datasets[0].points.map(()=>.25));expect(request.request.x).toEqual(p.datasets[0].points.map(p=>p.x));const next=applyXrdFit(p,p.series[0].id,parameters,result,'Refinement');expect(datasetUnits(next,next.datasets.at(-1)!.id)).toEqual({x:'°',y:'counts'});p.datasets[0].points[0].errorY=0;expect(()=>xrdRequest(p,p.series[0].id,{...parameters,weightMode:'uncertainty'})).toThrow('XRD_WEIGHTS');
 });
 it('rejects malformed phases, detached output ownership and missing valid results',()=>{
  const {project:p,parameters,result}=xrdFixture(),next=applyXrdFit(p,p.series[0].id,parameters,result,'Refinement');let bad=structuredClone(next);bad.calculations[0].parameters.phases={};expect(validateProject(bad).errors.length).toBeGreaterThan(0);bad=structuredClone(next);bad.calculations[1].parameters.masterCalculationId=id();expect(validateProject(bad).errors.join()).toContain('XRD_OUTPUT_DEPENDENCY');bad=structuredClone(next);delete bad.calculations[0].data;expect(validateProject(bad).errors.join()).toContain('XRD_RESULT_MISSING');bad=structuredClone(next);bad.calculations[0].data!.xrd!.phases[0].weight_pct=50;expect(validateProject(bad).errors.join()).toContain('XRD_RESULT_INVALID');
 });
 it('still reads old schemas and exports visible numerical profiles',()=>{
  const {project:p,parameters,result}=xrdFixture();for(const v of ['1.0.0','1.1.0','1.2.0','1.3.0','1.4.0']){const legacy={...p,schemaVersion:v};if(v==='1.0.0'||v==='1.1.0'||v==='1.2.0')legacy.datasets=legacy.datasets.map(d=>({...d,uncertainty:undefined,points:d.points.map(({id,x,y})=>({id,x,y}))}));expect(validateProject(JSON.parse(JSON.stringify(legacy))).errors).toEqual([]);}const next=applyXrdFit(p,p.series[0].id,parameters,result,'Refinement');const svg=renderSvg(next,{width:800,height:500});expect(svg).not.toContain('NaN');expect(svg).toContain('data-series');
 });
});
