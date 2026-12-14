import {it,expect,vi} from 'vitest';
import {refinedXrdFixture} from '../fixtures/xrdRefinement';
import {applyXrdFit,xrdRequest} from '../../src/features/analysis/xrd/operations';
import {assertProfileModel,changeProfile} from '../../src/features/analysis/xrd/profile';
import {manualXrdInstrument,assertCalibrationLink} from '../../src/features/analysis/xrd/calibration/link';
import {deserialize,serialize,validateProject} from '../../src/domain/project';
import {writeWorkspace,readWorkspace} from '../../src/features/workspace/archive';
import {tableObject} from '../../src/domain/diagramTable';
import {History} from '../../src/domain/commands';
import {id} from '../../src/domain/model';
import {XrdClient} from '../../src/features/analysis/xrd/client';
import {recomputeWithXrd} from '../../src/features/analysis/xrd/recompute';
import {applyCalculationPatches} from '../../src/features/analysis/recalculation';
import {writeFile} from 'node:fs/promises';

const geometry={model:'parallel-rectangular' as const,radius_mm:200,sample_height_mm:4,detector_height_mm:2};
function fixture(){const f=refinedXrdFixture();f.parameters.settings.profile_model='fcj-voigt';f.parameters.settings.fcj_geometry={...geometry};f.parameters.settings.instrument=[0,0,.04];f.result.engine_version='apio-xrd-6';f.result.refinement!.warm_start='fcj-voigt-pattern-search-v1';return f;}

it('requires explicit geometry and never carries an old Gaussian calibration into FCJ automatically',()=>{
 const f=refinedXrdFixture();f.parameters.settings.instrument=[0,0,.04];f.parameters.calibrationId=id();
 const selected=changeProfile(f.parameters,'fcj-voigt');expect(selected.settings.instrument).toBeNull();expect(selected.calibrationId).toBe(f.parameters.calibrationId);expect(selected.settings.fcj_geometry).toBeUndefined();
 const manual=manualXrdInstrument({...selected,settings:{...selected.settings,instrument:[0,0,.04]}});expect(manual.settings.instrument).toBeNull();expect(manual.calibrationId).toBeUndefined();
 expect(()=>assertProfileModel(manual)).toThrow('XRD_FCJ_GEOMETRY');
 const valid=fixture();expect(()=>xrdRequest(valid.project,valid.project.series[0].id,valid.parameters)).not.toThrow();
 valid.parameters.calibrationId=id();expect(()=>xrdRequest(valid.project,valid.project.series[0].id,valid.parameters)).toThrow('XRD_FCJ_CALIBRATION_UNSUPPORTED');
 const outdated={id:id(),kind:'xrd-fit' as const,status:'outdated' as const,parameters:valid.parameters};
 expect(()=>assertCalibrationLink(outdated as never,new Map(),new Map())).toThrow('XRD_FCJ_CALIBRATION_UNSUPPORTED');
});

it('retains a fixed mm geometry, raw observations and tables through APH1.11, workspace and Undo/Redo',async()=>{
 const f=fixture();f.project.objects=[tableObject([{mode:'page',pageX:.2,pageY:.2}])];const h=new History(f.project);
 h.execute('AddCalculation',p=>applyXrdFit(p,p.series[0].id,f.parameters,f.result,'FCJ'));const next=h.current;
 expect(next.schemaVersion).toBe('1.11.0');expect(next.calculations[0].algorithmVersion).toBe(6);expect(validateProject(next).errors).toEqual([]);
 const restored=deserialize(serialize(next)).project;expect(restored.datasets[0].points).toEqual(f.project.datasets[0].points);expect(restored.objects).toEqual(f.project.objects);expect(restored.calculations[0].parameters.settings).toEqual(f.parameters.settings);
 h.undo();expect(h.current).toBe(f.project);h.redo();expect(h.current).toBe(next);
 const tab=id(),bytes=await writeWorkspace({id:id(),activeId:tab,tabs:[{id:tab,label:'FCJ',project:next}]}),workspace=await readWorkspace(bytes);
 if(process.env.APIO_FCJ_WORKSPACE_FIXTURE)await writeFile(process.env.APIO_FCJ_WORKSPACE_FIXTURE,bytes);
 expect(workspace.manifest.required).toContain('graph-1.11');expect(workspace.graph(tab).calculations[0].data!.xrd!.engine_version).toBe('apio-xrd-6');
 next.schemaVersion='1.10.0';expect(validateProject(next).errors.length).toBeGreaterThan(0);
});

it('rejects mode/geometry mismatches, bad dimensions and forged engine reports',()=>{
 const f=fixture();f.parameters.settings.fcj_geometry!.radius_mm=0;expect(()=>assertProfileModel(f.parameters)).toThrow('XRD_FCJ_GEOMETRY');
 f.parameters.settings.fcj_geometry={...geometry,sample_height_mm:100};expect(()=>assertProfileModel(f.parameters)).toThrow('XRD_FCJ_GEOMETRY');
 f.parameters.settings.fcj_geometry={...geometry};f.parameters.settings.profile_model='voigt';expect(()=>assertProfileModel(f.parameters)).toThrow('XRD_FCJ_MODE');
 f.parameters.settings.profile_model='fcj-voigt';expect(()=>applyXrdFit(f.project,f.project.series[0].id,f.parameters,{...f.result,engine_version:'apio-xrd-4'},'Forged')).toThrow('XRD_ENGINE_MISMATCH');
 f.parameters.refinement!.overrides.push({id:'global/asymmetry',value:1});expect(()=>xrdRequest(f.project,f.project.series[0].id,f.parameters)).toThrow('XRD_REFINEMENT');
});

it('recomputes FCJ atomically while retaining geometry and dataset identities',async()=>{
 const f=fixture(),next=applyXrdFit(f.project,f.project.series[0].id,f.parameters,f.result,'FCJ'),ids=next.datasets.map(d=>d.id),mock=vi.spyOn(XrdClient.prototype,'run').mockResolvedValue(f.result as never);
 try{const patches=await recomputeWithXrd(next,[next.calculations[0].id],new AbortController().signal),updated=applyCalculationPatches(next,next,patches);
 expect(updated.datasets.map(d=>d.id)).toEqual(ids);expect(updated.calculations[0].algorithmVersion).toBe(6);expect(validateProject(updated).errors).toEqual([]);expect(updated.calculations[0].parameters.settings).toEqual(f.parameters.settings);
 }finally{mock.mockRestore()}
});
