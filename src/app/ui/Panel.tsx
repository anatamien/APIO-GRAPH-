import {FormValidityContext,useFormValidity,ValidationMessage} from './FormValidation';
import {useEffect,useMemo,useRef,useState,type CSSProperties,type ReactNode,type ClipboardEventHandler,type PointerEvent as ReactPointerEvent} from 'react';
import {MoreHorizontal,PanelRightClose,PanelRightOpen,X} from 'lucide-react';
import {addTranslations} from '../i18n';
import type {T} from '../controls';
import {frameQueue} from '../../domain/frameQueue';
import {DEFAULT_PANEL_WIDTH,MAX_PANEL_WIDTH,MIN_PANEL_WIDTH,readPanelWidth,savePanelWidth,type PanelSizing} from './panelPreferences';

addTranslations({collapsePanel:['Свернуть панель','Collapse panel'],expandPanel:['Развернуть панель','Expand panel'],movePanel:['Перемещение панели: стрелки; Esc — закрепить справа','Move panel: arrow keys; Esc docks on the right'],panelWidth:['Ширина панели','Panel width'],panelMore:['Действия панели','Panel actions']});

export interface PanelProps{title:string;onClose:()=>void;t:T;children:ReactNode;className?:string;footer?:ReactNode;headerControl?:ReactNode;headerActions?:ReactNode;bodyClassName?:string;role?:'dialog'|'region';onPaste?:ClipboardEventHandler<HTMLElement>;fullPage?:boolean;sizing?:PanelSizing}

