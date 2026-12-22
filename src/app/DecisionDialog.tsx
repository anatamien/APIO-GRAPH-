import {useId,useLayoutEffect,useRef} from 'react';

export function DecisionDialog({message,feedback,buttons,onSelect}:{message:string;feedback?:string;buttons:readonly {key:string;text:string}[];onSelect:(key:string)=>void}){
 const messageId=useId(),node=useRef<HTMLElement>(null),messageNode=useRef<HTMLParagraphElement>(null),opener=useRef(document.activeElement);
 const scrollMessage=buttons.length===1&&message.includes('\n');
 useLayoutEffect(()=>{
  if(scrollMessage){
   if(messageNode.current)messageNode.current.scrollTop=0;
   messageNode.current?.focus({preventScroll:true});
  }else node.current?.querySelector<HTMLButtonElement>('button')?.focus();
 },[message,buttons,scrollMessage]);
 useLayoutEffect(()=>()=>{const previous=opener.current;if(previous instanceof HTMLElement&&previous.isConnected)previous.focus()},[]);
 return <div className="modal-backdrop"><section ref={node} className={scrollMessage?'dialog decision-report':'dialog'} role="dialog" aria-modal="true" aria-labelledby={messageId} onKeyDown={event=>{
  event.stopPropagation();
  if(event.key==='Escape'){event.preventDefault();const cancel=buttons.find(b=>b.key==='cancel');if(cancel)onSelect(cancel.key);return}
  if(event.key!=='Tab')return;
  const controls=event.currentTarget.querySelectorAll<HTMLElement>('[tabindex="0"],button:not(:disabled)'),first=controls[0],last=controls[controls.length-1];
  if(event.shiftKey&&document.activeElement===first){event.preventDefault();last?.focus()}
  else if(!event.shiftKey&&document.activeElement===last){event.preventDefault();first?.focus()}
 }}><p ref={messageNode} id={messageId} tabIndex={scrollMessage?0:undefined} style={{whiteSpace:'pre-wrap'}}>{message}</p>{feedback&&<div role="status">{feedback}</div>}<div className="row">{buttons.map((button,i)=><button key={button.key} className={i===0?'primary':''} onClick={()=>onSelect(button.key)}>{button.text}</button>)}</div></section></div>;
}
