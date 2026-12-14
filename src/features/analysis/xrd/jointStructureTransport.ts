import type {StructureFitRequest} from './structureTransport';

type Pair = [number, number];
type JointPhase = Pick<StructureFitRequest,'cif'|'source_sha256'|'operation_sha256'|'reflections'>
    & {dilation_bounds: Pair};
export type JointStructureRequest = Pick<StructureFitRequest,
    'version'|'x_deg'|'intensity'|'sigma'|'fixed_background'|'held_out'|'geometry'> & {
    phases: [JointPhase,JointPhase];
    coordinate: {phase:0|1;site:number;direction:number;bounds:Pair};
};
const stop=['gradient','step','objective','iteration-limit','stalled','fixed'] as const;
type Stop=typeof stop[number];
type Refusal='not-separated'|'alternative-minima'|'active-bound'|'solver-stopped';
interface Estimate {dilation:Pair;coordinate_offset:number;scales:Pair;}
export type JointStructureReport = {
    version:1;method:'joint-structure-pilot-v1';source_sha256:[string,string];
    operation_sha256:[string,string];request_sha256:string;
    result:{
        train_chi2:number;holdout_chi2:number;fixed_holdout_chi2:number;at_numerical_floor:boolean;
        projected_rank:number;condition:number|null;train_points:number;held_points:number;
        profile_calls:number;solver_trials:[Stop,Stop,Stop];
    } & ({status:'supported-local';estimate:Estimate;calculated:number[]}
        |{status:Refusal;estimate:null;calculated:null});
};
const finite=(v:unknown):v is number=>typeof v==='number'&&Number.isFinite(v);
const index=(v:unknown):v is number=>finite(v)&&Number.isSafeInteger(v)&&v>=0;
const digest=(v:unknown):v is string=>typeof v==='string'&&/^[a-f0-9]{64}$/.test(v);
const nonnegative=(v:unknown):v is number=>finite(v)&&v>=0;
const positive=(v:unknown):v is number=>finite(v)&&v>0;
const object=(v:unknown):v is Record<string,unknown>=>!!v&&typeof v==='object'&&!Array.isArray(v);
const decimal=(v:number)=>Object.is(v,-0)?'-0':String(v);
const refusal:readonly string[]=['not-separated','alternative-minima','active-bound','solver-stopped'];
function vector(v:unknown,n:number,predicate:(v:unknown,i:number)=>boolean):boolean {
    if(!Array.isArray(v)||v.length!==n)return false;
    for(let i=0;i<n;i++)if(!predicate(v[i],i))return false;
    return true;
}
function bounds(v:Pair,origin:number,low:number,high:number):boolean {
    return vector(v,2,finite)&&v[0]>=low&&v[1]<=high&&v[0]<=origin&&v[1]>=origin&&v[1]-v[0]>=1e-4;
}
function validPhase(p:JointPhase){
    return !!p&&typeof p.cif==='string'&&p.cif.length>0&&new TextEncoder().encode(p.cif).length<=128*1024
        &&digest(p.source_sha256)&&digest(p.operation_sha256)&&bounds(p.dilation_bounds,1,.98,1.02)
        &&Array.isArray(p.reflections)&&p.reflections.length>=1&&p.reflections.length<=256
        &&vector(p.reflections,p.reflections.length,r=>object(r)&&positive(r.lorentz_polarization)
            && vector(r.hkl,3,v=>finite(v)&&Number.isInteger(v)&&Math.abs(v)<=160)
            && (r.hkl as number[]).some(v=>v!==0));
}
export function wireJointStructureRequest(r:JointStructureRequest){
    const n=r.x_deg?.length??0,c=r.coordinate,g=r.geometry;
    if(r.version!==1||n<20||n>12000||!Array.isArray(r.phases)||r.phases.length!==2
        ||!r.phases[0]||!r.phases[1]||!r.phases.every(validPhase)
        ||r.phases[0].source_sha256===r.phases[1].source_sha256
        ||r.phases[0].reflections.length+r.phases[1].reflections.length>256
        ||!c||(c.phase!==0&&c.phase!==1)||!index(c.site)||!index(c.direction)||!bounds(c.bounds,0,-.2,.2)
        ||!g||!finite(g.wavelength_a)||g.wavelength_a<.1||g.wavelength_a>5
        ||!nonnegative(g.gaussian_fwhm_deg)||!nonnegative(g.lorentzian_fwhm_deg)
        ||g.gaussian_fwhm_deg+g.lorentzian_fwhm_deg<=0
        ||!vector(r.x_deg,n,(v,i)=>nonnegative(v)&&v<180&&(!i||v>r.x_deg[i-1]))
        ||!vector(r.intensity,n,finite)||!vector(r.sigma,n,positive)
        ||!vector(r.fixed_background,n,nonnegative)||!vector(r.held_out,n,v=>typeof v==='boolean')
        ||r.held_out.filter(Boolean).length<4||r.held_out.filter(v=>!v).length<16) {
        throw new Error('XRD_JOINT_STRUCTURE_REQUEST');
    }
    return {action:'fit-joint-structure-v1' as const,request:{
        version:r.version,phases:r.phases.map(p=>({cif:p.cif,source_sha256:p.source_sha256,operation_sha256:p.operation_sha256,
            dilation_bounds:p.dilation_bounds.map(decimal),reflections:p.reflections.map(h=>({hkl:h.hkl,
                lorentz_polarization:decimal(h.lorentz_polarization)}))})),
        x_deg:r.x_deg.map(decimal),intensity:r.intensity.map(decimal),sigma:r.sigma.map(decimal),
        fixed_background:r.fixed_background.map(decimal),held_out:r.held_out,
        geometry:{wavelength_a:decimal(g.wavelength_a),gaussian_fwhm_deg:decimal(g.gaussian_fwhm_deg),
            lorentzian_fwhm_deg:decimal(g.lorentzian_fwhm_deg)},
        coordinate:{phase:c.phase,site:c.site,direction:c.direction,bounds:c.bounds.map(decimal)},
    }};
}
export function assertJointStructureReport(value:unknown,request:JointStructureRequest): asserts value is JointStructureReport {
    const bad=()=>{throw new Error('XRD_JOINT_STRUCTURE_RESULT')};
    if(!object(value)||value.version!==1||value.method!=='joint-structure-pilot-v1'||!digest(value.request_sha256)
        ||!vector(value.source_sha256,2,(v,i)=>v===request.phases[i].source_sha256)
        ||!vector(value.operation_sha256,2,(v,i)=>v===request.phases[i].operation_sha256)
        ||!object(value.result))throw new Error('XRD_JOINT_STRUCTURE_RESULT');
    const r=value.result, n=request.x_deg.length, held=request.held_out.filter(Boolean).length;
    if(r.train_points!==n-held||r.held_points!==held||!nonnegative(r.train_chi2)||!nonnegative(r.holdout_chi2)
        ||!nonnegative(r.fixed_holdout_chi2)||typeof r.at_numerical_floor!=='boolean'
        ||!index(r.projected_rank)||r.projected_rank>3||!(r.condition===null||finite(r.condition)&&r.condition>=1)
        ||!index(r.profile_calls)||r.profile_calls<1||r.profile_calls>600
        ||!vector(r.solver_trials,3,v=>stop.some(s=>s===v)))bad();
    if(r.status!=='supported-local'){
        if(!refusal.some(s=>s===r.status)||r.estimate!==null||r.calculated!==null)bad();
        return;
    }
    const e=r.estimate;
    if(!object(e)||r.projected_rank!==3||!finite(r.condition)||r.condition>1e6
        ||!vector(e.dilation,2,(v,i)=>finite(v)&&v>=request.phases[i].dilation_bounds[0]&&v<=request.phases[i].dilation_bounds[1])
        ||!finite(e.coordinate_offset)||e.coordinate_offset<request.coordinate.bounds[0]||e.coordinate_offset>request.coordinate.bounds[1]
        ||!vector(e.scales,2,positive)||!vector(r.calculated,n,nonnegative))bad();
}

export interface ReviewedJointSource {
    points: readonly {x:number;y:number}[];
    phases: readonly {text:string}[];
    wavelength: number;
}
export function parseReviewedJointRecipe(text:string, source:ReviewedJointSource):JointStructureRequest {
    if(text.length>3*1024*1024)throw new Error('XRD_JOINT_STRUCTURE_REQUEST');
    let recipe:JointStructureRequest;
    try {
        recipe=JSON.parse(text) as JointStructureRequest;
        wireJointStructureRequest(recipe);
    } catch {throw new Error('XRD_JOINT_STRUCTURE_REQUEST');}
    if(source.wavelength!==recipe.geometry.wavelength_a
        ||source.phases.length!==2||source.phases.some((p,i)=>p.text!==recipe.phases[i].cif)
        ||source.points.length!==recipe.x_deg.length||source.points.some((p,i)=>!Object.is(p.x,recipe.x_deg[i])||!Object.is(p.y,recipe.intensity[i]))) {
        throw new Error('XRD_JOINT_RECIPE_SOURCE');
    }
    return recipe;
}
