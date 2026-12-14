import type {ProjectDocument} from '../../../domain/model';
import {assertJointStructureReport,wireJointStructureRequest,type JointStructureReport,type JointStructureRequest} from './jointStructureTransport';

const key='apioJointStructurePilotV1';
type WireRecipe=ReturnType<typeof wireJointStructureRequest>['request'];
type PhaseNames=[string,string];
type Snapshot={sourceDatasetId:string;phaseNames:PhaseNames;request:JointStructureRequest;
 report:JointStructureReport;status:'linked'|'stale'};
const bad=()=>{throw new Error('XRD_JOINT_SNAPSHOT_FORMAT')};
const decimal=(v:unknown)=>{
    if(typeof v!=='string'||v.length>32)return bad();
    const n=Number(v);
    if(!Number.isFinite(n)||(Object.is(n,-0)?'-0':String(n))!==v)return bad();
    return n;
};
const pair=(v:unknown):[number,number]=>{
    if(!Array.isArray(v)||v.length!==2)return bad();
    return [decimal(v[0]),decimal(v[1])];
};
function restoreRecipe(value:unknown):JointStructureRequest {
    const r=value as WireRecipe;
    const numbers=(v:unknown)=>Array.isArray(v)&&v.length<=12000 ? Array.from(v,decimal):bad();
    if(!r||r.version!==1||!Array.isArray(r.phases)||r.phases.length!==2
        ||!r.geometry||!r.coordinate)return bad();
    const phase=(n:0|1):JointStructureRequest['phases'][0]=>{
        const m=r.phases[n];
        if(!m||!Array.isArray(m.reflections)||m.reflections.length>256)return bad();
        return {cif:m.cif,source_sha256:m.source_sha256,operation_sha256:m.operation_sha256,
            dilation_bounds:pair(m.dilation_bounds),reflections:m.reflections.map(h=>({
                hkl:h.hkl,lorentz_polarization:decimal(h.lorentz_polarization),
            }))};
    };
    const recipe:JointStructureRequest={version:1,phases:[phase(0),phase(1)],
        x_deg:numbers(r.x_deg),intensity:numbers(r.intensity),sigma:numbers(r.sigma),
        fixed_background:numbers(r.fixed_background),held_out:r.held_out,
        geometry:{wavelength_a:decimal(r.geometry.wavelength_a),
            gaussian_fwhm_deg:decimal(r.geometry.gaussian_fwhm_deg),
            lorentzian_fwhm_deg:decimal(r.geometry.lorentzian_fwhm_deg)},
        coordinate:{phase:r.coordinate.phase,site:r.coordinate.site,direction:r.coordinate.direction,
            bounds:pair(r.coordinate.bounds)},
    };
    wireJointStructureRequest(recipe);
    return recipe;
}
function matchesSource(project:ProjectDocument,sourceDatasetId:string,r:JointStructureRequest):boolean {
    const points=project.datasets.find(d=>d.id===sourceDatasetId)?.points;
    return !!points&&points.length===r.x_deg.length&&points.every((p,i)=>
        Object.is(p.x,r.x_deg[i])&&Object.is(p.y,r.intensity[i]));
}
function names(values:unknown):PhaseNames {
    if(!Array.isArray(values)||values.length!==2||typeof values[0]!=='string'||typeof values[1]!=='string')return bad();
    return [values[0].slice(0,256),values[1].slice(0,256)];
}
function supported(report:unknown,request:JointStructureRequest):JointStructureReport {
    assertJointStructureReport(report,request);
    const r=report.result;
    if(r.status!=='supported-local')throw new Error('XRD_JOINT_REPORT_UNSUPPORTED');
    return {version:report.version,method:report.method,source_sha256:[...report.source_sha256],
        operation_sha256:[...report.operation_sha256],request_sha256:report.request_sha256,
        result:{status:r.status,estimate:{dilation:[...r.estimate.dilation],scales:[...r.estimate.scales],
            coordinate_offset:r.estimate.coordinate_offset},calculated:[...r.calculated],
            train_chi2:r.train_chi2,holdout_chi2:r.holdout_chi2,fixed_holdout_chi2:r.fixed_holdout_chi2,
            projected_rank:r.projected_rank,condition:r.condition,at_numerical_floor:r.at_numerical_floor,
            train_points:r.train_points,held_points:r.held_points,profile_calls:r.profile_calls,solver_trials:[...r.solver_trials]},
    };
}
export function saveJointStructureSnapshot(project:ProjectDocument,sourceDatasetId:string,request:JointStructureRequest,
    report:unknown,phaseNames:PhaseNames):ProjectDocument {
    const wire=wireJointStructureRequest(request).request;
    if(!matchesSource(project,sourceDatasetId,request))throw new Error('XRD_JOINT_RECIPE_SOURCE');
    return {...project,extensions:{...project.extensions,[key]:{version:1,
        provenance:'reviewed-joint-structure-snapshot',sourceDatasetId,phaseNames:names(phaseNames),
        request:structuredClone(wire),report:supported(report,request),
    }}};
}
/** A saved diagnostic snapshot, never proof of a replayed or exportable fit. */
export function getJointStructureSnapshot(project:ProjectDocument):Snapshot|undefined {
    const v=project.extensions[key] as Record<string,unknown>|undefined;
    if(!v||v.version!==1||v.provenance!=='reviewed-joint-structure-snapshot'||typeof v.sourceDatasetId!=='string')return;
    try {
        const request=restoreRecipe(v.request),report=supported(v.report,request);
        return {sourceDatasetId:v.sourceDatasetId,request,report,phaseNames:names(v.phaseNames),
            status:matchesSource(project,v.sourceDatasetId,request)?'linked':'stale'};
    }catch{return;}
}
