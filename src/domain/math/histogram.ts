import {MathError,type CalculationResult,type XY} from './core';
export const MAX_HISTOGRAM_BINS=4096;
/** Shared exact boundaries: left closed, right open; the last bin includes max. */
export function histogramEdges(min:number,max:number,count:number):number[]{
 if(!Number.isFinite(min)||!Number.isFinite(max)||!(min<max)||!Number.isInteger(count)||count<1||count>MAX_HISTOGRAM_BINS)throw new MathError('HISTOGRAM_BINS');
 const edges=Array.from({length:count+1},(_,i)=>i===0?min:i===count?max:min*(1-i/count)+max*(i/count));
 for(let i=1;i<edges.length;i++)if(!(edges[i]>edges[i-1])||!Number.isFinite(edges[i]-edges[i-1]))throw new MathError('HISTOGRAM_RESOLUTION');
 return edges;
}
/** Two linear scans, O(bins) extra memory. Called in the analysis Worker. */
export function histogram(points:readonly XY[],parameters:Record<string,unknown>={}):CalculationResult{
 if(!points.length)throw new MathError('MATH_POINTS');
 const field=parameters.field??'y',normalization=parameters.normalization??'count';
 if(!['x','y'].includes(String(field))||!['count','probability','density'].includes(String(normalization)))throw new MathError('HISTOGRAM_OPTIONS');
 let min=Infinity,max=-Infinity;
 for(const p of points){if(!Number.isFinite(p.x)||!Number.isFinite(p.y))throw new MathError('MATH_NONFINITE_INPUT');const value=p[field as 'x'|'y'];min=Math.min(min,value);max=Math.max(max,value)}
 const requested=parameters.bins==='auto'||parameters.bins===undefined?Math.ceil(Math.log2(points.length))+1:parameters.bins;
 if(typeof requested!=='number'||!Number.isInteger(requested)||requested<1||requested>MAX_HISTOGRAM_BINS)throw new MathError('HISTOGRAM_BINS');
 let bins:number=requested;
 if(min===max){if(parameters.bins===undefined||parameters.bins==='auto')bins=1;const half=Math.max(Math.abs(min)*.05,.5),lo=min-half,hi=max+half;if(Number.isFinite(lo))min=lo;if(Number.isFinite(hi))max=hi}
 let edges:number[];
 for(;;){try{edges=histogramEdges(min,max,bins);break}catch(error){if(parameters.bins!==undefined&&parameters.bins!=='auto'||bins===1)throw error;bins=Math.max(1,Math.floor(bins/2))}}
 const counts=new Uint32Array(bins),scale=Math.max(Math.abs(min),Math.abs(max),Number.MIN_VALUE),span=max/scale-min/scale;
 for(const p of points){const value=p[field as 'x'|'y'];let at=Math.max(0,Math.min(bins-1,Math.floor((value/scale-min/scale)/span*bins)));while(at>0&&value<edges[at])at--;while(at<bins-1&&value>=edges[at+1])at++;counts[at]++}
 const result=Array.from(counts,(count,i)=>({x:edges[i]/2+edges[i+1]/2,y:normalization==='count'?count:normalization==='probability'?count/points.length:count/points.length/(edges[i+1]-edges[i])}));
 if(result.some(p=>!Number.isFinite(p.x)||!Number.isFinite(p.y)))throw new MathError('HISTOGRAM_RESOLUTION');
 return {points:result,summary:{n:points.length,bins,binMin:min,binMax:max,normalization:String(normalization),field:String(field)}};
}
