import type {XrdParameters,XrdRefinementRecipe,XrdRefinementReport} from './types';
import {xrdAlgorithmVersion} from './exclusions';
const finite=(v:unknown):v is number=>typeof v==='number'&&Number.isFinite(v);
const parameterIdAllowed=(id:string,phaseIds:string[],split=false)=>typeof id==='string'&&(id==='global/zero'||split&&id==='global/asymmetry'||phaseIds.some(phase=>id.startsWith(`phase/${phase}/`)&&/^(width|width-001|texture|cell\/(a|b|c|alpha|beta|gamma)(=(a|b|c|alpha|beta|gamma))*)$/.test(id.slice(`phase/${phase}/`.length))));
export function assertXrdAlgorithmVersion(parameters:XrdParameters,algorithmVersion:number):void{
 if(algorithmVersion!==xrdAlgorithmVersion(parameters))throw new Error('XRD_RECIPE_VERSION');
}
export function assertRefinementRecipe(recipe:XrdRefinementRecipe,phaseIds:string[],report?:XrdRefinementReport,split=false):void{
 if(!recipe||recipe.version!==1||recipe.algorithm!=='bounded-lm-v1')throw new Error('XRD_RECIPE_VERSION');
 const allowed=(id:string)=>parameterIdAllowed(id,phaseIds,split);
 if(Object.keys(recipe).some(k=>!['version','algorithm','overrides','links'].includes(k))||!Array.isArray(recipe.overrides)||!Array.isArray(recipe.links)||recipe.overrides.length>64||recipe.links.length>64)throw new Error('XRD_REFINEMENT');
 const known=report?new Map(report.parameters.map(p=>[p.id,p])):null,seen=new Set<string>();
 for(const p of recipe.overrides){
  if(!p||!allowed(p.id)||known&&!known.has(p.id)||seen.has(p.id)||Object.keys(p).some(k=>!['id','value','lower','upper','refine'].includes(k))||['value','lower','upper'].some(k=>k in p&&!finite(p[k as 'value']))||'refine'in p&&typeof p.refine!=='boolean'||p.lower!==undefined&&p.upper!==undefined&&p.lower>p.upper)throw new Error('XRD_REFINEMENT');
  seen.add(p.id);
 }
 const links=new Map<string,string>();
 for(const link of recipe.links){
  if(!link||!allowed(link.target)||!allowed(link.source)||known&&(!known.has(link.target)||!known.has(link.source)||known.get(link.target)!.unit!==known.get(link.source)!.unit)||!finite(link.factor)||!finite(link.offset)||links.has(link.target)||Object.keys(link).some(k=>!['target','source','factor','offset'].includes(k))||recipe.overrides.some(o=>o.id===link.target&&(o.value!==undefined||o.refine!==undefined)))throw new Error('XRD_REFINEMENT');
  links.set(link.target,link.source);
 }
 for(const target of links.keys()){const visited=new Set<string>();let next:string|undefined=target;while(next!==undefined){if(visited.has(next))throw new Error('XRD_REFINEMENT');visited.add(next);next=links.get(next)}}
}
export function assertRefinementReport(parameters:XrdParameters,engine:string,report:XrdRefinementReport|undefined):void{
 const recipe=parameters.refinement;
 const method=xrdAlgorithmVersion(parameters);
 if(parameters.settings.decomposition){if(report||engine!==`apio-xrd-${method}`)throw new Error('XRD_ENGINE_MISMATCH');return}
 if(!recipe){if(report||engine!=='apio-xrd-1')throw new Error('XRD_ENGINE_MISMATCH');return}
 if(engine!==`apio-xrd-${method}`||!report)throw new Error('XRD_ENGINE_MISMATCH');
 if(report.version!==1||report.algorithm!==recipe.algorithm||report.warm_start!==(method===6?'fcj-voigt-pattern-search-v1':method===5?'split-voigt-pattern-search-v1':method===4?'voigt-pattern-search-v1':method===3?'masked-pattern-search-v1':'apio-xrd-1')||!Array.isArray(report.parameters)||report.parameters.length>64||!Array.isArray(report.independent_ids))throw new Error('XRD_REFINEMENT');
 assertRefinementRecipe(recipe,parameters.phases.map(p=>p.id),report,method===5);
 const asymmetry=report.parameters.find(p=>p.id==='global/asymmetry');
 if(method===5&&(!asymmetry||asymmetry.unit!=='1'||asymmetry.lower<.25||asymmetry.upper>4))throw new Error('XRD_REFINEMENT');
 const ids=new Set(report.parameters.map(p=>p.id)),independent=new Set(report.independent_ids),n=independent.size;
 if(!['gradient','step','objective','iteration-limit','stalled','fixed'].includes(report.stop)||(report.stop==='fixed')!==(n===0)||!Number.isInteger(report.iterations)||report.iterations<0||report.iterations>200||!Number.isInteger(report.evaluations)||report.evaluations<1||![report.objective_sse,report.observation_sse].every(v=>finite(v)&&v>=0)||(n===0||report.rank<n?report.condition!==null:!finite(report.condition)||report.condition<1))throw new Error('XRD_REFINEMENT');
 const linkedTargets=new Set(recipe.links.map(l=>l.target));
 if(report.parameters.some(p=>(p.state==='linked')!==linkedTargets.has(p.id)))throw new Error('XRD_REFINEMENT');
 if(ids.size!==report.parameters.length||independent.size!==report.independent_ids.length||report.rank>n||!Number.isInteger(report.rank)||report.rank<0||report.parameters.some(p=>![p.value,p.lower,p.upper,p.scale].every(finite)||p.lower>p.upper||p.value<p.lower-1e-10||p.value>p.upper+1e-10||p.scale<=0||!['fixed','refined','linked'].includes(p.state)||(p.state==='refined')!==independent.has(p.id))||report.independent_ids.some(id=>!ids.has(id)))throw new Error('XRD_REFINEMENT');
 if(report.parameters.some(p=>!parameterIdAllowed(p.id,parameters.phases.map(p=>p.id),method===5)))throw new Error('XRD_REFINEMENT');
 for(const p of report.parameters){const tolerance=1e-7*p.scale+1e-12,atBound=p.state==='refined'&&(Math.abs(p.value-p.lower)<=tolerance||Math.abs(p.value-p.upper)<=tolerance);if(atBound!==p.at_bound||p.state==='refined'&&(!p.refine||p.lower===p.upper))throw new Error('XRD_REFINEMENT')}
 for(const o of recipe.overrides){const p=report.parameters.find(p=>p.id===o.id)!;if(o.refine===false&&p.state!=='fixed'||o.refine===true&&p.lower<p.upper&&p.state!=='refined'||o.lower!==undefined&&p.lower<o.lower-1e-12||o.upper!==undefined&&p.upper>o.upper+1e-12||o.refine===false&&o.value!==undefined&&Math.abs(p.value-o.value)>1e-10*Math.max(1,Math.abs(o.value)))throw new Error('XRD_REFINEMENT')}
 for(const link of recipe.links){const target=report.parameters.find(p=>p.id===link.target),source=report.parameters.find(p=>p.id===link.source);if(!target||!source||target.state!=='linked'||Math.abs(target.value-link.factor*source.value-link.offset)>1e-10*Math.max(1,Math.abs(target.value)))throw new Error('XRD_REFINEMENT')}
 if(report.correlations!==null&&(report.rank!==n||report.parameters.some(p=>p.at_bound)||report.correlations.length!==n||report.correlations.some((row,i)=>row.length!==n||row.some((v,j)=>!finite(v)||Math.abs(v)>1+1e-12||Math.abs(v-report.correlations![j]?.[i])>1e-8)||Math.abs(row[i]-1)>1e-8)))throw new Error('XRD_REFINEMENT');
}
