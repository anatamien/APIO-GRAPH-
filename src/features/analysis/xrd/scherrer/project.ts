import type {ProjectDocument} from '../../../../domain/model';
import {checkedScherrerResult,type ScherrerResult} from './transport';

const key='apioScherrerManualV1';
export function getScherrerReport(project:ProjectDocument):ScherrerResult|undefined{
    const value=project.extensions[key];
    if(!value||typeof value!=='object')return;
    const record=value as Record<string,unknown>;
    if(record.version!==1||record.provenance!=='manual-reviewed-single-line')return;
    try{return checkedScherrerResult(record.report);}catch{return;}
}

/** One manual report, not a recalculable or linked dataset operation. */
export function saveScherrerReport(project:ProjectDocument,report:ScherrerResult):ProjectDocument{
    return {...project,extensions:{...project.extensions,[key]:{
        version:1,provenance:'manual-reviewed-single-line',report:checkedScherrerResult(report),
    }}};
}