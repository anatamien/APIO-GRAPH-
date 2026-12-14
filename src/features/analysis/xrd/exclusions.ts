import type {XrdExclusionRange,XrdExclusionSummary,XrdParameters} from './types';
import {assertProfileModel} from './profile';
import {decompositionAlgorithm} from './decomposition';

const finite=(v:unknown):v is number=>typeof v==='number'&&Number.isFinite(v);
function pair(v:unknown):asserts v is XrdExclusionRange{
 if(!Array.isArray(v)||v.length!==2||!v.every(finite)||v[0]<0||v[0]>=v[1]||v[1]>170)throw new Error('XRD_EXCLUSION_RANGE');
}
export function validateExclusions(ranges:unknown):asserts ranges is XrdExclusionRange[]{
 if(!Array.isArray(ranges)||ranges.length>64)throw new Error('XRD_EXCLUSION_LIMIT');
 for(let i=0;i<ranges.length;i++){pair(ranges[i]);if(i&&ranges[i][0]<=ranges[i-1][1])throw new Error('XRD_EXCLUSION_ORDER');}
}
export function normalizeExclusions(ranges:readonly XrdExclusionRange[]):XrdExclusionRange[]{
 if(ranges.length>64)throw new Error('XRD_EXCLUSION_LIMIT');
 const sorted=ranges.map(r=>{pair(r);return [...r] as XrdExclusionRange}).sort((a,b)=>a[0]-b[0]),result:XrdExclusionRange[]=[];
 for(const r of sorted){const last=result.at(-1);if(last&&r[0]<=last[1])last[1]=Math.max(last[1],r[1]);else result.push(r);}
 return result;
}
/** Input ranges must be validated once by the caller. Works on unsorted table X too. */
export function isExcluded(ranges:readonly XrdExclusionRange[],x:number):boolean{
 let lo=0,hi=ranges.length;while(lo<hi){const mid=(lo+hi)>>>1;if(ranges[mid][1]<x)lo=mid+1;else hi=mid;}
 return lo<ranges.length&&x>=ranges[lo][0];
}
export function exclusionRanges(p:XrdParameters):XrdExclusionRange[]{
 const ranges=p.settings.excluded_ranges??[];validateExclusions(ranges);
 if(ranges.length&&!p.refinement&&!p.settings.decomposition)throw new Error('XRD_EXCLUSION_REQUIRES_CONTROL');
 return ranges;
}
export function xrdAlgorithmVersion(p:XrdParameters):1|2|3|4|5|6|7|8|9|10{assertProfileModel(p);const masked=exclusionRanges(p).length;if(p.settings.decomposition)return decompositionAlgorithm(p.settings.decomposition);return p.settings.profile_model==='fcj-voigt'?6:p.settings.profile_model==='split-voigt'?5:p.settings.profile_model?4:masked?3:p.refinement?2:1}
export function exclusionCounts(points:readonly {x:number}[],ranges:readonly XrdExclusionRange[],min=-Infinity,max=Infinity):Omit<XrdExclusionSummary,'ranges'>{
 validateExclusions(ranges);let included_count=0,excluded_count=0;
 for(const {x} of points){if(!finite(x))throw new Error('XRD_EXCLUSION_GRID');if(x<min||x>max)continue;if(isExcluded(ranges,x))excluded_count++;else included_count++;}
 return {included_count,excluded_count};
}
export function assertExclusionSummary(p:XrdParameters,summary:XrdExclusionSummary|undefined):void{
 const ranges=exclusionRanges(p);if(!ranges.length){if(summary!==undefined)throw new Error('XRD_EXCLUSION_SUMMARY');return}
 if(!summary||Object.keys(summary).some(k=>!['ranges','included_count','excluded_count'].includes(k))||!Number.isInteger(summary.included_count)||!Number.isInteger(summary.excluded_count)||summary.included_count<40||summary.excluded_count<0||summary.included_count+summary.excluded_count>200000)throw new Error('XRD_EXCLUSION_SUMMARY');
 validateExclusions(summary.ranges);
 if(summary.ranges.length!==ranges.length||summary.ranges.some((r,i)=>r[0]!==ranges[i][0]||r[1]!==ranges[i][1]))throw new Error('XRD_EXCLUSION_SUMMARY');
}
export function assertExclusionCoordinates(p:XrdParameters,summary:XrdExclusionSummary|undefined,points:readonly {x:number}[],weights?:ArrayLike<number>):void{
 assertExclusionSummary(p,summary);if(!summary)return;
 if(summary.included_count+summary.excluded_count!==points.length)throw new Error('XRD_EXCLUSION_SUMMARY');
 let previous=-Infinity;
 for(const {x} of points){if(!finite(x)||x<=previous||x<p.settings.min_angle||x>p.settings.max_angle)throw new Error('XRD_EXCLUSION_GRID');previous=x;}
 const counts=exclusionCounts(points,summary.ranges);
 if(counts.included_count!==summary.included_count||counts.excluded_count!==summary.excluded_count)throw new Error('XRD_EXCLUSION_SUMMARY');
 if(weights&&(weights.length!==points.length||points.some(({x},i)=>isExcluded(summary.ranges,x)?weights[i]!==0:!finite(weights[i])||weights[i]<=0)))throw new Error('XRD_EXCLUSION_WEIGHTS');
}
/** A current masked result must use the exact source grid, not a resampled one.
 * Historical/outdated results are checked separately against their saved grid. */
export function assertExclusionSource(p:XrdParameters,source:readonly {x:number;y:number}[],points:readonly {x:number}[],observed?:ArrayLike<number>):void{
 if(!exclusionRanges(p).length)return;
 let at=0;
 for(const point of source){
  if(point.x<p.settings.min_angle||point.x>p.settings.max_angle)continue;
  if(!Object.is(point.x,points[at]?.x)||observed&&!Object.is(point.y,observed[at]))throw new Error('XRD_EXCLUSION_SOURCE');at++;
 }
 if(at!==points.length||observed&&observed.length!==at)throw new Error('XRD_EXCLUSION_SOURCE');
}
