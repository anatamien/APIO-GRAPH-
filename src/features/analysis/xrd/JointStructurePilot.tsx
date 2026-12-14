import { useEffect, useRef, useState } from 'react';
import { ActionButton, FileButton, type T } from '../../../app/controls';
import { PreviewPlot } from '../AnalysisPanel';
import { XrdClient } from './client';
import { parseReviewedJointRecipe, type JointStructureReport, type JointStructureRequest } from './jointStructureTransport';
import {type getJointStructureSnapshot} from './jointStructureProject';
import './jointStructureTranslations';
import './jointStructurePilot.css';

interface Props {
    points: readonly {x:number;y:number}[];
    phases: readonly {name:string;text:string}[];
    wavelength:number;
    ready:boolean;
    disabled:boolean;
    onBusy:(busy:boolean)=>void;
    hasSaved:boolean;
    onStore:(request:JointStructureRequest,report:JointStructureReport)=>void;
    t:T;
}
export function JointStructurePilot({points,phases,wavelength,ready,disabled,onBusy,hasSaved,onStore,t}:Props) {
    const [client]=useState(()=>new XrdClient()),generation=useRef(0);
    const [request,setRequest]=useState<JointStructureRequest>(),[report,setReport]=useState<JointStructureReport>();
    const [busy,setBusy]=useState(false),[error,setError]=useState('');
    const [exporting,setExporting]=useState(false),[copied,setCopied]=useState<number>();
    useEffect(()=>{
        setRequest(undefined);setReport(undefined);setError('');setBusy(false);setExporting(false);setCopied(undefined);
        return ()=>{++generation.current;client.cancel();onBusy(false)};
    },[points,phases,wavelength,ready,client,onBusy]);

    const select=async(file:File|undefined)=>{
        if(!file||!ready||disabled||busy)return;
        const token=++generation.current;
        setReport(undefined);setRequest(undefined);setError('');setCopied(undefined);
        try {
            if(file.size>3*1024*1024)throw new Error('XRD_JOINT_STRUCTURE_REQUEST');
            const parsed=parseReviewedJointRecipe(await file.text(),{points,phases,wavelength});
            if(token===generation.current)setRequest(parsed);
        } catch(e) {
            if(token===generation.current)setError(e instanceof Error?e.message:'XRD_JOINT_STRUCTURE_REQUEST');
        }
    };
    const stop=()=>{
        ++generation.current;client.cancel();setBusy(false);setExporting(false);onBusy(false);
    };
    const run=async()=>{
        if(!request||!ready||disabled||busy)return;
        const token=++generation.current;
        setReport(undefined);setError('');setCopied(undefined);setBusy(true);onBusy(true);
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
    const exportCopy=async(phase:0|1)=>{
        if(!request||!report?.result.estimate||!ready||disabled||busy)return;
        const token=++generation.current;
        setBusy(true);setExporting(true);setCopied(undefined);setError('');onBusy(true);
        try{
            const receipt=await client.saveJointStructureCifCopy(request,report,phase);
            if(token===generation.current&&receipt)setCopied(phase);
        }catch(e){
            if(token===generation.current&&!(e instanceof Error&&e.name==='AbortError')){
                setError(e instanceof Error?e.message:'XRD_CIF_SAVE_INVALID');
            }
        }finally{
            if(token===generation.current){setBusy(false);setExporting(false);onBusy(false)}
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
    const store=()=>{
        if(!report?.result.estimate||!request||busy||disabled||!ready)return;
        try{onStore(request,report);setReport(undefined);setError('');}
        catch(e){setError(e instanceof Error?e.message:'XRD_JOINT_STRUCTURE_RESULT');}
    };
    return <details className="control-section xrd-joint-pilot">
        <summary>{t('jointPilot.title')}</summary>
        <div className="xrd-joint-pilot-body">
        <p className="analysis-note">{t('jointPilot.scope')}</p>
        {!ready&&<p className="analysis-note">{t('jointPilot.requirements')}</p>}
        <FileButton label={t('jointPilot.load')} accept=".json,application/json" disabled={!ready||disabled||busy} onFiles={files=>void select(files?.[0])}/>
        {request&&<p className="analysis-note">{t('jointPilot.ready')} {phases.map(p=>p.name).join(' + ')}.</p>}
        {request&&<div className="analysis-actions"><ActionButton type="button" className="file-picker" disabled={!ready||disabled||busy} onClick={()=>void run()}>{t('jointPilot.run')}</ActionButton>
            {busy&&<button type="button" onClick={stop}>{t('jointPilot.cancel')}</button>}</div>}
        {busy&&<p role="status" className="analysis-note">{t(exporting?'jointPilot.exporting':'jointPilot.running')}</p>}
        {error&&<p role="alert" className="analysis-note">{t(errorKey)===errorKey?t('jointPilot.error.generic'):t(errorKey)} ({errorCode})</p>}
        {report&&result&&<div className="xrd-structure-report" aria-live="polite">
            <p>{t('jointPilot.status.'+result.status)}</p>
            <p className="analysis-note">{t('jointPilot.notSaved')}</p>
            {estimate&&request&&<>
                <JointEstimate report={report} names={phases.map(p=>p.name)} t={t}/>
                <div className="analysis-actions"><ActionButton type="button" className="file-picker" disabled={busy||disabled||!ready} onClick={store}>
                    {t(hasSaved?'jointPilot.replace':'jointPilot.store')}</ActionButton></div>
                <div className="xrd-joint-copy-actions">
                    {([0,1] as const).map(i=><ActionButton key={i} type="button" className="file-picker" disabled={busy||disabled||!ready}
                        onClick={()=>void exportCopy(i)}>{t('jointPilot.export')} {i+1}: {phases[i]?.name}</ActionButton>)}
                </div>
                {copied!==undefined&&<p role="status">{t('jointPilot.exported')} {phases[copied]?.name}.</p>}
                {pointsFit&&<PreviewPlot source={points} points={pointsFit} excludedRanges={heldRanges} t={t}/>}
            </>}
        </div>}
        </div>
    </details>;
}

function JointEstimate({report,names,t}:{report:JointStructureReport;names:readonly string[];t:T}) {
    const {result}=report,estimate=result.estimate;
    if(!estimate)return null;
    const pretty=(n:number)=>Number(n.toPrecision(5)).toString();
    return <ul>
        {estimate.dilation.map((value,i)=><li key={i}>{names[i]}: {t('jointPilot.edges')} {pretty((value-1)*100)}%</li>)}
        <li>{t('jointPilot.coordinate')} {pretty(estimate.coordinate_offset)}</li>
        <li>{t('jointPilot.held')} χ² {pretty(result.fixed_holdout_chi2)} → {pretty(result.holdout_chi2)}</li>
    </ul>;
}

export function SavedJointStructureReport({snapshot,sourceName,native,disabled,onBusy,t}:{
    snapshot:NonNullable<ReturnType<typeof getJointStructureSnapshot>>;sourceName?:string;
    native:boolean;disabled:boolean;onBusy:(busy:boolean)=>void;t:T;
}) {
    const [client]=useState(()=>new XrdClient()),generation=useRef(0);
    const [busy,setBusy]=useState(false),[copied,setCopied]=useState<number>(),[error,setError]=useState('');
    useEffect(()=>{
        setError('');setCopied(undefined);setBusy(false);
        return ()=>{++generation.current;client.cancel();onBusy(false)};
    },[snapshot,client,onBusy]);
    function cancel(){
        ++generation.current;client.cancel();setBusy(false);onBusy(false);
    }
    const save=async(phase:0|1)=>{
        if(!native||disabled||busy||snapshot.status!=='linked')return;
        const token=++generation.current;
        setCopied(undefined);setError('');setBusy(true);onBusy(true);
        try{
            const receipt=await client.saveJointStructureCifCopy(snapshot.request,snapshot.report,phase);
            if(token===generation.current&&receipt)setCopied(phase);
        }catch(e){
            if(token===generation.current&&!(e instanceof Error&&e.name==='AbortError')){
                setError((e instanceof Error?e.message:'XRD_CIF_SAVE_INVALID').split(':',1)[0]);
            }
        }finally{
            if(token===generation.current){setBusy(false);onBusy(false)}
        }
    };
    const errorKey='jointPilot.error.'+error;
    return <details className="control-section xrd-joint-saved">
        <summary>{t('jointPilot.savedTitle')}</summary>
        <div className="xrd-structure-report">
            {sourceName&&<p>{t('jointPilot.savedSource')} {sourceName}</p>}
            <p className="analysis-note">{t('jointPilot.savedScope')}</p>
            {snapshot.status==='stale'
                ?<p role="status">{t('jointPilot.savedStale')}</p>
                :<>
                    <JointEstimate report={snapshot.report} names={snapshot.phaseNames} t={t}/>
                    <div className="xrd-joint-copy-actions">
                        {([0,1] as const).map(i=><ActionButton key={i} type="button" className="file-picker" disabled={!native||disabled||busy}
                            onClick={()=>void save(i)}>{t('jointPilot.export')} {i+1}: {snapshot.phaseNames[i]}</ActionButton>)}
                    </div>
                </>}
            {busy&&<div className="analysis-actions"><p role="status" className="analysis-note">{t('jointPilot.exporting')}</p>
                <button type="button" onClick={cancel}>{t('jointPilot.cancel')}</button></div>}
            {copied!==undefined&&<p role="status">{t('jointPilot.exported')} {snapshot.phaseNames[copied]}.</p>}
            {error&&<p role="alert" className="analysis-note">{t(errorKey)===errorKey?t('jointPilot.error.generic'):t(errorKey)} ({error})</p>}
        </div>
    </details>;
}
