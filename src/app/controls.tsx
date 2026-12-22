import {useDraftValidity} from './ui/FormValidation';
import {Children,isValidElement,useEffect,useId,useRef,useState,type ReactNode} from 'react';
import {addTranslations,translate} from './i18n';
import {useUiPreferences} from './ui/UiPreferences';
export type T=(key:string)=>string;
export function Field({label,children,layout='auto'}:{label:string;children:ReactNode;layout?:'auto'|'row'|'stack'}){const stack=layout==='stack'||layout==='auto'&&Children.toArray(children).some(child=>isValidElement(child)&&child.type==='textarea');return <label className={`field field--${stack?'stack':'row'}`}><span>{label}</span>{children}</label>}
export function FileButton({label,accept,multiple=false,disabled=false,onFiles}:{label:string;accept:string;multiple?:boolean;disabled?:boolean;onFiles:(files:FileList|null)=>void}){
 const input=useRef<HTMLInputElement>(null);
 return <div><button type="button" className="file-picker" disabled={disabled} onClick={()=>input.current?.click()}>{label}</button><input ref={input} hidden type="file" aria-label={label} accept={accept} multiple={multiple} disabled={disabled} onChange={e=>{onFiles(e.target.files);e.target.value=''}}/></div>;
}
export function NumberField({label,value,onChange,min,max,step='any',precision,mixed=false}:{label:string;value:number;onChange:(n:number)=>void;min?:number;max?:number;step?:number|'any';precision?:number;mixed?:boolean}){
 const [draft,setDraft]=useState(mixed?'':String(value)),[bad,setBad]=useState(false),[edited,setEdited]=useState(false),errorId=useId(),{language}=useUiPreferences(),t=translate(language);
 useEffect(()=>{setDraft(mixed?'':String(value));setBad(false);setEdited(false)},[value,mixed]);
 const number=Number(draft),draftInvalid=edited&&!(mixed&&!draft.trim())&&(!draft.trim()||!Number.isFinite(number)||(min!==undefined&&number<min)||(max!==undefined&&number>max));useDraftValidity(errorId,draftInvalid,label);
 const commit=(text:string,showError=false)=>{if(mixed&&!text.trim())return;const parsed=Number(text),n=precision===undefined?parsed:Number(parsed.toFixed(precision)),valid=text.trim()!==''&&Number.isFinite(n)&&(min===undefined||n>=min)&&(max===undefined||n<=max);if(showError||valid)setBad(!valid);if(valid){if(n!==parsed)setDraft(String(n));if(n!==value||mixed)onChange(n)}};
 return <Field label={label}><input aria-label={label} type="number" required={!mixed} data-numeric-draft={edited} value={draft} min={min} max={max} step={step} placeholder={mixed?t('uiMixed'):undefined} aria-valuetext={mixed?t('uiMixed'):undefined} aria-invalid={bad} aria-describedby={bad?errorId:undefined} title={mixed?t('uiMixed'):draft} onChange={e=>{setEdited(true);setDraft(e.target.value);commit(e.target.value)}} onBlur={()=>{commit(draft,true);const n=Number(draft);if(draft.trim()&&Number.isFinite(n)&&(min===undefined||n>=min)&&(max===undefined||n<=max))setDraft(mixed?'':String(value))}} onKeyDown={e=>{if(e.key==='Enter')e.currentTarget.blur();if(e.key==='Escape'){setDraft(mixed?'':String(value));setBad(false);setEdited(false)}}}/>{bad&&<small id={errorId} className="field-error" role="status">{t('uiNumberRequired')}{min!==undefined?` ≥ ${min}`:''}{max!==undefined?` ≤ ${max}`:''}</small>}</Field>
}
export function Check({label,value,onChange,mixed=false,disabled=false}:{label:string;value:boolean;onChange:(n:boolean)=>void;mixed?:boolean;disabled?:boolean}){return <label className="check"><input ref={node=>{if(node)node.indeterminate=mixed}} type="checkbox" disabled={disabled} checked={mixed?false:value} aria-checked={mixed?'mixed':undefined} onChange={e=>onChange(e.target.checked)}/><span>{label}</span></label>}
export function Select({label,value,items,onChange,disabled,layout}:{label:string;value:string;items:[string,string][];onChange:(v:string)=>void;disabled?:boolean;layout?:'auto'|'row'|'stack'}){return <Field label={label} layout={layout}><select aria-label={label} value={value} disabled={disabled} title={items.find(([key])=>key===value)?.[1]} onChange={e=>onChange(e.target.value)}>{items.map(([key,text])=><option key={key} value={key}>{text}</option>)}</select></Field>}
export function SegmentControl({label,value,items,onChange,icons}:{label:string;value:string;items:[string,string][];onChange:(v:string)=>void;icons?:Record<string,ReactNode>}){
 const {language}=useUiPreferences(),mixed=translate(language)('uiMixed'),selected=items.findIndex(([key])=>key===value);
 return <div className="segment-field"><span>{label}</span><div className="segments" role="radiogroup" aria-label={label} aria-description={value==='mixed'?mixed:undefined} onKeyDown={e=>{const step=e.key==='ArrowLeft'||e.key==='ArrowUp'?-1:e.key==='ArrowRight'||e.key==='ArrowDown'?1:0;if(!items.length||!step&&e.key!=='Home'&&e.key!=='End')return;e.preventDefault();e.stopPropagation();const index=e.key==='Home'?0:e.key==='End'?items.length-1:(selected+step+items.length)%items.length;onChange(items[index][0]);e.currentTarget.querySelectorAll<HTMLButtonElement>('button')[index]?.focus()}}>{items.map(([key,text],i)=><button type="button" role="radio" aria-label={text} title={text} aria-checked={key===value} tabIndex={key===value||selected<0&&i===0?0:-1} key={key} onClick={()=>onChange(key)}>{icons?.[key]??text}</button>)}</div>{value==='mixed'&&<small className="segment-mixed">{mixed}</small>}</div>;
}

export {Panel} from './ui/Panel';
export {ParameterGroup} from './ui/PanelLayout';
export {ContextHelp} from './ui/ContextHelp';
addTranslations({uiNumberRequired:['Введите конечное число','Enter a finite number']});

export {ActionButton,ValidationMessage} from './ui/FormValidation';
