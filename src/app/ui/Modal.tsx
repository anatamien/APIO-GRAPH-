import {createPortal} from 'react-dom';
import {useId,useLayoutEffect,useRef,type ReactNode} from 'react';

/** App messages keep keyboard focus until their recovery action completes. */
export function Modal({title,children,footer,onClose,role='dialog',className=''}:{title:string;children?:ReactNode;footer:ReactNode;onClose:()=>void;role?:'dialog'|'alertdialog';className?:string}){
 const titleId=useId(),node=useRef<HTMLElement>(null),opener=useRef(document.activeElement);
 useLayoutEffect(()=>{node.current?.querySelector<HTMLButtonElement>('.modal-actions button:not(:disabled)')?.focus();return()=>{const previous=opener.current;if(previous instanceof HTMLElement&&previous.isConnected)previous.focus()}},[]);
 return createPortal(<div className="modal-backdrop"><section ref={node} className={`dialog app-message ${className}`} role={role} aria-modal="true" aria-labelledby={titleId} onKeyDown={e=>{e.stopPropagation();if(e.key==='Escape'){e.preventDefault();onClose();return}if(e.key!=='Tab')return;const items=[...e.currentTarget.querySelectorAll<HTMLElement>('button:not(:disabled),summary,a[href],input:not(:disabled),textarea:not(:disabled),select:not(:disabled)')].filter(el=>!!el.getClientRects().length),first=items[0],last=items[items.length-1];if(e.shiftKey&&document.activeElement===first){e.preventDefault();last?.focus()}else if(!e.shiftKey&&document.activeElement===last){e.preventDefault();first?.focus()}}}><h2 id={titleId}>{title}</h2>{children&&<div className="modal-content">{children}</div>}<div className="modal-actions">{footer}</div></section></div>,document.body);
}
