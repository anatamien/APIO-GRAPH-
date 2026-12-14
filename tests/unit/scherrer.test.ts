import {describe, expect, it, vi} from 'vitest';
import {estimateScherrer, scherrerCsv, scherrerInput,type ScherrerInput} from '../../src/features/analysis/xrd/scherrer/transport';

const draft={k:'0,9',wavelength_a:'1.5405981',two_theta_deg:'30',observed_fwhm_deg:'0.2',max_step_deg:'0.01'};
const input:ScherrerInput={k:.9,wavelength_a:1.5405981,two_theta_deg:30,observed_fwhm_deg:.2,max_step_deg:.01,reviewed_isolated:true,single_line:true};
const result={method:'scherrer-no-instrument-correction-v1',width_kind:'observed-fwhm-2theta-degrees',
    k:.9,wavelength_a:1.5405981,two_theta_deg:30,observed_fwhm_deg:.2,max_step_deg:.01,apparent_size_nm:41.122615209230204,
    limitations:['instrument-broadening-not-removed','microstrain-not-separated','not-particle-size']};

describe('reviewed apparent size',()=>{
    it('never sends without explicit isolation, component and finite decimal values independently',()=>{
        expect(scherrerInput(draft,true,true)).toEqual(input);
        expect(()=>scherrerInput(draft,true,false)).toThrow();
        expect(()=>scherrerInput(draft,false,true)).toThrow();
        expect(()=>scherrerInput({...draft,k:'0x10'},true,true)).toThrow();
    });
    it('preserves all displayed provenance in the tabular export',async()=>{
        const call=vi.fn(async()=>result);
        const estimate=await estimateScherrer(input,call);
        expect(call).toHaveBeenCalledWith(input);
        const csv=scherrerCsv(estimate,'Приборное уширение не вычтено; не "размер частицы".');
        expect(csv).toContain('apparent_coherent_domain_nm');
        expect(csv).toContain('observed-fwhm-2theta-degrees');
        expect(csv).toContain('instrument-broadening-not-removed|microstrain-not-separated|not-particle-size');
        expect(csv).toContain('не ""размер частицы"".');
    });
    it('rejects a stale or misleading native response',async()=>{
        await expect(estimateScherrer(input,async()=>({...result,k:.8}))).rejects.toThrow();
        await expect(estimateScherrer(input,async()=>({...result,limitations:[]}))).rejects.toThrow();
        await expect(estimateScherrer(input,async()=>({...result,apparent_size_nm:0}))).rejects.toThrow();
    });
});
import {createProject} from '../../src/domain/model';
import {serialize,deserialize} from '../../src/domain/project';
import {getScherrerReport,saveScherrerReport} from '../../src/features/analysis/xrd/scherrer/project';
it('roundtrips a manually reviewed report in APH with provenance and does not change sources',async()=>{
    const initial=createProject(),r=await estimateScherrer(input,async()=>result);
    const next=saveScherrerReport(initial,r);
    expect(next.datasets).toBe(initial.datasets);
    expect(next.calculations).toBe(initial.calculations);
    expect(getScherrerReport(deserialize(serialize(next)).project)).toEqual(r);
    expect(getScherrerReport(initial)).toBeUndefined();
    const bad=structuredClone(next);
    (bad.extensions.apioScherrerManualV1 as {report:{apparent_size_nm:number}}).report.apparent_size_nm=17;
    expect(getScherrerReport(bad)).toBeUndefined();
});