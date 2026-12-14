import {schemaAtLeast,type ProjectDocument} from '../../../../domain/model';
import {addCalculation} from '../../operations';
import {replaceCalculation} from '../../recalculation';
import type {CalibrationParameters,CalibrationResult} from './types';
import {calibrationRequest} from './request';
import {assertCalibrationResult,calibrationCurve,sameRequest} from './validation';
export function applyCalibration(p:ProjectDocument,sourceId:string,parameters:CalibrationParameters,r:CalibrationResult,name:string,editingId?:string):ProjectDocument{
 assertCalibrationResult(r);
 if(!sameRequest(r.request,calibrationRequest(p,sourceId,parameters).request))throw new Error('XRD_CALIBRATION_SOURCE');
 const previous=editingId?p.calculations.find(c=>c.id===editingId&&c.kind==='xrd-calibration'):undefined;
 if(editingId&&(!previous||previous.sourceDatasetIds[0]!== (p.series.find(s=>s.id===sourceId)?.datasetId??sourceId.replace(/^dataset:/,''))))throw new Error('XRD_CALIBRATION_SOURCE');
 const result={points:calibrationCurve(r),summary:{n:r.rows.length,trainingCount:r.training_count,holdoutCount:r.holdout_count,relativeRms:r.validation.relative_rms,check:r.validation.passed?'passed':'failed'},data:{xrdCalibration:r}},params=parameters as unknown as Record<string,unknown>;
 const next=previous?replaceCalculation(p,previous.id,params,result,name):addCalculation(p,sourceId,'xrd-calibration',params,result,name);
 return{...next,schemaVersion:schemaAtLeast(next.schemaVersion,'1.8.0')};
}
