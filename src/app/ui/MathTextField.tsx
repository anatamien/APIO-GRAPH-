import {useId,useRef} from 'react';
import {Omega} from 'lucide-react';
import {showSymbolsFor} from '../../features/inspector/symbols';
import type {T} from '../controls';

/** A plain document string with the existing scientific symbol insertion target. */
export function MathTextField({label,value,onChange,t,symbolTarget,describedBy,stack=false}:{label:string;value:string;onChange:(text:string)=>void;t:T;symbolTarget?:string;describedBy?:string;stack?:boolean}){
 const id=useId(),input=useRef<HTMLInputElement>(null),symbols=`${t('symbols')}: ${label}`;
 return <div className={`math-text-field ${stack?'field--stack':''}`}><label htmlFor={id}>{label}</label><div className="math-text-value"><input ref={input} id={id} type="text" aria-label={label} aria-describedby={describedBy} title={value} data-symbol-target={symbolTarget} value={value} onChange={e=>onChange(e.target.value)}/><button type="button" title={symbols} aria-label={symbols} onMouseDown={e=>e.preventDefault()} onClick={()=>{if(input.current)showSymbolsFor(input.current)}}><Omega size={16}/></button></div></div>;
}
