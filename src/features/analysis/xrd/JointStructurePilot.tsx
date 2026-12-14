import { useEffect, useRef, useState } from 'react';
import { ActionButton, FileButton, type T } from '../../../app/controls';
import { PreviewPlot } from '../AnalysisPanel';
import { XrdClient } from './client';
import { parseReviewedJointRecipe, type JointStructureReport, type JointStructureRequest } from './jointStructureTransport';
import './jointStructureTranslations';
import './jointStructurePilot.css';

interface Props {
    points: readonly {x:number;y:number}[];
    phases: readonly {name:string;text:string}[];
    wavelength:number;
    ready:boolean;
    disabled:boolean;
    onBusy:(busy:boolean)=>void;
    t:T;
}
export function JointStructurePilot({points,phases,wavelength,ready,disabled,onBusy,t}:Props) {
    const [client]=useState(()=>new XrdClient()),generation=useRef(0);
    const [request,setRequest]=useState<JointStructureRequest>(),[report,setReport]=useState<JointStructureReport>();
    const [busy,setBusy]=useState(false),[error,setError]=useState('');
    useEffect(()=>{
        setRequest(undefined);setReport(undefined);setError('');setBusy(false);
        return ()=>{++generation.current;client.cancel();onBusy(false)};
    },[points,phases,wavelength,ready,client,onBusy]);

    const select=async(file:File|undefined)=>{
        if(!file||!ready||disabled||busy)return;
        const token=++generation.current;
        setReport(undefined);setRequest(undefined);setError('');
        try {
            if(file.size>3*1024*1024)throw new Error('XRD_JOINT_STRUCTURE_REQUEST');
            const parsed=parseReviewedJointRecipe(await file.text(),{points,phases,wavelength});
            if(token===generation.current)setRequest(parsed);
        } catch(e) {
            if(token===generation.current)setError(e instanceof Error?e.message:'XRD_JOINT_STRUCTURE_REQUEST');
        }
    };
    const stop=()=>{
        ++generation.current;client.cancel();setBusy(false);onBusy(false);
    };
    const run=async()=>{
        if(!request||!ready||disabled||busy)return;
        const token=++generation.current;
        setReport(undefined);setError('');setBusy(true);onBusy(true);
        try{
            const r=await client.run({action:'fit-joint-structure-v1',request});
            if(token===generation.current)setReport(r);
        }catch(e){
            if(token===generation.current&&!(e instanceof Error&&e.name==='AbortError')){
                setError(e instanceof Error?e.message:'XRD_JOINT_STRUCTURE_RESULT');
            }
        }finally{
            if(token===generation.current){setBusy(false);onBusy(false)}
        }
    };
    const result=report?.result, estimate=result?.estimate;
    const pointsFit=result?.calculated?.map((y,i)=>({x:points[i].x,y}));
    const heldRanges: [number,number][]=[];
    if(request){
        let start=-1;
        for(let i=0;i<=request.held_out.length;i++){
            if(request.held_out[i]&&start===-1)start=i;
            if(!request.held_out[i]&&start>=0){heldRanges.push([points[start].x,points[i-1].x]);start=-1}
        }
    }
    const errorCode=error.split(':',1)[0], errorKey='jointPilot.error.'+errorCode;
    const pretty=(n:number)=>Number(n.toPrecision(5)).toString();
    return <details className="control-section xrd-joint-pilot">
        <summary>{t('jointPilot.title')}</summary>
        <div className="xrd-joint-pilot-body">
        <p className="analysis-note">{t('jointPilot.scope')}</p>
        {!ready&&<p className="analysis-note">{t('jointPilot.requirements')}</p>}
        <FileButton label={t('jointPilot.load')} accept=".json,application/json" disabled={!ready||disabled||busy} onFiles={files=>void select(files?.[0])}/>
        {request&&<p className="analysis-note">{t('jointPilot.ready')} {phases.map(p=>p.name).join(' + ')}.</p>}
        {request&&<div className="analysis-actions"><ActionButton type="button" className="file-picker" disabled={!ready||disabled||busy} onClick={()=>void run()}>{t('jointPilot.run')}</ActionButton>
            {busy&&<button type="button" onClick={stop}>{t('jointPilot.cancel')}</button>}</div>}
        {busy&&<p role="status" className="analysis-note">{t('jointPilot.running')}</p>}
        {error&&<p role="alert" className="analysis-note">{t(errorKey)===errorKey?t('jointPilot.error.generic'):t(errorKey)} ({errorCode})</p>}
        {result&&<div className="xrd-structure-report" aria-live="polite">
            <p>{t('jointPilot.status.'+result.status)}</p>
            <p className="analysis-note">{t('jointPilot.notSaved')}</p>
            {estimate&&request&&<>
                <ul>
                    {estimate.dilation.map((value,i)=><li key={i}>{phases[i]?.name}: {t('jointPilot.edges')} {pretty((value-1)*100)}%</li>)}
                    <li>{t('jointPilot.coordinate')} {pretty(estimate.coordinate_offset)}</li>
                    <li>{t('jointPilot.held')} χ² {pretty(result.fixed_holdout_chi2)} → {pretty(result.holdout_chi2)}</li>
                </ul>
                {pointsFit&&<PreviewPlot source={points} points={pointsFit} excludedRanges={heldRanges} t={t}/>}
            </>}
        </div>}
        </div>
    </details>;
}
