import record from './xrd-calibration-result.json' with {type:'json'};
import {createProject,addPairs} from '../../src/domain/model';
import type {CalibrationResult,CalibrationParameters} from '../../src/features/analysis/xrd/calibration/types';
export function calibrationFixture(input:CalibrationResult=record as CalibrationResult){
 const result=structuredClone(input);
 let project=addPairs(createProject(),result.request.observations.map(o=>({x:o.angle,y:o.value,errorY:o.sigma??undefined})),'Gaussian widths');
 const known=result.request.observations.every(o=>o.sigma!==null);
 project={...project,datasets:project.datasets.map(d=>({...d,points:d.points.map((p,i)=>({...p,id:result.request.observations[i].id})),uncertainty:{x:{mode:'none' as const},y:{mode:known?'per-point' as const:'none' as const}}}))};
 const {observations:_,...request}=result.request;void _;
 const parameters:CalibrationParameters={...request,use_uncertainty:known};
 return{project,result,parameters};
}
