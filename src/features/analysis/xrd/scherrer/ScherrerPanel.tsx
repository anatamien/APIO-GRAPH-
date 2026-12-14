import {useEffect,useRef,useState} from 'react';
import {isTauri} from '@tauri-apps/api/core';
import {ActionButton,Check,Field,ParameterGroup,type T} from '../../../../app/controls';
import {addTranslations} from '../../../../app/i18n';
import {saveDataTable} from '../../../../platform/files';
import {estimateScherrer,scherrerCsv,scherrerInput,type ScherrerDraft,type ScherrerResult} from './transport';

addTranslations({
    'scherrer.title':['Оценка по Шерреру без приборной поправки','Scherrer estimate without instrument correction'],
    'scherrer.help':['Введите измеренную ширину отдельной линии на половине высоты над фоном и наибольший шаг точек рядом с пересечениями. Это не подгонка профиля.','Enter the measured full width of a single line at half height above background and the largest point spacing near the crossings. This does not fit the profile.'],
    'scherrer.lambda':['Длина волны, Å','Wavelength, Å'],
    'scherrer.angle':['Положение 2θ, °','Position 2θ, °'],
    'scherrer.width':['Измеренная FWHM по 2θ, °','Observed FWHM in 2θ, °'],
    'scherrer.step':['Наибольший шаг рядом с пересечениями, °','Largest step near the crossings, °'],
    'scherrer.k':['Коэффициент формы K','Shape factor K'],
    'scherrer.isolated':['Пик проверен: изолирован, обе стороны измерены','Reviewed peak: isolated, both sides measured'],
    'scherrer.single':['Ширина относится к одной спектральной линии, а не к неразделенному дублету','Width is for one spectral line, not an unresolved doublet'],
    'scherrer.run':['Оценить размер','Estimate size'],
    'scherrer.csv':['Сохранить отчет CSV','Save CSV report'],
    'scherrer.saved':['Отчет CSV сохранен','CSV report saved'],
    'scherrer.toProject':['Добавить отчет в проект','Add report to project'],
    'scherrer.replace':['Заменить отчет в проекте','Replace report in project'],
    'scherrer.manual':['Ручной отчет. Не связан с набором данных и не пересчитывается автоматически.','Manual report. Not linked to a dataset and not recalculated automatically.'],
    'scherrer.projectReport':['Отчет из проекта','Report from project'],
    'scherrer.apparent':['Кажущийся размер области когерентного рассеяния','Apparent coherent-domain size'],
    'scherrer.nm':['нм','nm'],
    'scherrer.warning':['Приборное уширение не вычтено, микродеформации не отделены. Это не размер частиц. Для уточнения нужен измеренный приборный профиль на этом угле с той же оптикой.','Instrument broadening has not been removed and microstrain has not been separated. This is not particle size. A measured instrument profile at this angle with the same optics is needed for correction.'],
    'scherrer.desktop':['Доступно в настольной версии.','Available in the desktop app.'],
    'SCHERRER_REVIEW':['Подтвердите изолированный пик и одну спектральную линию.','Confirm an isolated peak and a single spectral line.'],
    'SCHERRER_SAMPLING':['На ширину пика должно приходиться не менее пяти интервалов между точками.','The peak width must span at least five sampling intervals.'],
    'SCHERRER_INPUT':['Проверьте K, длину волны, угол, ширину и шаг. Введите положительные числа.','Check K, wavelength, angle, width and step. Enter positive numbers.'],
    'SCHERRER_RESULT':['Не удалось получить корректную оценку.','A valid estimate could not be calculated.'],
    'SCHERRER_EXPORT':['Не удалось сохранить отчет CSV.','The CSV report could not be saved.'],
});

const initial:ScherrerDraft={k:'0.9',wavelength_a:'',two_theta_deg:'',observed_fwhm_deg:'',max_step_deg:''};
const fields=[
    ['wavelength_a','scherrer.lambda'],['two_theta_deg','scherrer.angle'],['observed_fwhm_deg','scherrer.width'],
    ['max_step_deg','scherrer.step'],['k','scherrer.k'],
] as const;
const formErrors=['SCHERRER_REVIEW','SCHERRER_SAMPLING','SCHERRER_INPUT','SCHERRER_RESULT'];