export function Panel({title,onClose,t,children,className='',footer,headerControl,headerActions,bodyClassName='',role,onPaste,fullPage=false,sizing:widthPolicy}:PanelProps){
 const maxWidth=widthPolicy?.maxWidth??MAX_PANEL_WIDTH,defaultWidth=widthPolicy?.defaultWidth??DEFAULT_PANEL_WIDTH;
 const node=useRef<HTMLElement>(null),drag=useRef<{x:number;y:number;left:number;top:number}|null>(null),sizing=useRef<{x:number;width:number;direction:number}|null>(null);
 const form=useFormValidity(node,t);
 const [position,setPosition]=useState<{left:number;top:number}|null>(null),[width,setWidth]=useState(()=>readPanelWidth(widthPolicy)),[collapsed,setCollapsed]=useState(false),[menu,setMenu]=useState(false);
 const positionRef=useRef(position),widthRef=useRef(width),bounds=useRef({width:0,height:0,panelWidth:0,panelHeight:0}),menuNode=useRef<HTMLDivElement>(null),menuButton=useRef<HTMLButtonElement>(null);
 const place=(value:typeof position)=>{positionRef.current=value;setPosition(value)};
 const frames=useMemo(()=>frameQueue<{left:number;top:number}>(value=>{positionRef.current=value;setPosition(value)}),[]);
 const resizeFrames=useMemo(()=>frameQueue<number>(value=>{widthRef.current=value;setWidth(value)}),[]);
 const measure=()=>{const n=node.current,parent=n?.parentElement;if(n&&parent)bounds.current={width:parent.clientWidth,height:parent.clientHeight,panelWidth:n.offsetWidth,panelHeight:n.offsetHeight}};
 const clamp=(left:number,top:number)=>{const b=bounds.current;return {left:Math.max(0,Math.min(b.width-b.panelWidth,left)),top:Math.max(0,Math.min(b.height-b.panelHeight,top))}};
 const clampWidth=(value:number)=>Math.max(Math.min(MIN_PANEL_WIDTH,bounds.current.width||innerWidth),Math.min(maxWidth,bounds.current.width||innerWidth,value));
 const resize=(value:number,save=false)=>{const next=clampWidth(value);widthRef.current=next;setWidth(next);if(save)savePanelWidth(next,widthPolicy)};
 useEffect(()=>{const n=node.current,parent=n?.parentElement;if(!n||!parent)return;const observer=new ResizeObserver(()=>{measure();setPosition(pos=>{if(!pos)return pos;const next=clamp(pos.left,pos.top);positionRef.current=next;return next.left===pos.left&&next.top===pos.top?pos:next})});observer.observe(parent);observer.observe(n);return()=>{frames.cancel();resizeFrames.cancel();observer.disconnect()}},[frames,resizeFrames]);
 useEffect(()=>{measure();setPosition(pos=>{const next=pos?clamp(pos.left,pos.top):pos;positionRef.current=next;return next})},[collapsed]);
 useEffect(()=>{
  if(!menu)return;
  const dismiss=(e:PointerEvent)=>{if(!menuNode.current?.contains(e.target as Node)&&!menuButton.current?.contains(e.target as Node))setMenu(false)};
  document.addEventListener('pointerdown',dismiss);menuNode.current?.querySelector<HTMLElement>('input[autofocus],button:not(:disabled)')?.focus();return()=>document.removeEventListener('pointerdown',dismiss);
 },[menu]);
 const toggleCollapsed=()=>{const n=node.current;if(n&&!position)place({left:n.offsetLeft,top:n.offsetTop});setMenu(false);setCollapsed(value=>!value)};
 const endResize=(e:ReactPointerEvent<HTMLDivElement>,cancel=false)=>{const d=sizing.current;if(!d)return;if(cancel){resizeFrames.cancel();resize(d.width)}else{const next=clampWidth(d.width+(e.clientX-d.x)*d.direction);resizeFrames.flush(next);savePanelWidth(next,widthPolicy)}sizing.current=null;if(e.currentTarget.hasPointerCapture(e.pointerId))e.currentTarget.releasePointerCapture(e.pointerId)};
 const style={width:`min(${width}px,100%)`,...(position?{left:0,top:0,right:'auto',bottom:'auto',transform:`translate(${position.left}px,${position.top}px)`}:{})} as CSSProperties;
 return <FormValidityContext.Provider value={form.value}><section ref={node} onInputCapture={form.capture} onBlurCapture={form.capture} role={role} onPaste={onPaste} className={`panel ${className} ${fullPage?'panel--full-page':''} ${position?'floating':''} ${collapsed?'collapsed':''}`} data-docked={!position} data-collapsed={collapsed} aria-label={title} style={fullPage?{width:'100%'}:style}>
  {!fullPage&&<div className="panel-resizer" role="separator" aria-label={t('panelWidth')} title={t('panelWidth')} aria-orientation="vertical" aria-valuemin={MIN_PANEL_WIDTH} aria-valuemax={maxWidth} aria-valuenow={Math.round(width)} tabIndex={collapsed?-1:0}
   onDoubleClick={()=>resize(defaultWidth,true)} onKeyDown={e=>{if(!['ArrowLeft','ArrowRight','Home','End'].includes(e.key))return;e.preventDefault();e.stopPropagation();measure();resize(e.key==='Home'?MIN_PANEL_WIDTH:e.key==='End'?maxWidth:widthRef.current+(e.key==='ArrowLeft'?1:-1)*(e.shiftKey?40:10),true)}}
   onPointerDown={e=>{if(e.button!==0)return;e.preventDefault();e.stopPropagation();measure();sizing.current={x:e.clientX,width:node.current!.offsetWidth,direction:positionRef.current?1:-1};e.currentTarget.setPointerCapture(e.pointerId)}} onPointerMove={e=>{const d=sizing.current;if(d)resizeFrames.push(clampWidth(d.width+(e.clientX-d.x)*d.direction))}} onPointerUp={e=>endResize(e)} onPointerCancel={e=>endResize(e,true)} onLostPointerCapture={e=>endResize(e,true)}/> }
  <div className={`panel-header ${fullPage?'':'draggable'}`} tabIndex={fullPage?-1:0} aria-label={fullPage?undefined:`${title}. ${t('movePanel')}`} onKeyDown={e=>{if(fullPage||e.target!==e.currentTarget)return;if(e.key==='Escape'){e.preventDefault();e.stopPropagation();frames.cancel();drag.current=null;place(null)}if(e.key.startsWith('Arrow')){e.preventDefault();e.stopPropagation();const n=node.current;if(n){measure();const pos=positionRef.current??{left:n.offsetLeft,top:n.offsetTop};place(clamp(pos.left+(e.key==='ArrowLeft'?-16:e.key==='ArrowRight'?16:0),pos.top+(e.key==='ArrowUp'?-16:e.key==='ArrowDown'?16:0)))}}}}
   onPointerDown={e=>{if(fullPage||e.button!==0||(e.target as Element).closest('button,input,select,summary,a'))return;const n=node.current!;measure();const pos=positionRef.current??{left:n.offsetLeft,top:n.offsetTop};drag.current={x:e.clientX,y:e.clientY,...pos};e.currentTarget.setPointerCapture(e.pointerId)}}
   onPointerMove={e=>{const d=drag.current;if(d&&Math.hypot(e.clientX-d.x,e.clientY-d.y)>3)frames.push(clamp(d.left+e.clientX-d.x,d.top+e.clientY-d.y))}}
   onPointerUp={e=>{const d=drag.current;if(!d)return;if(Math.hypot(e.clientX-d.x,e.clientY-d.y)>3)frames.flush(clamp(d.left+e.clientX-d.x,d.top+e.clientY-d.y));else frames.cancel();drag.current=null;if(e.currentTarget.hasPointerCapture(e.pointerId))e.currentTarget.releasePointerCapture(e.pointerId)}} onPointerCancel={()=>{frames.cancel();drag.current=null}} onLostPointerCapture={()=>{frames.cancel();drag.current=null}}>
   <div className="panel-title"><h2 title={title} className={headerControl?'visually-hidden':undefined}>{title}</h2>{headerControl}</div>
   <div className="panel-actions">{headerActions&&!collapsed&&<button ref={menuButton} title={t('panelMore')} aria-label={t('panelMore')} aria-expanded={menu} aria-haspopup="menu" onClick={()=>setMenu(value=>!value)}><MoreHorizontal size={16}/></button>}{!fullPage&&<button title={t(collapsed?'expandPanel':'collapsePanel')} aria-label={t(collapsed?'expandPanel':'collapsePanel')} aria-expanded={!collapsed} onClick={toggleCollapsed}>{collapsed?<PanelRightClose size={16}/>:<PanelRightOpen size={16}/>}</button>}<button title={t('close')} aria-label={t('close')} onClick={onClose}><X size={16}/></button></div>
  </div>
  {menu&&!collapsed&&<div ref={menuNode} className="panel-context-menu" role="menu" aria-label={t('panelMore')} onClick={e=>{if((e.target as Element).closest('button'))setMenu(false)}} onKeyDown={e=>{if(e.key==='Escape'){e.preventDefault();e.stopPropagation();setMenu(false);menuButton.current?.focus()}if(['ArrowDown','ArrowUp','Home','End'].includes(e.key)&&(!(e.target instanceof HTMLInputElement)||['ArrowDown','ArrowUp'].includes(e.key))){e.preventDefault();e.stopPropagation();const items=[...e.currentTarget.querySelectorAll<HTMLButtonElement>('button:not(:disabled)')],index=items.indexOf(document.activeElement as HTMLButtonElement),next=e.key==='Home'?0:e.key==='End'?items.length-1:(index+(e.key==='ArrowDown'?1:-1)+items.length)%items.length;items[next]?.focus()}}}>{headerActions}</div>}
  <div className={`panel-body ${bodyClassName}`} hidden={collapsed} inert={collapsed}>{children}</div>
  {footer&&<div className="panel-footer" hidden={collapsed} inert={collapsed}><ValidationMessage/>{footer}</div>}
 </section></FormValidityContext.Provider>;
}
