import {createContext,useCallback,useContext,useLayoutEffect,useMemo,useRef,useState,type ButtonHTMLAttributes,type RefObject} from 'react';
import {addTranslations} from '../i18n';
import type {T} from '../controls';

addTranslations({uiFixParameters:['Проверьте параметры:','Check these parameters:']});
interface FormValidity {invalid:boolean;reason:string;report:(id:string,label:string|null)=>void;validate:()=>boolean}
const empty:FormValidity={invalid:false,reason:'',report:()=>{},validate:()=>true};
export const FormValidityContext=createContext<FormValidity>(empty);

/** Local UI drafts only. Opening a legacy value never rewrites or coerces it. */
export function useFormValidity(node:RefObject<HTMLElement|null>,t:T){
 const [fields,setFields]=useState<Map<string,string>>(()=>new Map()),[native,setNative]=useState<string[]>([]),edited=useRef(new WeakSet<HTMLInputElement>()),deferred=useRef<number|null>(null);
 const report=useCallback((id:string,label:string|null)=>setFields(old=>{if(label===null&&!old.has(id)||label!==null&&old.get(id)===label)return old;const next=new Map(old);if(label===null)next.delete(id);else next.set(id,label);return next}),[]);
 const collect=useCallback(()=>[...node.current?.querySelectorAll<HTMLInputElement>('input[type=number]')??[]].filter(input=>!input.disabled&&(input.hasAttribute('data-numeric-draft')?input.dataset.numericDraft==='true':edited.current.has(input))&&!input.validity.valid).map(input=>input.getAttribute('aria-label')||input.closest('label')?.querySelector('span')?.textContent||input.name||'—'),[node]);
 const sync=useCallback(()=>{const labels=collect();setNative(old=>old.length===labels.length&&old.every((v,i)=>v===labels[i])?old:labels);return labels},[collect]);
 useLayoutEffect(()=>{sync()});
 useLayoutEffect(()=>()=>{if(deferred.current!==null)window.clearTimeout(deferred.current)},[]);
 const validate=useCallback(()=>sync().length===0&&fields.size===0,[fields,sync]);
 const invalid=fields.size>0||native.length>0,reason=invalid?`${t('uiFixParameters')} ${[...new Set([...fields.values(),...native])].join(', ')}`:'';
 const value=useMemo(()=>({invalid,reason,report,validate}),[invalid,reason,report,validate]);
 const capture=(event:{target:EventTarget})=>{
  if(!(event.target instanceof HTMLInputElement)||event.target.type!=='number')return;
  edited.current.add(event.target);
  if(deferred.current!==null)window.clearTimeout(deferred.current);
  // A capture-phase microtask can restore a controlled value before React's onChange.
  deferred.current=window.setTimeout(()=>{deferred.current=null;sync()},0);
 };
 return {value,capture};
}
export function useDraftValidity(id:string,invalid:boolean,label:string){
 const {report}=useContext(FormValidityContext);
 useLayoutEffect(()=>{report(id,invalid?label:null);return()=>report(id,null)},[id,invalid,label,report]);
}
export function ValidationMessage(){const {invalid,reason}=useContext(FormValidityContext);return invalid?<small className="form-validity-message" role="status">{reason}</small>:null}
export function ActionButton({disabled,onClick,title,...props}:ButtonHTMLAttributes<HTMLButtonElement>){
 const form=useContext(FormValidityContext);
 return <button {...props} disabled={disabled||form.invalid} title={title??(form.invalid?form.reason:undefined)} onClick={event=>{if(!form.validate()){event.preventDefault();event.stopPropagation();return}onClick?.(event)}}/>;
}