export function ScherrerPanel({t,stored,onStore}:{t:T;stored?:ScherrerResult;onStore:(report:ScherrerResult)=>void}){
    const [draft,setDraft]=useState(initial),[reviewed,setReviewed]=useState(false),[single,setSingle]=useState(false);
    const [result,setResult]=useState<ScherrerResult>(),[error,setError]=useState(''),[saved,setSaved]=useState(false);
    const [busy,setBusy]=useState(false), running=useRef(false), generation=useRef(0);
    useEffect(()=>()=>{generation.current++;},[]);
    const reset=()=>{generation.current++;setResult(undefined);setError('');setSaved(false);};
    const run=async()=>{
        if(running.current||!isTauri())return;
        reset();
        const current=generation.current;
        running.current=true;setBusy(true);
        try{
            const r=await estimateScherrer(scherrerInput(draft,reviewed,single));
            if(current===generation.current)setResult(r);
        }catch(e){
            const key=e instanceof Error?e.message:typeof e==='string'?e:'';
            if(current===generation.current)setError(formErrors.includes(key)?key:'SCHERRER_RESULT');
        }finally{
            running.current=false;setBusy(false);
        }
    };
    const display=result??stored;
    const exportReport=async()=>{
        if(!display||running.current)return;
        const current=generation.current;
        running.current=true;setBusy(true);setError('');setSaved(false);
        try{
            const destination=await saveDataTable(new TextEncoder().encode(scherrerCsv(display,t('scherrer.warning'))),'csv');
            if(destination&&current===generation.current)setSaved(true);
        }catch{
            if(current===generation.current)setError('SCHERRER_EXPORT');
        }finally{
            running.current=false;setBusy(false);
        }
    };
    return <details>
        <summary>{t('scherrer.title')}</summary>
        <ParameterGroup title={t('scherrer.title')}>
            <p className="analysis-note">{t('scherrer.help')}</p>
            {fields.map(([name,label])=><Field key={name} label={t(label)}>
                <input aria-label={t(label)} inputMode="decimal" value={draft[name]} onChange={e=>{
                    setDraft({...draft,[name]:e.target.value});setReviewed(false);setSingle(false);reset();
                }}/>
            </Field>)}
            <Check label={t('scherrer.isolated')} value={reviewed} onChange={v=>{setReviewed(v);reset();}}/>
            <Check label={t('scherrer.single')} value={single} onChange={v=>{setSingle(v);reset();}}/>
            <ActionButton disabled={busy||!isTauri()} onClick={()=>void run()}>{t('scherrer.run')}</ActionButton>
            {!isTauri()&&<p className="analysis-note">{t('scherrer.desktop')}</p>}
            {error&&<p className="analysis-error" role="alert">{t(error)}</p>}
            {display&&<div aria-live="polite">
                {!result&&<p><strong>{t('scherrer.projectReport')}</strong></p>}
                <p className="analysis-note">{t('scherrer.manual')}</p>
                <p><strong>{t('scherrer.apparent')}: {Number(display.apparent_size_nm.toPrecision(5))} {t('scherrer.nm')}</strong></p>
                <p className="analysis-note">K = {display.k}; λ = {display.wavelength_a} Å; 2θ = {display.two_theta_deg}°; FWHM = {display.observed_fwhm_deg}°</p>
                <p className="analysis-note">{t('scherrer.warning')}</p>
                <ActionButton disabled={busy} onClick={()=>void exportReport()}>{t('scherrer.csv')}</ActionButton>
                {result&&<ActionButton disabled={busy} onClick={()=>{onStore(result);setResult(undefined);}}>
                    {t(stored?'scherrer.replace':'scherrer.toProject')}
                </ActionButton>}
                {saved&&<p role="status">{t('scherrer.saved')}</p>}
            </div>}
        </ParameterGroup>
    </details>;
}