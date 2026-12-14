import {invoke} from '@tauri-apps/api/core';

const fields=['k','wavelength_a','two_theta_deg','observed_fwhm_deg','max_step_deg'] as const;
const limitations=['instrument-broadening-not-removed','microstrain-not-separated','not-particle-size'] as const;
const method='scherrer-no-instrument-correction-v1';
const widthKind='observed-fwhm-2theta-degrees';
type FieldKey=typeof fields[number];
export type ScherrerDraft=Record<FieldKey,string>;
export type ScherrerInput=Record<FieldKey,number>&{reviewed_isolated:true;single_line:true};
export type ScherrerResult=Record<FieldKey,number>&{
    method:typeof method;width_kind:typeof widthKind;apparent_size_nm:number;limitations:typeof limitations;
};
const decimal=/^[+-]?(?:\d+(?:[.,]\d*)?|[.,]\d+)(?:[eE][+-]?\d+)?$/;
const positive=(v:unknown):v is number=>typeof v==='number'&&Number.isFinite(v)&&v>0;
const same=(a:number,b:number)=>Math.abs(a-b)<=Number.EPSILON*4*Math.max(a,b);

export function scherrerInput(draft:ScherrerDraft,reviewed:boolean,single:boolean):ScherrerInput{
    if(!reviewed||!single)throw new Error('SCHERRER_REVIEW');
    const nums=Object.fromEntries(fields.map(key=>{
        const text=draft[key].trim(),value=decimal.test(text)?Number(text.replace(',','.')):NaN;
        if(!positive(value))throw new Error('SCHERRER_INPUT');
        return [key,value];
    })) as Record<FieldKey,number>;
    if(nums.two_theta_deg>=180||nums.observed_fwhm_deg>=180)throw new Error('SCHERRER_INPUT');
    if(nums.max_step_deg>nums.observed_fwhm_deg/5)throw new Error('SCHERRER_SAMPLING');
    return {...nums,reviewed_isolated:true,single_line:true};
}

export async function estimateScherrer(input:ScherrerInput,
    call:(request:ScherrerInput)=>Promise<unknown>=request=>invoke('xrd_scherrer_v1',{request})):Promise<ScherrerResult>{
    const submitted={...input};
    return checkedScherrerResult(await call(submitted),submitted);
}

export function checkedScherrerResult(raw:unknown,submitted?:ScherrerInput):ScherrerResult{
    if(!raw||typeof raw!=='object')throw new Error('SCHERRER_RESULT');
    const r=raw as Record<string,unknown>, notes=r.limitations;
    if(r.method!==method||r.width_kind!==widthKind||!positive(r.apparent_size_nm)||!Array.isArray(notes)
        ||notes.length!==limitations.length||limitations.some((x,i)=>x!==notes[i])
        ||fields.some(key=>!positive(r[key])||(submitted!==undefined&&!same(r[key],submitted[key]))))throw new Error('SCHERRER_RESULT');
    const k=Number(r.k), wavelength=Number(r.wavelength_a), angle=Number(r.two_theta_deg);
    const width=Number(r.observed_fwhm_deg),step=Number(r.max_step_deg);
    const expected=k*wavelength/(width*(Math.PI/180)*Math.cos(angle*(Math.PI/180)/2))/10;
    if(angle>=180||width>=180||step>width/5||!positive(expected)||!same(expected,r.apparent_size_nm))throw new Error('SCHERRER_RESULT');
    return {...Object.fromEntries(fields.map(key=>[key,r[key]])),method,width_kind:widthKind,
        apparent_size_nm:r.apparent_size_nm,limitations} as ScherrerResult;
}

export function scherrerCsv(r:ScherrerResult,warning:string):string{
    const header=['method','width_kind',...fields,'apparent_coherent_domain_nm','limitations','warning'];
    const values=[r.method,r.width_kind,...fields.map(key=>String(r[key])),String(r.apparent_size_nm),r.limitations.join('|'),warning];
    return '\ufeff'+header.join(',')+'\r\n'+values.map(v=>'"'+v.replace(/"/g,'""')+'"').join(',')+'\r\n';
}