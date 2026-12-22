import {ActionButton} from '../../app/controls';
import {exportPreferences,rememberExportPreferences} from '../settings/toolPreferences';
import {useEffect,useMemo,useRef,useState} from 'react';
import {addTranslations} from '../../app/i18n';
import type {ProjectDocument} from '../../domain/model';
import {buildSvg} from './svgClient';
import {previewProject} from './previewProject';
import {rasterize} from './rasterRenderer';
import {saveImage} from '../../platform/files';
import {Panel,Select,NumberField,Check,ParameterGroup,type T} from '../../app/controls';
import {ColorPicker} from '../inspector/ColorPicker';
import type {ColorMode} from '../chart/ChartScene';
import {courierAvailable,textOverflow} from './preflight';
import {createExportSize,displayExportSize,editExportSide,setExportUnits,setExportDpi,lockExportAspect} from '../../domain/exportDimensions';
addTranslations({uiExportFile:['Файл и цвета','File and colors'],uiExportSize:['Размер изображения','Image size'],uiExportAppearance:['Оформление','Appearance']});
addTranslations({uiExportBwBackground:['В строгом чёрно-белом режиме непрозрачный фон всегда белый.','Strict black & white uses a white background for opaque images.']});
export function ExportPanel({project:p,t,onClose,onMessage,notice}:{project:ProjectDocument;notice:string;t:T;onClose:()=>void;onMessage:(s:string)=>void}){
 const initial=useMemo(()=>{const stored=p.extensions.exportProfile as {format?:string;mode?:ColorMode;dpi?:number;quality?:number;transparent?:boolean}|undefined;if(stored&&['png','jpeg','svg'].includes(stored.format??'')&&['original','grayscale','strict-bw'].includes(stored.mode??'')&&typeof stored.dpi==='number'&&stored.dpi>=36&&stored.dpi<=2400)return{format:stored.format!,mode:stored.mode!,size:{...createExportSize(p.page.widthPx,p.page.heightPx),dpi:stored.dpi},quality:stored.quality??92,transparent:stored.transparent??false};return exportPreferences()},[]);
 const [format,setFormat]=useState<string>(initial?.format??'png'),[mode,setMode]=useState<ColorMode>(initial?.mode??'original'),[size,setSize]=useState(()=>initial?.size??createExportSize(p.page.widthPx,p.page.heightPx)),[transparent,setTransparent]=useState(initial?.transparent??false),[background,setBackground]=useState(p.page.background),[quality,setQuality]=useState(initial?.quality??92),[error,setError]=useState(''),[busy,setBusy]=useState(false),[url,setUrl]=useState(''),[fontAllowed,setFontAllowed]=useState(false);
 const fontFound=courierAvailable(),{units,dpi,locked:aspectLocked}=size,{width,height}=displayExportSize(size),w=Math.round(size.width),h=Math.round(size.height);
 const invalidSize=w<100||h<100||w>30000||h>30000||w*h>100_000_000,sizeError='100–30000 px · ≤100 MP';
 const preview=useMemo(()=>previewProject(p),[p]);
 const cancelButton=useRef<HTMLButtonElement>(null),retryButton=useRef<HTMLButtonElement>(null);
 const [previewAttempt,retryPreview]=useState(0);
 const job=useRef<AbortController|null>(null),[previewBusy,setPreviewBusy]=useState(true),[previewError,setPreviewError]=useState('');
 useEffect(()=>()=>job.current?.abort(),[]);
 useEffect(()=>()=>{if(url)URL.revokeObjectURL(url)},[url]);
 useEffect(()=>{
  if(invalidSize){setUrl('');setPreviewBusy(false);return}
  const controller=new AbortController();setPreviewBusy(true);
  const timer=window.setTimeout(()=>{void buildSvg({...preview,page:{...preview.page,background}},{width:w,height:h,dpi,colorMode:mode,transparent:transparent&&format!=='jpeg'},controller.signal).then(svg=>{if(controller.signal.aborted)return;const next=URL.createObjectURL(new Blob([svg],{type:'image/svg+xml'}));setUrl(next);const nextControl=retryButton.current?.nextElementSibling;if(document.activeElement===retryButton.current&&nextControl instanceof HTMLButtonElement)nextControl.focus();setPreviewError('');setPreviewBusy(false)}).catch(e=>{if(!controller.signal.aborted){setPreviewError(String(e));setUrl('');setPreviewBusy(false)}})},80);
  return()=>{clearTimeout(timer);controller.abort()};
 },[preview,w,h,dpi,mode,transparent,format,background,invalidSize,previewAttempt]);
 const visibleError=invalidSize?sizeError:error||previewError;
 const save=async()=>{if(job.current||invalidSize)return;if(notice===t('exported'))onMessage('');setError('');if(!fontFound&&!fontAllowed){setError(t('fontMissing'));return}const controller=new AbortController();job.current=controller;setBusy(true);try{const options={width:w,height:h,dpi,colorMode:mode,transparent:transparent&&format!=='jpeg'},project={...p,page:{...p.page,background}},layout=await buildSvg(previewProject(project,0),{...options,includeSeries:false},controller.signal),clipped=await textOverflow(layout);controller.signal.throwIfAborted();if(clipped.length){setError(t('clippedText')+'\n'+clipped.join('\n'));return}const svg=await buildSvg(project,format==='svg'&&units==='mm'?{...options,dimensionsMm:{width,height}}:options,controller.signal);controller.signal.throwIfAborted();const bytes=format==='svg'?new TextEncoder().encode(svg):await rasterize(svg,w,h,format as 'png'|'jpeg',quality/100,dpi,controller.signal);controller.signal.throwIfAborted();const path=await saveImage(bytes,format,controller.signal,p.project.title);if(path){rememberExportPreferences({format:format as 'png'|'jpeg'|'svg',mode,size,quality,transparent});onMessage(t('exported'))}}catch(e){if(!controller.signal.aborted)setError(String(e))}finally{if(job.current===controller){job.current=null;const previous=cancelButton.current?.previousElementSibling;if(document.activeElement===cancelButton.current&&previous instanceof HTMLButtonElement)previous.focus();setBusy(false)}}};
 return <Panel keepDockOnCollapse title={t('export')} t={t} onClose={onClose} className="export-panel" footer={<>{visibleError&&<p role="alert" className="error">{visibleError}</p>}{!invalidSize&&!error&&previewError&&<button ref={retryButton} type="button" className="full" aria-disabled={busy||previewBusy} onClick={()=>{if(!busy&&!previewBusy)retryPreview(n=>n+1)}}>{t('retry')}</button>}<ActionButton className="primary full" aria-disabled={busy} onClick={()=>void save()}>{busy?t('calculating'):t('saveImage')}</ActionButton>{busy&&<button ref={cancelButton} className="full" onClick={()=>job.current?.abort()}>{t('cancel')}</button>}<p className="export-file-summary"><span role="status" className="export-file-notice">{notice}</span><span>{format.toUpperCase()} · {format==='svg'&&units==='mm'?`${width} × ${height} mm`:`${w} × ${h} px · ${dpi} DPI`}</span></p></>}>
  <div className="export-preview-slot" aria-busy={previewBusy}>{!invalidSize&&url&&<img className="export-preview" src={url} alt={t('preview')}/>}<span className="export-preview-status" role="status">{previewBusy?t('calculating'):''}</span></div>
  <fieldset className="export-options" disabled={busy}>
  <ParameterGroup title={t('uiExportFile')}>
  <Select label={t('format')} value={format} items={['png','jpeg','svg'].map(v=>[v,v.toUpperCase()])} onChange={setFormat}/>
  <Select label={t('colorMode')} value={mode} items={['original','grayscale','strict-bw'].map(v=>[v,t(v)])} onChange={v=>setMode(v as ColorMode)}/>
  </ParameterGroup><ParameterGroup title={t('uiExportSize')}>
  <Select label={t('units')} value={units} items={['px','mm'].map(v=>[v,t(v)])} onChange={units=>setSize(s=>setExportUnits(s,units as 'px'|'mm'))}/>
  <div className="row"><NumberField label={t('width')} value={width} precision={units==='px'?0:3} step={units==='px'?1:0.1} min={units==='px'?1:0.001} max={units==='px'?30000:30000*25.4/dpi} onChange={value=>setSize(s=>editExportSide(s,'width',value))}/><NumberField label={t('height')} value={height} precision={units==='px'?0:3} step={units==='px'?1:0.1} min={units==='px'?1:0.001} max={units==='px'?30000:30000*25.4/dpi} onChange={value=>setSize(s=>editExportSide(s,'height',value))}/></div>
  <Check label={t('lockAspect')} value={aspectLocked} onChange={locked=>setSize(s=>lockExportAspect(s,locked))}/>
  <Select label={t('dpi')} value={String(dpi)} items={[...new Set([96,150,300,600,dpi])].sort((a,b)=>a-b).map(v=>[String(v),String(v)])} onChange={v=>setSize(s=>setExportDpi(s,Number(v)))}/>
  <p className="muted">{t('memory')}: {(w*h*4/1024/1024).toFixed(1)}</p>
  </ParameterGroup><ParameterGroup title={t('uiExportAppearance')}>
  <Check label={t('transparent')} value={transparent&&format!=='jpeg'} disabled={format==='jpeg'} onChange={setTransparent}/>
  {format==='jpeg'&&mode!=='strict-bw'&&<p className="notice">{t('jpegBackground')}</p>}
  {mode==='strict-bw'?<p className="notice">{t('uiExportBwBackground')}</p>:<ColorPicker label={t('background')} value={background} onChange={setBackground} t={t}/>}
  {format==='jpeg'&&<NumberField label={t('quality')} value={quality} min={60} max={100} step={1} onChange={setQuality}/>}
  {!fontFound&&<><p className="notice">{t('fontMissing')}</p><Check label={t('fontSubstitute')} value={fontAllowed} onChange={setFontAllowed}/></>}
  </ParameterGroup>
  </fieldset>
 </Panel>
}
