import {it,expect} from 'vitest';
import {normalizeExclusions,exclusionCounts,validateExclusions} from '../../src/features/analysis/xrd/exclusions';

it('preserves exact endpoints while sorting and joining the visible interval union',()=>{
 const ranges:[number,number][]=[[4,5],[1,3],[3,4],[12.123456789012345,13]],before=structuredClone(ranges);
 expect(normalizeExclusions(ranges)).toEqual([[1,5],[12.123456789012345,13]]);expect(ranges).toEqual(before);
 for(const bad of [[[1,1]],[[2,1]],[[-1,3]],[[1,171]],[[NaN,3]]])expect(()=>normalizeExclusions(bad as [number,number][])).toThrow('XRD_EXCLUSION_RANGE');
 expect(()=>validateExclusions([[2,3],[1,2]])).toThrow('XRD_EXCLUSION_ORDER');
 expect(()=>validateExclusions(Array.from({length:65},(_,i)=>[i*2,i*2+1]))).toThrow('XRD_EXCLUSION_LIMIT');
});

it('counts inclusive boundaries inside the fitting interval without discarding any source points',()=>{
 const points=Array.from({length:200000},(_,i)=>({x:i*.0008,y:i})),ranges:[number,number][]=Array.from({length:64},(_,i)=>[i*2,i*2+1]);
 const count=exclusionCounts(points,ranges,0,160);
 expect(count.included_count+count.excluded_count).toBe(points.length);expect(count.excluded_count).toBe(points.filter(p=>ranges.some(([a,b])=>p.x>=a&&p.x<=b)).length);
 expect(points[199999]).toEqual({x:159.9992,y:199999});
 expect(exclusionCounts([{x:0},{x:1},{x:2},{x:3},{x:4}],[[1,2]],1,3)).toEqual({included_count:1,excluded_count:2});
});
