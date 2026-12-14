import type {Point,ProjectDocument} from '../../../../domain/model';
import {dependencyIndex} from '../../../../domain/dependencies';
import type {CalibrationParameters,CalibrationRequest} from './types';
import {assertCalibrationRequest} from './validation';
export function defaultCalibrationParameters(points:readonly Pick<Point,'id'>[]=[]):CalibrationParameters{return{version:1,squared_input:false,holdout_ids:points.length>=8&&points.length<=512?[points[Math.floor((points.length-1)/3)].id,points[Math.floor(2*(points.length-1)/3)].id]:[],reference:[0,0,0],standard:'',reference_source:'',instrument:'',conditions:'',specimen_assumption:'negligible',wavelength:1.5406,geometry:'bragg-brentano-symmetric',tolerance:.05,use_uncertainty:false}}
export function calibrationRequest(p:ProjectDocument,sourceId:string,parameters:CalibrationParameters):{action:'calibrate-widths';request:CalibrationRequest}{
 if(typeof parameters.use_uncertainty!=='boolean')throw new Error('XRD_CALIBRATION_SIGMA');
 const index=dependencyIndex(p),dataset=index.datasets.get(p.series.find(s=>s.id===sourceId)?.datasetId??sourceId.replace(/^dataset:/,''));
 if(!dataset)throw new Error('MATH_SOURCE_MISSING');
 if(index.producers.get(dataset.id)&&index.producers.get(dataset.id)?.status!=='valid')throw new Error('MATH_DEPENDENCY_INVALID');
 if(dataset.points.length<8||dataset.points.length>512)throw new Error('XRD_CALIBRATION_INPUT');
 const uncertainty=dataset.uncertainty?.y;
 const observations=dataset.points.map(p=>({id:p.id,angle:p.x,value:p.y,sigma:parameters.use_uncertainty?(uncertainty?.mode==='constant'?uncertainty.value:uncertainty?.mode==='per-point'?p.errorY:undefined)??NaN:null}));
 const {use_uncertainty:_,...recipe}=parameters;void _;
 // Saved calculation metadata is not part of the bounded native request.
 const {version,squared_input,holdout_ids,reference,standard,reference_source,instrument,conditions,specimen_assumption,wavelength,geometry,tolerance}=recipe;
 const request:CalibrationRequest={version,observations,squared_input,holdout_ids,reference,standard,reference_source,instrument,conditions,specimen_assumption,wavelength,geometry,tolerance};
 assertCalibrationRequest(request);return{action:'calibrate-widths',request};
}
