import {useState} from 'react';
import {addTranslations} from '../../app/i18n';
import {loadToolPreferences,enableToolPreferences,resetToolPreferences} from './toolPreferences';
import type {ProjectDocument} from '../../domain/model';
import {effectiveMarkers,setProjectMarkers} from '../../domain/seriesDisplay';
import type {Settings} from './store';
import {Panel,Select,Check,NumberField,Field,ParameterGroup,SegmentControl,type T} from '../../app/controls';
import {ColorPicker} from '../inspector/ColorPicker';
addTranslations({rememberTools:['Использовать последние параметры для новых объектов','Use last parameters for new objects'],resetTools:['Сбросить параметры инструментов','Reset tool parameters'],lastTickReset:['Последний шаг делений не подходит новому диапазону. Выбраны автоматические деления.','The last tick step does not fit the new range. Automatic ticks were selected.']});
addTranslations({uiApplication:['Приложение','Application'],uiToolSettings:['Инструменты','Tools'],uiToolMemory:['Параметры новых объектов','New object parameters'],uiDensity:['Плотность','Density'],uiCompact:['Компактная','Compact'],uiStandard:['Обычная','Standard']});
export function SettingsPanel({project:p,onChange,settings:s,setSettings,t,onClose,applicationOnly=false}:{applicationOnly?:boolean;project:ProjectDocument;onChange:(label:string,fn:(p:ProjectDocument)=>ProjectDocument)=>void;settings:Settings;setSettings:(s:Settings)=>void;t:T;onClose:()=>void}){
 const [remember,setRemember]=useState(()=>loadToolPreferences().enabled);
 return <Panel title={t('settings')} t={t} onClose={onClose}>
 <ParameterGroup title={t('uiApplication')}>
 <Select label={t('language')} value={s.language} items={[["ru","Русский"],["en","English"]]} onChange={language=>setSettings({...s,language:language as Settings['language']})}/>
 <Select label={t('theme')} value={s.theme} items={['system','light','dark'].map(v=>[v,t(v)])} onChange={theme=>setSettings({...s,theme:theme as Settings['theme']})}/>
 <SegmentControl label={t('uiDensity')} value={s.density??'compact'} items={['compact','standard'].map(v=>[v,t(v==='compact'?'uiCompact':'uiStandard')])} onChange={density=>setSettings({...s,density:density as Settings['density']})}/>
 <Check label={t('largeUI')} value={s.largeUI} onChange={largeUI=>setSettings({...s,largeUI})}/>
 <Check label={t('animations')} value={s.animations} onChange={animations=>setSettings({...s,animations})}/>
 </ParameterGroup><ParameterGroup title={t('uiToolSettings')}>
 <Check label={t('pin')} value={s.pinned} onChange={pinned=>setSettings({...s,pinned})}/><Check label={t('leftToolbar')} value={s.left} onChange={left=>setSettings({...s,left})}/><Check label={t('repeatTool')} value={s.repeatTool} onChange={repeatTool=>setSettings({...s,repeatTool})}/>
 <Select label={t('snapMode')} value={s.snap} items={['none','dataPoint','grid'].map(v=>[v,t(v)])} onChange={snap=>setSettings({...s,snap:snap as Settings['snap']})}/>
 <NumberField label={t('snapRadius')} value={s.snapRadius} min={4} max={20} step={1} onChange={snapRadius=>setSettings({...s,snapRadius})}/>
 </ParameterGroup><ParameterGroup title={t('uiToolMemory')}>
 <Check label={t('rememberTools')} value={remember} onChange={value=>{setRemember(value);enableToolPreferences(value)}}/><button className="full" onClick={resetToolPreferences}>{t('resetTools')}</button>
 </ParameterGroup>
 {!applicationOnly&&<ParameterGroup title={t('pageSettings')}>
 <Field label={t('title')}><input value={p.project.title} onChange={e=>onChange('ProjectTitle',q=>({...q,project:{...q.project,title:e.target.value}}))}/></Field>
 <div className="row"><NumberField label={t('width')} value={p.page.widthPx} min={100} max={30000} step={1} onChange={widthPx=>onChange('PageSize',q=>({...q,page:{...q.page,widthPx:Math.round(widthPx)}}))}/><NumberField label={t('height')} value={p.page.heightPx} min={100} max={30000} step={1} onChange={heightPx=>onChange('PageSize',q=>({...q,page:{...q.page,heightPx:Math.round(heightPx)}}))}/></div>
 <NumberField label={t('padding')} value={p.page.paddingPx} min={0} max={2000} onChange={paddingPx=>onChange('PagePadding',q=>({...q,page:{...q.page,paddingPx}}))}/>
 <ColorPicker label={t('background')} value={p.page.background} onChange={background=>onChange('PageBackground',q=>({...q,page:{...q.page,background}}))} t={t}/>
 <Check label={t('markers')} value={p.series.some(s=>effectiveMarkers(p,s))} onChange={show=>onChange('PointMarkers',q=>setProjectMarkers(q,show))}/>
 <Check label={t('showLegend')} value={p.legend.visible} onChange={visible=>onChange('Legend',q=>({...q,legend:{...q.legend,visible}}))}/>
 {p.legend.anchor.mode==='page'&&<div className="row"><NumberField label={t('legend')+' X (0–1)'} value={p.legend.anchor.pageX} min={0} max={1} onChange={pageX=>onChange('Legend',q=>({...q,legend:{...q.legend,anchor:{mode:'page',pageX,pageY:p.legend.anchor.mode==='page'?p.legend.anchor.pageY:0.1}}}))}/><NumberField label={t('legend')+' Y (0–1)'} value={p.legend.anchor.pageY} min={0} max={1} onChange={pageY=>onChange('Legend',q=>({...q,legend:{...q.legend,anchor:{mode:'page',pageY,pageX:p.legend.anchor.mode==='page'?p.legend.anchor.pageX:0.8}}}))}/></div>}
 </ParameterGroup>}
 </Panel>
}
