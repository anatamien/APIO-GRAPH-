import {xrdFixture} from './xrd';
import type {XrdParameterSpec} from '../../src/features/analysis/xrd/types';
export function refinementSpecs(phaseId='reference'):XrdParameterSpec[]{return[
 {id:`phase/${phaseId}/cell/a=b=c`,label:'a=b=c',unit:'Å',value:5,lower:4.8,upper:5.2,scale:.05,refine:true},
 {id:`phase/${phaseId}/width`,label:'width',unit:'°',value:.42,lower:.045,upper:7,scale:.2,refine:true},
 {id:'global/zero',label:'2θ zero',unit:'°',value:0,lower:-.15,upper:.15,scale:.05,refine:true}
];}
/** Transport/document fixture; numerical accuracy is tested against real Rust. */
export function refinedXrdFixture(){
 const fixture=xrdFixture(),specs=refinementSpecs();
 fixture.parameters.refinement={version:1,algorithm:'bounded-lm-v1',overrides:[{id:specs[0].id,value:5,refine:false}],links:[]};
 fixture.result.engine_version='apio-xrd-2';
 fixture.result.refinement={version:1,algorithm:'bounded-lm-v1',warm_start:'apio-xrd-1',stop:'gradient',iterations:3,evaluations:17,independent_ids:[specs[1].id,specs[2].id],parameters:specs.map((s,i)=>({...s,refine:i!==0,state:i===0?'fixed':'refined',at_bound:false})),objective_sse:1,observation_sse:1,rank:2,condition:3,correlations:[[1,.2],[.2,1]]};
 return fixture;
}
