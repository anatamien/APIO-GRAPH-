import {useId,useLayoutEffect,useRef} from 'react';

export function DecisionDialog({message,buttons,onSelect}:{message:string;buttons:readonly {key:string;text:string}[];onSelect:(key:string)=>void}){
 const messageId=useId(),node=useRef<HTMLElement>(null),opener=useRef(document.activeElement);
 useLayoutEffect(()=>{node.current?.querySelector<HTMLButtonElement>('button')?.focus()},[message,buttons]);
 useLayoutEffect(()=>()=>{const previous=opener.current;if(previous instanceof HTMLElement&&previous.isConnected)previous.focus()},[]);
 return <div className="modal-backdrop"><section ref={node} className="dialog" role="dialog" aria-modal="true" aria-labelledby={messageId} onKeyDown={event=>{
  event.stopPropagation();
  if(event.key==='Escape'){event.preventDefault();const cancel=buttons.find(b=>b.key==='cancel');if(cancel)onSelect(cancel.key);return}
  if(event.key!=='Tab')return;
  const controls=event.currentTarget.querySelectorAll<HTMLButtonElement>('button:not(:disabled)'),first=controls[0],last=controls[controls.length-1];
  if(event.shiftKey&&document.activeElement===first){event.preventDefault();last?.focus()}
  else if(!event.shiftKey&&document.activeElement===last){event.preventDefault();first?.focus()}
 }}><p id={messageId} style={{whiteSpace:'pre-wrap'}}>{message}</p><div className="row">{buttons.map((button,i)=><button key={button.key} className={i===0?'primary':''} onClick={()=>onSelect(button.key)}>{button.text}</button>)}</div></section></div>;
}
