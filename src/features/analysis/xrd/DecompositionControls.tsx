import {Check,ContextHelp,NumberField} from '../../../app/controls';
import type {XrdSettings} from './types';
import {setLargeDecomposition} from './decompositionMode';
import './decompositionTranslations';

export function DecompositionControls({settings:s,onChange,disabled,t}:{settings:XrdSettings;onChange:(change:Partial<XrdSettings>)=>void;disabled:boolean;t:(key:string)=>string}){
 const d=s.decomposition!,large=d.solver!==undefined;
 const patch=(change:Partial<typeof d>)=>onChange({decomposition:{...d,...change}});
 return <fieldset className="control-section" disabled={disabled}>
  <legend>{t('decomposition.widths')}</legend>
  <Check label={t(d.method==='pawley'?'decomposition.largeFixed':'decomposition.largeFixedLeBail')} value={large} onChange={enabled=>onChange({decomposition:setLargeDecomposition(d,enabled)})}/>
  <NumberField label={t('decomposition.gaussian')} value={d.gaussian_fwhm_deg} min={0} max={7} onChange={gaussian_fwhm_deg=>patch({gaussian_fwhm_deg})}/>
  <NumberField label={t('decomposition.lorentzian')} value={d.lorentzian_fwhm_deg} min={0} max={7} onChange={lorentzian_fwhm_deg=>patch({lorentzian_fwhm_deg})}/>
  <p className="analysis-note">{t('decomposition.widthHint')}</p>
  {large?<p className="analysis-note">{t('decomposition.largeHint')}</p>:<>
  <Check label={t('decomposition.refineWidth')} value={d.refine_width} onChange={refine_width=>patch({refine_width})}/>
  <Check label={t('decomposition.refineCell')} value={d.refine_cell} onChange={refine_cell=>patch({refine_cell})}/>
  {d.refine_cell&&<NumberField label={t('xrd.cellRange')} value={s.cell_range*100} min={0} max={50} onChange={v=>onChange({cell_range:v/100})}/>}
  <Check label={t('decomposition.refineZero')} value={d.refine_zero} onChange={refine_zero=>patch({refine_zero})}/>
  {d.refine_zero&&<NumberField label={t('xrd.zero')} value={s.zero_range} min={0} max={1} onChange={zero_range=>onChange({zero_range})}/>}
  </>}
  <details><summary>{t('decomposition.instrument')}</summary>
   <Check label={t('decomposition.useInstrument')} value={!!s.instrument} onChange={enabled=>onChange({instrument:enabled?[0,0,0]:null})}/>
   {s.instrument&&(['U','V','W'] as const).map((key,i)=><NumberField key={key} label={key} value={s.instrument![i]} onChange={v=>onChange({instrument:s.instrument!.map((n,j)=>j===i?v:n) as [number,number,number]})}/>)}
   <p className="analysis-note">{t('decomposition.instrumentHint')}</p>
  </details>
  {!large&&<ContextHelp label={t('uiMethodHelp')}>{t(d.method==='pawley'?'decomposition.pawleyHint':'decomposition.leBailHint')}</ContextHelp>}
  <p className="analysis-note">{t('decomposition.limits')}</p>
 </fieldset>;
}
