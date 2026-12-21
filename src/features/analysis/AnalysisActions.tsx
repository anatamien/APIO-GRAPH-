import {useRef} from 'react';
import {ActionButton} from '../../app/controls';
import type {T} from '../../app/controls';
import {addTranslations} from '../../app/i18n';

addTranslations({uiViewPreview:['Показать предпросмотр','View preview'],uiResultCurrent:['Результат будет добавлен в текущий график.','The result will be added to the current graph.'],uiPreviewThenApply:['Проверьте предпросмотр перед добавлением результата.','Review the preview before adding the result.'],uiHistogramBuild:['Построить гистограмму','Build histogram'],uiHistogramOpen:['Открыть в новой вкладке','Open in a new tab'],uiHistogramDestination:['Предпросмотр; готовый график можно открыть в новой вкладке.','Preview first; the finished graph can be opened in a new tab.'],uiDistribution:['Распределение','Distribution'],uiDesktopOnly:['Расчёт доступен в настольном приложении.','Calculation is available in the desktop app.'],uiConfirmXrd:['Подтвердите назначение 2θ / интенсивность.','Confirm the 2θ / intensity assignment.'],uiAddCif:['Добавьте хотя бы одну фазу CIF.','Add at least one CIF phase.'],uiWavelengthRequired:['Укажите длину волны больше нуля.','Enter a wavelength greater than zero.']});

addTranslations({'run.linear-fit':['Рассчитать тренд','Fit trend'],'run.polynomial-fit':['Аппроксимировать','Fit polynomial'],'run.exponential-fit':['Аппроксимировать','Fit exponential'],'run.power-fit':['Аппроксимировать','Fit power law'],'run.savitzky-golay':['Сгладить сигнал','Smooth signal'],'run.moving-average':['Сгладить сигнал','Smooth signal'],'run.derivative':['Вычислить производную','Calculate derivative'],'run.integral':['Вычислить интеграл','Calculate integral'],'run.interpolation':['Интерполировать','Interpolate'],'run.statistics':['Вычислить статистику','Calculate statistics'],'run.peak-fit':['Аппроксимировать пики','Fit peaks'],'run.xrd-fit':['Уточнить профиль','Refine profile'],'run.baseline':['Предпросмотр коррекции','Preview correction'],'run.peaks':['Найти пики','Find peaks'],'run.area':['Вычислить площадь','Calculate area']});

export function AnalysisActions({busy,canRun,onRun,onCancel,onApply,canApply=true,runLabel,applyLabel,reason,hint,error,t,retainRunFocus=false,previewLink}:{busy:boolean;canRun:boolean;onRun:()=>void;onCancel:()=>void;onApply?:()=>void|boolean;canApply?:boolean;runLabel:string;applyLabel?:string;reason?:string;hint?:string;error?:string;t:T;retainRunFocus?:boolean;previewLink?:{id:string;show:()=>void}}){
 const actions=useRef<HTMLDivElement>(null);
 const pendingWithFocus=retainRunFocus&&busy&&canRun;
 const apply=onApply&&<ActionButton className="primary full" disabled={busy||!canApply} onClick={event=>{const restore=retainRunFocus&&event.currentTarget===event.currentTarget.ownerDocument.activeElement; if(onApply()===true&&restore)actions.current?.querySelector('button')?.focus()}}>{applyLabel??t('addResult')}</ActionButton>;
 return <div className="analysis-footer" aria-busy={busy}>
  {error&&<p className="analysis-error" role="alert">{error}</p>}
  {!busy&&!canRun&&reason&&<p className="analysis-disabled-reason" role="status">{reason}</p>}
  <div className="analysis-actions" ref={actions}><ActionButton className={onApply?'':'primary'} disabled={!canRun||(busy&&!retainRunFocus)} aria-disabled={pendingWithFocus||undefined} onClick={()=>{if(!busy&&canRun)onRun()}}>{busy?t('calculating'):runLabel}</ActionButton><button onClick={onCancel}>{t('cancel')}</button></div>
  {apply&&(previewLink?<div className="analysis-preview-actions">{apply}<button type="button" aria-controls={previewLink.id} onClick={previewLink.show}>{t('uiViewPreview')}</button></div>:apply)}
  {hint&&<p>{hint}</p>}
 </div>;
}
