import {ActionButton} from '../../app/controls';
import type {T} from '../../app/controls';
import {addTranslations} from '../../app/i18n';

addTranslations({uiResultCurrent:['Результат будет добавлен в текущий график.','The result will be added to the current graph.'],uiPreviewThenApply:['Проверьте предпросмотр перед добавлением результата.','Review the preview before adding the result.'],uiHistogramBuild:['Построить гистограмму','Build histogram'],uiHistogramOpen:['Открыть в новой вкладке','Open in a new tab'],uiHistogramDestination:['Предпросмотр; готовый график можно открыть в новой вкладке.','Preview first; the finished graph can be opened in a new tab.'],uiDistribution:['Распределение','Distribution'],uiDesktopOnly:['Расчёт доступен в настольном приложении.','Calculation is available in the desktop app.'],uiConfirmXrd:['Подтвердите назначение 2θ / интенсивность.','Confirm the 2θ / intensity assignment.'],uiAddCif:['Добавьте хотя бы одну фазу CIF.','Add at least one CIF phase.'],uiWavelengthRequired:['Укажите длину волны больше нуля.','Enter a wavelength greater than zero.']});

addTranslations({'run.linear-fit':['Рассчитать тренд','Fit trend'],'run.polynomial-fit':['Аппроксимировать','Fit polynomial'],'run.exponential-fit':['Аппроксимировать','Fit exponential'],'run.power-fit':['Аппроксимировать','Fit power law'],'run.savitzky-golay':['Сгладить сигнал','Smooth signal'],'run.moving-average':['Сгладить сигнал','Smooth signal'],'run.derivative':['Вычислить производную','Calculate derivative'],'run.integral':['Вычислить интеграл','Calculate integral'],'run.interpolation':['Интерполировать','Interpolate'],'run.statistics':['Вычислить статистику','Calculate statistics'],'run.peak-fit':['Аппроксимировать пики','Fit peaks'],'run.xrd-fit':['Уточнить профиль','Refine profile'],'run.baseline':['Предпросмотр коррекции','Preview correction'],'run.peaks':['Найти пики','Find peaks'],'run.area':['Вычислить площадь','Calculate area']});

export function AnalysisActions({busy,canRun,onRun,onCancel,onApply,canApply=true,runLabel,applyLabel,reason,hint,error,t}:{busy:boolean;canRun:boolean;onRun:()=>void;onCancel:()=>void;onApply?:()=>void;canApply?:boolean;runLabel:string;applyLabel?:string;reason?:string;hint?:string;error?:string;t:T}){
 return <div className="analysis-footer" aria-busy={busy}>
  {error&&<p className="analysis-error" role="alert">{error}</p>}
  {!busy&&!canRun&&reason&&<p className="analysis-disabled-reason" role="status">{reason}</p>}
  <div className="analysis-actions"><ActionButton className={onApply?'':'primary'} disabled={busy||!canRun} onClick={onRun}>{busy?t('calculating'):runLabel}</ActionButton><button onClick={onCancel}>{t('cancel')}</button></div>
  {onApply&&<ActionButton className="primary full" disabled={busy||!canApply} onClick={onApply}>{applyLabel??t('addResult')}</ActionButton>}
  {hint&&<p>{hint}</p>}
 </div>;
}
