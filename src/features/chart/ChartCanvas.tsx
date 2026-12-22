import {objectBounds,type ScreenBounds} from '../../domain/objectBounds';
import {prepareAlignment,alignObjects,unionBounds,type AlignmentPlan,type AlignmentResult} from '../../domain/objectAlignment';
import {canvasViewBox,sheetFrame} from '../../domain/sheetViewport';
import {pointUncertainty} from '../../domain/uncertainty';
import {TABLE_CELL_MIME,copyTableCells,pasteTableCells} from '../../domain/tableClipboard';
import {AxisCopyButton,type AxisLabelSource} from '../inspector/DocumentActions';
import {TableCellSelection} from './TableCellSelection';
import {TableCellEditor} from './TableCellEditor';
import {getTableSelection,selectTableCells,clearTableCellSelection} from './tableSelection';
import {TableDividers} from './TableDividers';
import {FixedTableLayer,isFixedTable,type TableLayerEvents} from './FixedTableLayer';
import {tableObject,makeDiagramTable,layoutTable,scaleTable,growTableContent,type DiagramTable} from '../../domain/diagramTable';
import {useEffect,useLayoutEffect,useMemo,useRef,useState,useId,type PointerEvent,type MouseEvent} from 'react';
import type {ProjectDocument,Anchor,DrawObject,XY,TextPart} from '../../domain/model';
import {makeObject} from '../../domain/model';
import {createCoordinates,anchorPixel,snapIndex,sameCandidates,pointAnchor,axisTicks,assertAxisRange,textRotation,type Candidate} from '../../domain/geometry';
import {ChartScene,ObjectGeometry} from './ChartScene';
import type {Tool} from '../tools/ToolBar';
import type {Settings} from '../settings/store';
import type {T} from '../../app/controls';
import {validView,zoomView} from '../../domain/navigation';
import {layoutText} from '../../domain/textGeometry';
import {replaceText} from '../../domain/textEditing';
import {frameQueue} from '../../domain/frameQueue';
import type {SignalInteractionStore} from '../analysis/signalInteraction';
import {SignalDraftLayer} from '../analysis/SignalDraftLayer';
export interface ChartProps {objectPropertiesId?:string|null;onObjectProperties?:(id:string)=>void;axisLabelSource?:AxisLabelSource;project:ProjectDocument;tableDraft?:DiagramTable;compact?:boolean;objectLayer?:boolean;transparent?:boolean;onAreaActivate?:(id:string,source?:'picker')=>void;onAreaNavigate?:(id:string,v:ProjectDocument['viewport'])=>void;tool:Tool;setTool:(t:Tool)=>void;selection:string[];onSelect:(s:string[])=>void;onChange:(label:string,fn:(p:ProjectDocument)=>ProjectDocument)=>void;onNavigate:(viewport:ProjectDocument['viewport'])=>void;previewing?:boolean;settings:Settings;t:T;onImport:()=>void;onManual:()=>void;readOnly:boolean;signalInteraction?:SignalInteractionStore}
interface Gesture {kind:'draw'|'move'|'handle'|'pan'|'cells'|'marquee';objects?:DrawObject[];selectionBefore?:string[];additive?:boolean;cellIndex?:number;alignment?:AlignmentPlan;start:XY;anchor:Anchor;object?:DrawObject;handle?:string;fixed?:Anchor;tableFixed?:XY;pointerId:number;before:ProjectDocument}
type PointerInput=Pick<PointerEvent<SVGSVGElement>,'clientX'|'clientY'|'buttons'|'altKey'|'shiftKey'|'pointerId'>;
function direction(start:XY,end:XY):XY|null {
 const scale=Math.max(Math.abs(start.x),Math.abs(start.y),Math.abs(end.x),Math.abs(end.y),Number.MIN_VALUE);
 const dx=end.x/scale-start.x/scale,dy=end.y/scale-start.y/scale,n=Math.hypot(dx,dy);
 return n>0&&Number.isFinite(n)?{x:dx/n,y:dy/n}:null;
}
function orthogonal(start:XY,end:XY):XY{return Math.abs(end.x-start.x)>=Math.abs(end.y-start.y)?{x:end.x,y:start.y}:{x:start.x,y:end.y}}
function logSpan(min:number,max:number):number {const scale=Math.max(Math.abs(min),Math.abs(max),Number.MIN_VALUE);return Math.log(scale)+Math.log(max/scale-min/scale)}
export function ChartCanvas({project:p,axisLabelSource,onObjectProperties,objectPropertiesId,tableDraft,compact=false,transparent=false,objectLayer=false,tool,setTool,selection,onSelect,onChange,onNavigate,previewing=false,settings,t,onImport,onManual,readOnly,signalInteraction}:ChartProps){
 const [tablePaste,setTablePaste]=useState<{objectId:string;index:number;plain:string;rich:string}|null>(null),[tablePasteError,setTablePasteError]=useState(''),cellClipboard=useRef<{copy:(e:ClipboardEvent)=>void;paste:(e:ClipboardEvent)=>void}>({copy:()=>{},paste:()=>{}});
 useEffect(()=>{const popup=(target:EventTarget|null)=>target instanceof Element&&!!target.closest('[role=dialog],[role=alertdialog],[role=menu]');const copy=(e:ClipboardEvent)=>{if(!popup(e.target))cellClipboard.current.copy(e)},paste=(e:ClipboardEvent)=>{if(!popup(e.target))cellClipboard.current.paste(e)};window.addEventListener('copy',copy,true);window.addEventListener('paste',paste,true);return()=>{window.removeEventListener('copy',copy,true);window.removeEventListener('paste',paste,true)}},[]);
 const cellSession=useRef(0),pendingCellEnter=useRef<{objectId:string;index:number}|null>(null),tableKeyboard=useRef<(e:KeyboardEvent)=>void>(()=>{});
 useEffect(()=>{const key=(e:KeyboardEvent)=>tableKeyboard.current(e);window.addEventListener('keydown',key,true);return()=>window.removeEventListener('keydown',key,true)},[]);
 const clipId=useId().replace(/:/g,''),[alignmentGuide,setAlignmentGuide]=useState<AlignmentResult>({dx:0,dy:0,gaps:[]}),[marquee,setMarquee]=useState<ScreenBounds|null>(null),[groupDraft,setGroupDraft]=useState<DrawObject[]|null>(null),groupLatest=useRef<DrawObject[]|null>(null);
 const selectedTargets=useMemo(()=>new Set(selection),[selection]),groupDraftMap=useMemo(()=>groupDraft?new Map(groupDraft.map(o=>[o.id,o])):null,[groupDraft]);
 const clientTransform=useRef<DOMMatrix|null>(null);
 const host=useRef<HTMLDivElement>(null),svg=useRef<SVGSVGElement>(null),captured=useRef<SVGSVGElement|null>(null),gesture=useRef<Gesture|null>(null),panLatest=useRef<ProjectDocument['viewport']|null>(null);
 const [size,setSize]=useState({width:1200,height:760}),[draft,setDraft]=useState<DrawObject|null>(null),[panView,setPanView]=useState<ProjectDocument['viewport']|null>(null),[hover,setHover]=useState<Candidate[]>([]),[candidateIndex,setCandidateIndex]=useState(0),[textDraft,setTextDraft]=useState<{anchor:Anchor;position:XY;object?:DrawObject;existingId?:string;cellIndex?:number;session?:number;value:string}|null>(null),[axisDraft,setAxisDraft]=useState<{axis:'x'|'y';position:XY;value:string}|null>(null),[space,setSpace]=useState(false);
 useEffect(()=>{const h=host.current;if(!h)return;const r=new ResizeObserver(entries=>{const {width,height}=entries[0].contentRect;clientTransform.current=null;setSize({width:Math.max(compact?90:300,width),height:Math.max(compact?80:250,height)})});r.observe(h);return()=>r.disconnect()},[]);
 const draftLatest=useRef<DrawObject|null>(null),pointerHandler=useRef<(e:PointerInput)=>void>(()=>{});
 const pointerFrames=useMemo(()=>frameQueue<PointerInput>(e=>pointerHandler.current(e)),[]);
 const updateDraft=(value:DrawObject|null)=>{draftLatest.current=value;setDraft(value)};
 const shown=useMemo(()=>panView?{...p,viewport:panView}:p,[p,panView]);
 const c=useMemo(()=>createCoordinates(shown,size.width,size.height),[shown.viewport,p.axes,size.width,size.height,p.page.paddingPx]);
 const find=useMemo(()=>readOnly||objectLayer||tool==='pan'?(_x:number,_y:number,_r?:number):Candidate[]=>[]:snapIndex(p,c),[p.datasets,p.series,p.calculations,p.extensions.sourceRows,c,readOnly,objectLayer,tool]);
 // Root SVG client coordinates stay fixed while axes pan/zoom. Avoid forced layout per input event.
 useLayoutEffect(()=>{clientTransform.current=null},[size.width,size.height,settings.left,p.extensions.documentMode==='sheet'?p.viewport:null]);
 const pixel=(e:{clientX:number;clientY:number})=>{const node=svg.current;if(!node)return{x:0,y:0};if(!clientTransform.current){const matrix=node.getScreenCTM();if(!matrix)return{x:0,y:0};clientTransform.current=matrix.inverse()}const pt=new DOMPoint(e.clientX,e.clientY).matrixTransform(clientTransform.current);return{x:pt.x,y:pt.y}};
 const anchorAt=(pos:XY,alt=false):Anchor=>{
  if(p.extensions.documentMode==='sheet')return{mode:'data',x:c.x.invert(pos.x),y:c.y.invert(pos.y)};
  if(!alt&&settings.snap==='dataPoint'){const candidates=find(pos.x,pos.y,settings.snapRadius);if(candidates.length)return pointAnchor(candidates[candidateIndex%candidates.length])}
  let x=c.x.invert(pos.x),y=c.y.invert(pos.y);
  if(!alt&&settings.snap==='grid'){const xs=axisTicks(p.axes.x,p.viewport.xMin,p.viewport.xMax),ys=axisTicks(p.axes.y,p.viewport.yMin,p.viewport.yMax);x=xs.reduce((best,v)=>Math.abs(c.x(v)-pos.x)<Math.abs(c.x(best)-pos.x)?v:best,xs[0]??x);y=ys.reduce((best,v)=>Math.abs(c.y(v)-pos.y)<Math.abs(c.y(best)-pos.y)?v:best,ys[0]??y)}
  return {mode:'data',x,y};
 };
 const clear=()=>{setAlignmentGuide(old=>old.x===undefined&&old.y===undefined&&!old.gaps.length?old:{dx:0,dy:0,gaps:[]});setMarquee(null);groupLatest.current=null;setGroupDraft(null);if(p.extensions.documentMode==='sheet')clientTransform.current=null;pointerFrames.cancel();const g=gesture.current;gesture.current=null;if(g&&captured.current?.hasPointerCapture(g.pointerId))captured.current.releasePointerCapture(g.pointerId);captured.current=null;panLatest.current=null;updateDraft(null);setPanView(null)};
 const finishPan=()=>{if(gesture.current?.kind!=='pan')return;if(panLatest.current)onNavigate(panLatest.current);clear()};
 useEffect(()=>{const down=(e:KeyboardEvent)=>{if(e.target instanceof HTMLElement&&e.target.closest('input,textarea,select,[contenteditable]'))return;const control=e.target instanceof Element&&e.target.closest('button,a[href],summary,[role=button]');if(e.code==='Space'&&!control){e.preventDefault();setSpace(true)}if(e.key==='Escape'){const g=gesture.current;if(g?.kind==='marquee')onSelect(g.selectionBefore??[]);clear();setTextDraft(null);setAxisDraft(null);setHover([]);setCandidateIndex(0)}if(e.key==='Tab'&&!control&&hover.length>1){e.preventDefault();setCandidateIndex(i=>(i+hover.length+(e.shiftKey?-1:1))%hover.length)}};const up=(e:KeyboardEvent)=>{if(e.code==='Space')setSpace(false)};const blur=()=>{clear();setSpace(false)};window.addEventListener('keydown',down);window.addEventListener('keyup',up);window.addEventListener('blur',blur);return()=>{window.removeEventListener('keydown',down);window.removeEventListener('keyup',up);window.removeEventListener('blur',blur)}},[hover.length]);
 useLayoutEffect(()=>{if(tool==='pan'){setHover(prev=>prev.length?[]:prev);setCandidateIndex(0)}},[tool]);
 // A non-passive listener consumes wheel input only over the chart, not over panels.
 const wheelState=useRef({p,size,previewing,onNavigate,pixel});wheelState.current={p,size,previewing,onNavigate,pixel};
 useEffect(()=>{
  const node=host.current;if(!node)return;let view:ProjectDocument['viewport']|null=null;
  const frames=frameQueue<ProjectDocument['viewport']>(next=>{wheelState.current.onNavigate(next);view=null});
  const wheel=(e:WheelEvent)=>{
   const {p,size,previewing,pixel}=wheelState.current;
   if(previewing||gesture.current||e.deltaY===0||(e.target instanceof Element&&e.target.closest('.inline-text,.table-cell-editor')))return;e.preventDefault();setHover(prev=>prev.length?[]:prev);
   const current=view??p.viewport,pos=pixel(e),coords=createCoordinates({...p,viewport:current},size.width,size.height);
   const delta=e.deltaY*(e.deltaMode===1?16:e.deltaMode===2?size.height:1),next=zoomView(current,{x:coords.x.invert(pos.x),y:coords.y.invert(pos.y)},Math.exp(Math.max(-1,Math.min(1,delta*0.002))));
   if(next){view=next;frames.push(next)}
  };
  node.addEventListener('wheel',wheel,{passive:false});return()=>{frames.cancel();node.removeEventListener('wheel',wheel)};
 },[]);
 useEffect(()=>()=>pointerFrames.cancel(),[pointerFrames]);
 const moveAnchor=(a:Anchor,dx:number,dy:number):Anchor=>a.mode==='page'&&p.extensions.documentMode==='sheet'?{mode:'data',x:a.pageX*10+dx/size.width*10,y:10-a.pageY*10-dy/size.height*10}:a.mode==='page'?{...a,pageX:Math.max(0,Math.min(1,a.pageX+dx/size.width)),pageY:Math.max(0,Math.min(1,a.pageY+dy/size.height))}:a.mode==='point'?{...a,offsetXpx:a.offsetXpx+dx,offsetYpx:a.offsetYpx+dy}:{mode:'data',x:a.x+(c.x.invert(dx)-c.x.invert(0)),y:a.y+(c.y.invert(dy)-c.y.invert(0))};
 const rectangleCorners=(o:DrawObject):XY[]=>{const a=anchorPixel(p,o.anchors[0],c),layout=o.type==='table'&&o.table?layoutTable(o.table,o.style):null,b=layout?{x:a.x+(o.geometry.widthPx??layout.width),y:a.y+(o.geometry.heightPx??layout.height)}:anchorPixel(p,o.anchors[1]??o.anchors[0],c),left=Math.min(a.x,b.x),right=Math.max(a.x,b.x),top=Math.min(a.y,b.y),bottom=Math.max(a.y,b.y);return[{x:left,y:top},{x:right,y:top},{x:right,y:bottom},{x:left,y:bottom}]};
 const fixedCorner=(o:DrawObject,index:number):Anchor=>{const pos=rectangleCorners(o)[(index+2)%4];const existing=o.anchors.find(a=>{const pt=anchorPixel(p,a,c);return Math.hypot(pt.x-pos.x,pt.y-pos.y)<1e-6});return existing??(o.anchors.every(a=>a.mode==='page')?{mode:'page',pageX:Math.max(0,Math.min(1,pos.x/size.width)),pageY:Math.max(0,Math.min(1,pos.y/size.height))}:{mode:'data',x:c.x.invert(pos.x),y:c.y.invert(pos.y)})};
 const lineHandle=(o:DrawObject):XY=>{
  const origin=anchorPixel(p,o.anchors[0],c),vx=o.geometry.directionX??1,vy=o.geometry.directionY??0;
  const lx=vx===0?-Infinity:Math.log(Math.abs(vx))+Math.log(c.right-c.left)-logSpan(p.viewport.xMin,p.viewport.xMax),ly=vy===0?-Infinity:Math.log(Math.abs(vy))+Math.log(c.bottom-c.top)-logSpan(p.viewport.yMin,p.viewport.yMax),largest=Math.max(lx,ly);
  const dx=Math.sign(vx)*Math.exp(lx-largest),dy=-Math.sign(vy)*Math.exp(ly-largest),n=Math.hypot(dx,dy)||1;
  return{x:origin.x+dx/n*72,y:origin.y+dy/n*72};
 };
 const cycleTarget=(e:PointerEvent<SVGSVGElement>):string|undefined=>{
  const hits=new Set(document.elementsFromPoint(e.clientX,e.clientY).map(node=>node.closest('[data-object]')?.getAttribute('data-object')??node.closest('[data-target]')?.getAttribute('data-target')?.replace(/^object:/,'')).filter((value):value is string=>!!value));
  const candidates=p.objects.map((o,index)=>({o,index})).filter(({o})=>o.visible&&hits.has(o.id)).sort((a,b)=>b.o.zIndex-a.o.zIndex||b.index-a.index).map(({o})=>`object:${o.id}`);
  if(!candidates.length)return;
  const current=candidates.findIndex(value=>selectedTargets.has(value));return candidates[(current+1)%candidates.length];
 };
 const pointerDown=(e:PointerEvent<SVGSVGElement>)=>{
  if(previewing)return;const pos=pixel(e);
  if(e.button===1||(e.button===0&&(tool==='pan'||space))){e.preventDefault();clear();setHover([]);gesture.current={kind:'pan',start:pos,anchor:anchorAt(pos,true),pointerId:e.pointerId,before:p};captured.current=e.currentTarget;captured.current.setPointerCapture(e.pointerId);return}
  if(e.button!==0||textDraft&&textDraft.cellIndex===undefined)return;
  if(axisDraft)window.dispatchEvent(new Event('apio:commit-editor'));
  const hit=document.elementFromPoint(e.clientX,e.clientY)??e.target as Element;let target=hit.closest('[data-target]')?.getAttribute('data-target');
  if(textDraft?.cellIndex!==undefined&&hit.closest('[data-object]')?.getAttribute('data-object')===textDraft.object?.id&&Number(hit.closest('[data-table-cell]')?.getAttribute('data-table-cell'))===textDraft.cellIndex){e.preventDefault();return}
  const signal=signalInteraction?.getSnapshot();
  if(!readOnly&&tool==='select'&&signal&&(signal.mode==='nodes'||signal.mode==='background')&&pos.x>=c.left&&pos.x<=c.right&&pos.y>=c.top&&pos.y<=c.bottom){
   if(signal.mode==='nodes'){signal.onPick?.({x:c.x.invert(pos.x),y:c.y.invert(pos.y)})}
   else {const near=find(pos.x,pos.y,Math.max(10,settings.snapRadius)).find(a=>a.datasetId===signal.sourceDatasetId);if(near)signal.onPick?.({x:near.point.x,y:near.point.y})}
   setHover([]);return;
  }
  let handle=hit.closest('[data-handle]')?.getAttribute('data-handle');
  if(!handle&&target&&selectedTargets.has(target)){const table=p.objects.find(o=>`object:${o.id}`===target);if(table?.table&&!table.locked){const box=rectangleCorners(table),layout=layoutTable(table.table,table.style),sx=(box[2].x-box[0].x)/layout.width,sy=(box[2].y-box[0].y)/layout.height;let at=box[0].x;for(const [i,column]of table.table.columns.slice(0,-1).entries()){at+=column.size*sx;if(Math.abs(pos.x-at)<=6&&pos.y>=box[0].y&&pos.y<=box[2].y)handle=`column-${i}`}if(!handle){at=box[0].y;for(const [i,row]of table.table.rows.slice(0,-1).entries()){at+=row.size*sy;if(Math.abs(pos.y-at)<=6&&pos.x>=box[0].x&&pos.x<=box[2].x)handle=`row-${i}`}}}}

  const axis=hit.closest('[data-axis-label]')?.getAttribute('data-axis-label');if(axis==='x'||axis==='y'){onSelect([`axis:${axis}`]);return}
  if(tool==='pan')return;
  if(tool==='select'){
   if(e.altKey){target=cycleTarget(e)??target;if(target)onSelect([target]);return}
   if(!handle&&!target?.startsWith('object:')){const near=find(pos.x,pos.y,Math.max(10,settings.snapRadius));if(near.length)target=`series:${near[candidateIndex%near.length].seriesId}`}
   if(target){
    const object=p.objects.find(o=>`object:${o.id}`===target),handleMove=handle==='center'||handle==='group-move',group=object&&selectedTargets.has(target)?p.objects.filter(o=>o.visible&&selectedTargets.has(`object:${o.id}`)):[],multiple=group.length>1;
    const cellAt=hit.closest('[data-table-cell]')?.getAttribute('data-table-cell'),cellIndex=object?.table&&cellAt!=null&&!handle&&!multiple?Number(cellAt):undefined;
    if(cellIndex!==undefined&&object){const old=getTableSelection();selectTableCells(object.id,e.shiftKey&&old?.objectId===object.id?old.index:cellIndex,cellIndex);onSelect([target]);if(e.shiftKey){gesture.current={kind:'cells',cellIndex,start:pos,anchor:object.anchors[0],object,pointerId:e.pointerId,before:p};captured.current=e.currentTarget;captured.current.setPointerCapture(e.pointerId);return}}
    else {clearTableCellSelection();onSelect(e.shiftKey?(selectedTargets.has(target)?selection.filter(value=>value!==target):[...selection,target]):multiple?selection:[target])}
    if(e.shiftKey)return;
    if(object&&!object.locked&&!readOnly){const isHandle=!!handle&&!handleMove,objects=(multiple&&!isHandle?group:[object]).filter(o=>!o.locked),movingIds=new Set(objects.map(o=>o.id)),bounds=unionBounds(objects.map(o=>objectBounds(p,o,c))),others=p.objects.filter(o=>o.visible&&!movingIds.has(o.id)&&o.type!=='line').map(o=>objectBounds(p,o,c)),frame=sheetFrame(p,size.width,size.height);
     gesture.current={kind:isHandle?'handle':'move',objects,start:pos,anchor:anchorAt(pos,true),object,cellIndex,alignment:prepareAlignment(bounds,others,{x:frame.x+frame.width/2,y:frame.y+frame.height/2}),handle:handle??undefined,fixed:object.type==='rectangle'&&handle?.startsWith('corner-')?fixedCorner(object,Number(handle.slice(7))):undefined,tableFixed:object.type==='table'&&handle?.startsWith('corner-')?rectangleCorners(object)[(Number(handle.slice(7))+2)%4]:undefined,pointerId:e.pointerId,before:p};captured.current=e.currentTarget;captured.current.setPointerCapture(e.pointerId)}
   }else{clearTableCellSelection();gesture.current={kind:'marquee',start:pos,anchor:anchorAt(pos,true),pointerId:e.pointerId,before:p,selectionBefore:selection,additive:e.shiftKey};if(!e.shiftKey)onSelect([]);captured.current=e.currentTarget;captured.current.setPointerCapture(e.pointerId)}return;
  }
  if(tool==='zoom'||tool==='zoom-out'){const out=(tool==='zoom-out')!==e.shiftKey,next=zoomView(p.viewport,{x:c.x.invert(pos.x),y:c.y.invert(pos.y)},out?1.5:1/1.5);if(next)onNavigate(next);return}
  if(readOnly)return;
  const inside=pos.x>=c.left&&pos.x<=c.right&&pos.y>=c.top&&pos.y<=c.bottom;
  if(!inside&&tool!=='text'&&tool!=='table'&&p.extensions.documentMode!=='sheet')return;
  const a=p.extensions.documentMode==='sheet'?anchorAt(pos,true):!inside?{mode:'page' as const,pageX:Math.max(0,Math.min(1,pos.x/size.width)),pageY:Math.max(0,Math.min(1,pos.y/size.height))}:anchorAt(pos,e.altKey);
  if(tool==='text'){setTextDraft({anchor:a,position:pos,value:''});return}
  const o=tool==='table'?{...tableObject([{mode:'page',pageX:Math.max(0,Math.min(1,pos.x/size.width)),pageY:Math.max(0,Math.min(1,pos.y/size.height))},{mode:'page',pageX:Math.max(0,Math.min(1,pos.x/size.width)),pageY:Math.max(0,Math.min(1,pos.y/size.height))}],structuredClone(tableDraft??makeDiagramTable())),name:t('diagramTable')}:{...makeObject(tool,[a,...(tool==='marker'?[]:[a])]),name:t(tool)};if(tool==='line')o.anchors=[a];
  if(p.extensions.documentMode==='sheet'&&o.type==='table')o.anchors=[anchorAt(pos,true)];
  gesture.current={kind:'draw',start:pos,anchor:a,object:o,pointerId:e.pointerId,before:p};updateDraft(o);captured.current=e.currentTarget;captured.current.setPointerCapture(e.pointerId);
 };
 const pointerMove=(e:PointerInput)=>{
  const pos=pixel(e),g=gesture.current;if(!g){const near=find(pos.x,pos.y,settings.snapRadius);setHover(prev=>sameCandidates(prev,near)?prev:near);if(near[0]?.point.id!==hover[0]?.point.id)setCandidateIndex(0);return}
  const dx=pos.x-g.start.x,dy=pos.y-g.start.y;
  if(g.kind==='pan'){const start=createCoordinates(g.before,size.width,size.height),v={xMin:g.before.viewport.xMin-(start.x.invert(dx)-start.x.invert(0)),xMax:g.before.viewport.xMax-(start.x.invert(dx)-start.x.invert(0)),yMin:g.before.viewport.yMin-(start.y.invert(dy)-start.y.invert(0)),yMax:g.before.viewport.yMax-(start.y.invert(dy)-start.y.invert(0))};if(validView(v)){try{assertAxisRange(p.axes.x,v.xMin,v.xMax);assertAxisRange(p.axes.y,v.yMin,v.yMax)}catch{return}panLatest.current=v;setPanView(v)}if(!(e.buttons&5))finishPan();return}
  if(g.kind==='marquee'){const box={left:Math.min(g.start.x,pos.x),right:Math.max(g.start.x,pos.x),top:Math.min(g.start.y,pos.y),bottom:Math.max(g.start.y,pos.y)};setMarquee(box);return}
  const o=g.object!;
  if(g.kind==='cells'&&o.table){const a=anchorPixel(p,o.anchors[0],c),l=layoutTable(o.table,o.style),cell=l.cells.find(v=>pos.x>=a.x+v.x&&pos.x<=a.x+v.x+v.width&&pos.y>=a.y+v.y&&pos.y<=a.y+v.y+v.height),old=getTableSelection();if(cell)selectTableCells(o.id,old?.objectId===o.id?old.index:g.cellIndex??cell.index,cell.index);return}
  if(g.kind==='move'){
   const objects=g.objects??[o],aligned=e.altKey||!g.alignment?{dx,dy,gaps:[]}:alignObjects(g.alignment,dx,dy,6*(sheetFrame(shown,size.width,size.height).width/size.width));let mx=aligned.dx,my=aligned.dy;
   if(p.extensions.documentMode!=='sheet'){
    for(const object of objects)for(const a of object.anchors)if(a.mode==='page'){mx=Math.max(-a.pageX*size.width,Math.min((1-a.pageX)*size.width,mx));my=Math.max(-a.pageY*size.height,Math.min((1-a.pageY)*size.height,my))}
    if(objects.length===1&&o.table&&o.anchors.every(a=>a.mode==='page')){const box=rectangleCorners(o);mx=Math.max(-box[0].x,Math.min(size.width-box[2].x,mx));my=Math.max(-box[0].y,Math.min(size.height-box[2].y,my))}
   }
   setAlignmentGuide(aligned);
   const moved=objects.map(object=>({...object,anchors:object.anchors.map((a,i)=>objects.length===1&&object.type==='callout'&&i===0?a:moveAnchor(a,mx,my))}));
   if(moved.length>1){groupLatest.current=moved;setGroupDraft(moved)}else updateDraft(moved[0]);return;
  }
  if(g.kind==='handle'){
   if(o.table&&g.handle?.startsWith('edge-')){const l=layoutTable(o.table,o.style),a=anchorPixel(p,o.anchors[0],c),edge=g.handle.slice(5),w=o.geometry.widthPx??l.width,h=o.geometry.heightPx??l.height;let x=a.x,y=a.y,width=w,height=h;if(edge==='left'){const delta=Math.max(p.extensions.documentMode==='sheet'?w-600000:-a.x,Math.min(w-o.table.columns.length*16,dx));x+=delta;width-=delta}if(edge==='right')width=Math.max(o.table.columns.length*16,Math.min(600000,w+dx));if(edge==='top'){const delta=Math.max(p.extensions.documentMode==='sheet'?h-1500000:-a.y,Math.min(h-o.table.rows.length*16,dy));y+=delta;height-=delta}if(edge==='bottom')height=Math.max(o.table.rows.length*16,Math.min(1500000,h+dy));updateDraft({...o,anchors:[moveAnchor(o.anchors[0],x-a.x,y-a.y)],geometry:{widthPx:width,heightPx:height}});return}
   if(o.type==='table'&&o.table&&g.handle&&/^(column|row)-\d+$/.test(g.handle)){const [dimension,raw]=g.handle.split('-'),at=Number(raw),key=dimension==='column'?'columns':'rows',delta=dimension==='column'?dx:dy;updateDraft({...o,table:{...o.table,[key]:o.table[key].map((item,i)=>i===at?{...item,size:Math.max(16,Math.min(30000,Math.round((item.size+delta)*100)/100))}:item)}});return}
   if(o.type==='table'&&g.tableFixed&&o.table){const x=p.extensions.documentMode==='sheet'?Math.min(g.tableFixed.x,pos.x):Math.max(0,Math.min(g.tableFixed.x,pos.x)),y=p.extensions.documentMode==='sheet'?Math.min(g.tableFixed.y,pos.y):Math.max(0,Math.min(g.tableFixed.y,pos.y)),w=Math.max(o.table.columns.length*16,Math.abs(pos.x-g.tableFixed.x)),h=Math.max(o.table.rows.length*16,Math.abs(pos.y-g.tableFixed.y));updateDraft({...o,anchors:[p.extensions.documentMode!=='sheet'&&o.anchors[0].mode==='page'?{mode:'page',pageX:Math.min(1,x/size.width),pageY:Math.min(1,y/size.height)}:{mode:'data',x:c.x.invert(x),y:c.y.invert(y)}],geometry:{widthPx:Math.min(600000,w),heightPx:Math.min(1500000,h)}});return}
   if(o.type==='rectangle'&&g.fixed){updateDraft({...o,anchors:[anchorAt(pos,e.altKey),g.fixed]});return}
   if(o.type==='line'&&g.handle==='direction'){const origin=anchorPixel(p,o.anchors[0],c),end=e.shiftKey?orthogonal(origin,pos):anchorPixel(p,anchorAt(pos,e.altKey),c),vector=direction({x:c.x.invert(origin.x),y:c.y.invert(origin.y)},{x:c.x.invert(end.x),y:c.y.invert(end.y)});if(vector)updateDraft({...o,geometry:{...o.geometry,directionX:vector.x,directionY:vector.y}});return}
   const anchors=[...o.anchors],index=Number(g.handle??0),locked=e.shiftKey&&['segment','arrow'].includes(o.type);anchors[index]=anchorAt(locked?orthogonal(anchorPixel(p,anchors[index===0?1:0],c),pos):pos,locked||e.altKey);updateDraft({...o,anchors});return;
  }
  const locked=e.shiftKey&&['line','segment','arrow'].includes(o.type),origin=anchorPixel(p,g.anchor,c),endPosition=locked?orthogonal(origin,pos):pos,b=anchorAt(endPosition,locked||e.altKey);
  if(o.type==='line'){const vector=direction({x:c.x.invert(origin.x),y:c.y.invert(origin.y)},{x:c.x.invert(endPosition.x),y:c.y.invert(endPosition.y)});if(vector)updateDraft({...o,geometry:{directionX:vector.x,directionY:vector.y}})}
  else if(o.type==='table'&&o.table){const x=p.extensions.documentMode==='sheet'?Math.min(g.start.x,pos.x):Math.max(0,Math.min(g.start.x,pos.x)),y=p.extensions.documentMode==='sheet'?Math.min(g.start.y,pos.y):Math.max(0,Math.min(g.start.y,pos.y));updateDraft({...o,anchors:[p.extensions.documentMode==='sheet'?anchorAt({x,y},true):{mode:'page',pageX:Math.min(1,x/size.width),pageY:Math.min(1,y/size.height)}],geometry:{widthPx:Math.max(o.table.columns.length*16,Math.min(600000,Math.abs(dx))),heightPx:Math.max(o.table.rows.length*16,Math.min(1500000,Math.abs(dy)))}})}
  else {let end=b;if(e.shiftKey&&o.type==='rectangle'){const d=Math.max(Math.abs(dx),Math.abs(dy));end=anchorAt({x:g.start.x+Math.sign(dx)*d,y:g.start.y+Math.sign(dy)*d},true)}updateDraft({...o,anchors:o.type==='marker'?[b]:o.type==='table'?o.anchors:[g.anchor,end]})}
 };
 pointerHandler.current=pointerMove;
 const pointerUp=(e:PointerEvent<SVGSVGElement>)=>{
  const g=gesture.current;if(!g)return;const pos=pixel(e);pointerFrames.flush({clientX:e.clientX,clientY:e.clientY,pointerId:e.pointerId,buttons:g.kind==='pan'?1:e.buttons,altKey:e.altKey,shiftKey:e.shiftKey});
  if(g.kind==='pan'){finishPan();return}if(g.kind==='cells'){clear();return}
  if(g.kind==='marquee'){if(Math.hypot(pos.x-g.start.x,pos.y-g.start.y)>=3){const box={left:Math.min(g.start.x,pos.x),right:Math.max(g.start.x,pos.x),top:Math.min(g.start.y,pos.y),bottom:Math.max(g.start.y,pos.y)},ids=p.objects.filter(o=>{if(!o.visible)return false;const b=objectBounds(p,o,c);return b.left<=box.right&&b.right>=box.left&&b.top<=box.bottom&&b.bottom>=box.top}).map(o=>`object:${o.id}`);onSelect([...new Set([...(g.additive?g.selectionBefore??[]:[]),...ids])])}clear();return}
  if(g.kind==='move'&&groupLatest.current){const moved=new Map(groupLatest.current.map(o=>[o.id,o]));if(Math.hypot(pos.x-g.start.x,pos.y-g.start.y)>=.5)onChange('MoveObjects',q=>({...q,objects:q.objects.map(o=>moved.has(o.id)?{...o,anchors:moved.get(o.id)!.anchors}:o)}));clear();return}

  if(g.kind==='move'&&(g.objects?.length??1)===1&&g.object?.table&&g.cellIndex!==undefined&&Math.hypot(pos.x-g.start.x,pos.y-g.start.y)<3){clear();beginCell(g.object,g.cellIndex);return}
  let o=draftLatest.current??g.object!;
  if(g.kind==='draw'&&o.type==='table'&&Math.hypot(pos.x-g.start.x,pos.y-g.start.y)<3){const layout=layoutTable(o.table!,o.style),x=Math.max(0,Math.min(g.start.x,size.width-layout.width)),y=Math.max(0,Math.min(g.start.y,size.height-layout.height));o={...o,anchors:[p.extensions.documentMode==='sheet'?anchorAt(g.start,true):{mode:'page',pageX:x/size.width,pageY:y/size.height}],geometry:{}}}
  if(o.type==='table'&&o.table&&o.geometry.widthPx!==undefined&&o.geometry.heightPx!==undefined)o={...o,table:scaleTable(o.table,o.geometry.widthPx,o.geometry.heightPx),geometry:{}};
  if(g.kind!=='draw'&&Math.hypot(pos.x-g.start.x,pos.y-g.start.y)<0.5){clear();return}
  if(g.kind==='draw'&&Math.hypot(pos.x-g.start.x,pos.y-g.start.y)<3&&!['marker','table'].includes(o.type)){clear();return}
  if(g.kind==='draw'&&o.type==='callout'){setTextDraft({anchor:o.anchors[1],position:pos,object:o,value:''});clear();return}
  if(g.kind==='handle'&&o.table&&g.object?.table&&g.handle&&/^(column|row)-\d+$/.test(g.handle)){const [dim,raw]=g.handle.split('-'),key=dim==='column'?'columns':'rows',at=Number(raw),before=g.object.table[key][at],delta=o.table[key][at].size-before.size;onChange('EditObject',q=>({...q,objects:q.objects.map(current=>current.id===o.id&&current.table?{...current,table:{...current.table,[key]:current.table[key].map(item=>item.id===before.id?{...item,size:Math.max(16,Math.min(30000,Math.round((item.size+delta)*100)/100))}:item)}}:current)}));onSelect([`object:${o.id}`]);clear();return}
  onChange(g.kind==='draw'?'AddObject':'MoveObject',q=>({...q,objects:g.kind==='draw'?[...q.objects,{...o,zIndex:q.objects.length+1}]:q.objects.map(a=>a.id===o.id?{...a,anchors:o.anchors,geometry:o.geometry,...(o.table&&g.kind==='handle'&&a.table?{table:{...a.table,rows:o.table.rows,columns:o.table.columns}}:{})}:a)}));onSelect([`object:${o.id}`]);if(!settings.repeatTool)setTool('select');clear();
 };
 const beginCell=(o:DrawObject,index:number)=>{pendingCellEnter.current=null;const cell=o.table?.cells[index];if(!cell)return;selectTableCells(o.id,index);setTextDraft({anchor:o.anchors[0],position:anchorPixel(p,o.anchors[0],c),value:cell.text.map(p=>p.text).join(''),object:o,existingId:o.id,cellIndex:index,session:++cellSession.current})};
 const commitCell=(parts:TextPart[],next?:number,enter=false)=>{if(!textDraft?.object||textDraft.cellIndex===undefined)return;const object=textDraft.object,index=textDraft.cellIndex;if(enter)pendingCellEnter.current={objectId:object.id,index};onChange('EditObject',q=>({...q,objects:q.objects.map(o=>o.id===object.id&&o.table?{...o,table:growTableContent({...o.table,cells:o.table.cells.map((cell,i)=>i===index?{...cell,text:parts}:cell)},o.style)}:o)}));setTextDraft(null);if(next!==undefined){const at=Math.max(0,Math.min(object.table!.cells.length-1,index+next));requestAnimationFrame(()=>beginCell(object,at))}};
 const selectedTable=()=>{const s=getTableSelection();return s&&selectedTargets.has(`object:${s.objectId}`)?p.objects.find(o=>o.id===s.objectId&&o.table):undefined};
 const pasteCells=(objectId:string,index:number,plain:string,rich:string,expand=false)=>{try{const source=p.objects.find(o=>o.id===objectId);if(!source?.table)return;const table=growTableContent(pasteTableCells(source.table,index,plain,rich,expand),source.style);onChange('EditObject',q=>({...q,objects:q.objects.map(o=>o.id===objectId&&o.table?{...o,table}:o)}));setTextDraft(null);setTablePasteError('')}catch(error){if(String(error).includes('TABLE_PASTE_EXPAND'))setTablePaste({objectId,index,plain,rich});else setTablePasteError(t('tableInvalid'))}};
 cellClipboard.current={copy:e=>{if(e.target instanceof HTMLElement&&e.target.closest('input,textarea,select,[contenteditable]'))return;const o=selectedTable(),s=getTableSelection();if(!o?.table||!s||readOnly)return;const copy=copyTableCells(o.table,s.index,s.end);e.preventDefault();e.stopImmediatePropagation();e.clipboardData?.setData('text/plain',copy.plain);e.clipboardData?.setData(TABLE_CELL_MIME,copy.rich)},paste:e=>{if(e.target instanceof HTMLElement&&e.target.closest('input,textarea,select,[contenteditable]'))return;const o=selectedTable(),s=getTableSelection(),plain=e.clipboardData?.getData('text/plain')??'',rich=e.clipboardData?.getData(TABLE_CELL_MIME)??'';if(!o?.table||!s||readOnly||plain.includes('APIO_DIAGRAM_OBJECTS'))return;e.preventDefault();e.stopImmediatePropagation();pasteCells(o.id,s.index,plain,rich)}};
 tableKeyboard.current=e=>{if(e.target instanceof Element&&e.target.closest('[role=dialog],[role=alertdialog],[role=menu]'))return;const typing=e.target instanceof HTMLElement&&!!e.target.closest('input,textarea,select,[contenteditable]');if(!e.defaultPrevented&&!typing&&['Delete','Backspace'].includes(e.key)&&!readOnly&&!previewing){const o=selectedTable(),s=getTableSelection();if(o?.table&&s){e.preventDefault();e.stopImmediatePropagation();if(o.locked)return;const n=o.table.columns.length,r0=Math.min(Math.floor(s.index/n),Math.floor(s.end/n)),r1=Math.max(Math.floor(s.index/n),Math.floor(s.end/n)),c0=Math.min(s.index%n,s.end%n),c1=Math.max(s.index%n,s.end%n);onChange('ClearTableCells',q=>({...q,objects:q.objects.map(object=>object.id===o.id&&object.table?{...object,table:{...object.table,cells:object.table.cells.map((cell,i)=>Math.floor(i/n)>=r0&&Math.floor(i/n)<=r1&&i%n>=c0&&i%n<=c1&&cell.text.length?{...cell,text:[]}:cell)}}:object)}));return}}if(!e.defaultPrevented&&!typing&&(e.ctrlKey||e.metaKey)&&e.code==='KeyC'&&selectedTable()){e.stopImmediatePropagation();return}if(!e.defaultPrevented&&!typing&&(e.ctrlKey||e.metaKey)&&e.code==='KeyA'){const object=p.objects.find(o=>o.table&&selectedTargets.has(`object:${o.id}`));if(object?.table){e.preventDefault();e.stopImmediatePropagation();selectTableCells(object.id,0,object.table.cells.length-1);return}}if(e.defaultPrevented||e.isComposing||e.key!=='Enter'||e.ctrlKey||e.metaKey||e.altKey||textDraft||readOnly||previewing||tool!=='select'||e.target instanceof HTMLElement&&e.target.closest('input,textarea,button,select,[contenteditable]'))return;const key=selection.length===1?selection[0]:null,object=p.objects.find(o=>`object:${o.id}`===key);if(!object?.table||object.locked)return;const s=getTableSelection(),pending=pendingCellEnter.current,index=pending?.objectId===object.id?Math.min(object.table.cells.length-1,pending.index+object.table.columns.length):s?.objectId===object.id?s.index:0;e.preventDefault();beginCell(object,index)};
 const editingCell=textDraft?.object?.table&&textDraft.cellIndex!==undefined?layoutTable(textDraft.object.table,textDraft.object.style).cells.find(cell=>cell.index===textDraft.cellIndex):null;
 const committedTextDraft=useRef<typeof textDraft>(null);
 const finishText=()=>{if(!textDraft||committedTextDraft.current===textDraft)return;committedTextDraft.current=textDraft;const value=textDraft.value;if(textDraft.object?.table&&textDraft.cellIndex!==undefined){const object=textDraft.object,index=textDraft.cellIndex;onChange('EditObject',q=>({...q,objects:q.objects.map(o=>o.id===object.id&&o.table?{...o,table:{...o.table,cells:o.table.cells.map((cell,i)=>i===index?{...cell,text:replaceText(cell.text,value)}:cell)}}:o)}));setTextDraft(null);return}if(value.trim()){const o={...(textDraft.object??{...makeObject('text',[textDraft.anchor]),name:t('text')})};o.text=replaceText(o.text,value);onChange(textDraft.existingId?'EditObject':'AddObject',q=>({...q,objects:textDraft.existingId?q.objects.map(a=>a.id===textDraft.existingId?o:a):[...q.objects,{...o,zIndex:q.objects.length+1}]}));onSelect([]);if(!settings.repeatTool)setTool('select')}setTextDraft(null)};
 const finishAxis=()=>{if(!axisDraft||readOnly)return;const{axis,value}=axisDraft;if(value!==p.axes[axis].label)onChange('SetAxis',q=>({...q,axes:{...q.axes,[axis]:{...q.axes[axis],label:value}}}));setAxisDraft(null)};
 // Save can dispatch twice (workspace and single graph). Flush a given draft only once.
 useEffect(()=>{
  if(readOnly||(!axisDraft&&(!textDraft||textDraft.cellIndex!==undefined)))return;
  let flushed=false;
  const commit=()=>{if(flushed)return;flushed=true;if(axisDraft)finishAxis();else finishText()};
  window.addEventListener('apio:commit-editor',commit);
  return()=>window.removeEventListener('apio:commit-editor',commit);
 });

 const doubleClick=(e:MouseEvent<SVGSVGElement>)=>{
  if(textDraft?.cellIndex!==undefined){if(textDraft.object)onObjectProperties?.(textDraft.object.id);return;}
  const hit=document.elementFromPoint(e.clientX,e.clientY)??e.target as Element;
  const axis=hit.closest('[data-axis-label]')?.getAttribute('data-axis-label');
  if(axis==='x'||axis==='y'){if(readOnly)return;clear();setTextDraft(null);setAxisDraft({axis,position:pixel(e),value:p.axes[axis].label});onSelect(['axis:'+axis]);return}
  const target=hit.closest('[data-target]')?.getAttribute('data-target');if(target)onSelect([target]);
  const o=p.objects.find(a=>'object:'+a.id===target);if(o)onObjectProperties?.(o.id);const cellIndex=hit.closest('[data-table-cell]')?.getAttribute('data-table-cell');if(!readOnly&&o?.table&&!o.locked&&cellIndex!==null&&cellIndex!==undefined){const index=Number(cellIndex),cell=o.table.cells[index];if(cell){clear();beginCell(o,index)}return}if(!onObjectProperties&&!readOnly&&o&&!o.locked&&['text','callout'].includes(o.type))setTextDraft({anchor:o.anchors[o.type==='callout'?1:0],position:anchorPixel(p,o.anchors[o.type==='callout'?1:0],c),value:o.text.map(a=>a.text).join(''),object:o,existingId:o.id});
 };
 const selectionHandles=(original:DrawObject)=>{
  const o=groupDraftMap?.get(original.id)??(draft?.id===original.id?draft:original);
  const handle=(key:string|number,pt:XY,cursor='crosshair')=><rect key={key} data-handle={key} x={pt.x-4} y={pt.y-4} width={8} height={8} cursor={readOnly||o.locked?'default':cursor}/>;
  let handles;
  if(o.type==='text'){const a=anchorPixel(p,o.anchors[0],c),b=layoutText(o).bounds;return <g key={o.id} data-target={'object:'+o.id} data-selected-object={o.id} transform={`translate(${a.x} ${a.y}) rotate(${textRotation(p,o.id)})`} fill="none" stroke="#476E98"><rect x={b.x-4} y={b.y-4} width={b.width+8} height={b.height+8} strokeDasharray="3 3" pointerEvents="none"/><circle data-handle="center" cx={b.x-12} cy={b.y+b.height/2} r={4} fill="white" cursor="move"/></g>}
  if(['rectangle','table'].includes(o.type)){const corners=rectangleCorners(o);handles=<>{o.type==='table'&&<><TableCellSelection object={o} x={corners[0].x} y={corners[0].y}/><TableDividers object={o} x={corners[0].x} y={corners[0].y}/></>}{corners.map((pt,index)=>handle('corner-'+index,pt,index%2?'nesw-resize':'nwse-resize'))}{handle('center',{x:(corners[0].x+corners[2].x)/2,y:(corners[0].y+corners[2].y)/2},'move')}</>}
  else if(o.type==='line'){const start=anchorPixel(p,o.anchors[0],c),end=lineHandle(o);handles=<><line x1={start.x} y1={start.y} x2={end.x} y2={end.y} strokeDasharray="3 3" pointerEvents="none"/>{handle(0,start,'move')}{handle('direction',end)}</>}
  else handles=o.anchors.map((a,index)=>handle(index,anchorPixel(p,a,c)));
  return <g key={o.id} data-target={'object:'+o.id} data-selected-object={o.id} fill="#FFFFFF" stroke="#476E98" strokeWidth="1.4">{handles}</g>;
 };
 const sceneProject=useMemo(()=>groupDraftMap?{...shown,objects:shown.objects.map(o=>groupDraftMap.get(o.id)??o)}:draft?{...shown,objects:shown.objects.some(o=>o.id===draft.id)?shown.objects.map(o=>o.id===draft.id?draft:o):shown.objects}:shown,[shown,draft,groupDraftMap]);
 const fixedTables=useMemo(()=>sceneProject.objects.filter(isFixedTable),[sceneProject.objects]);
 // This layer depends on document geometry, not on transient axis navigation.
 const tableProject=useMemo(()=>({...p,viewport:shown.viewport,objects:fixedTables}),[fixedTables,p.page,p.extensions.documentMode==='sheet'?shown.viewport:null]);
 const plotProject=useMemo(()=>fixedTables.length?{...sceneProject,objects:sceneProject.objects.filter(o=>!isFixedTable(o))}:sceneProject,[sceneProject,fixedTables]);
 const layerEvents=useRef<TableLayerEvents>({down:pointerDown,move:e=>pointerFrames.push(e),up:pointerUp,double:doubleClick,cancel:clear});layerEvents.current={down:pointerDown,move:e=>pointerFrames.push(e),up:pointerUp,double:doubleClick,cancel:clear};
 const candidate=hover[candidateIndex%Math.max(1,hover.length)],candidateDataset=candidate?p.datasets.find(d=>d.id===candidate.datasetId):undefined,candidateSeries=candidate?p.series.find(s=>s.id===candidate.seriesId):undefined,sourceXError=candidate&&candidateDataset?pointUncertainty(candidateDataset,candidate.point,'x',candidateSeries):undefined,sourceYError=candidate&&candidateDataset?pointUncertainty(candidateDataset,candidate.point,'y',candidateSeries):undefined;
 const tooltipPoint=candidate?.horizontal?{x:candidate.point.y,y:candidate.point.x}:candidate?.point,dxError=candidate?.horizontal?sourceYError:sourceXError,dyError=candidate?.horizontal?sourceXError:sourceYError;
 const camera=sheetFrame(shown,size.width,size.height),zoom=size.width/camera.width,toScreen=(pos:XY)=>({x:(pos.x-camera.x)*zoom,y:(pos.y-camera.y)*size.height/camera.height});const textPosition=textDraft?toScreen(textDraft.position):{x:0,y:0};
 return <div className={`chart-host tool-${tool}`} ref={host} inert={previewing}>
  <svg ref={svg} data-canvas-themed={sceneProject.extensions.canvasTheme!=='source'&&sceneProject.page.background.toUpperCase()==='#FFFFFF'||undefined} role="img" aria-label="APIO GRAPH" data-testid="chart" data-raw-point-count={p.datasets.filter(d=>d.role==='raw').reduce((n,d)=>n+d.points.length,0)} width="100%" height="100%" viewBox={canvasViewBox(shown,size.width,size.height)} onPointerDown={pointerDown} onPointerMove={e=>pointerFrames.push({clientX:e.clientX,clientY:e.clientY,pointerId:e.pointerId,buttons:e.buttons,altKey:e.altKey,shiftKey:e.shiftKey})} onPointerUp={pointerUp} onPointerCancel={clear} onLostPointerCapture={()=>{if(gesture.current)clear()}} onPointerLeave={()=>{if(!gesture.current)pointerFrames.cancel();setHover(prev=>prev.length?[]:prev)}} onMouseDown={e=>{if(e.button===1)e.preventDefault()}} onAuxClick={e=>{if(e.button===1)e.preventDefault()}} onDoubleClick={doubleClick}>
   <ChartScene clipId={clipId} includeAxes={!objectLayer&&p.extensions.documentMode!=='sheet'} includeSeries={!objectLayer} includeLegend={!objectLayer&&p.extensions.documentMode!=='sheet'} transparent={transparent} p={plotProject} {...size} screen panning={gesture.current?.kind==='pan'}/>
   {signalInteraction&&!previewing&&<SignalDraftLayer clipId={clipId} store={signalInteraction} p={shown} c={c} enabled={!readOnly&&tool==='select'&&!space} t={t}/>}
   {draft&&!isFixedTable(draft)&&gesture.current?.kind==='draw'&&<g opacity={0.7} pointerEvents="none"><ObjectGeometry p={p} o={draft} c={c}/></g>}
   {tool==='select'&&!previewing&&p.objects.filter(o=>!isFixedTable(o)&&o.visible&&selectedTargets.has(`object:${o.id}`)).map(selectionHandles)}
   {marquee&&<rect data-selection-marquee className="object-selection-marquee" x={marquee.left} y={marquee.top} width={marquee.right-marquee.left} height={marquee.bottom-marquee.top}/>}
   {candidate&&<circle cx={candidate.px} cy={candidate.py} r={6} fill="none" stroke="#476E98" strokeWidth="1.5" pointerEvents="none"/>}
  </svg>
  {!!fixedTables.length&&<FixedTableLayer project={tableProject} {...size} selection={selection} editable={tool==='select'&&!previewing} events={layerEvents}/>}
  {(alignmentGuide.x!==undefined||alignmentGuide.y!==undefined||alignmentGuide.gaps.length>0)&&<svg className="table-alignment-guides" viewBox={canvasViewBox(shown,size.width,size.height)} aria-hidden="true">{alignmentGuide.x!==undefined&&<line data-alignment-guide="x" x1={alignmentGuide.x} x2={alignmentGuide.x} y1={camera.y} y2={camera.y+camera.height}/ >}{alignmentGuide.y!==undefined&&<line data-alignment-guide="y" y1={alignmentGuide.y} y2={alignmentGuide.y} x1={camera.x} x2={camera.x+camera.width}/ >}{alignmentGuide.gaps.map((g,i)=><g key={i} data-spacing-guide={g.axis} className="object-spacing-guides">{g.axis==='x'?<><line x1={g.from} x2={g.to} y1={g.cross} y2={g.cross}/><path d={`M${g.from} ${g.cross-4}v8M${g.to} ${g.cross-4}v8`}/><text className="object-spacing-label" textAnchor="middle" x={(g.from+g.to)/2} y={g.cross-6}>{Number(g.distance.toFixed(1))}</text></>:<><line x1={g.cross} x2={g.cross} y1={g.from} y2={g.to}/><path d={`M${g.cross-4} ${g.from}h8M${g.cross-4} ${g.to}h8`}/><text className="object-spacing-label" x={g.cross+6} y={(g.from+g.to)/2}>{Number(g.distance.toFixed(1))}</text></>}</g>)}</svg>}
  {p.extensions.documentMode!=='sheet'&&!p.series.length&&!p.objects.length&&tool==='select'&&<div className="empty-state"><h1>{t('emptyTitle')}</h1><p>{t('emptyHint')}</p><div className="row"><button className="primary" onClick={onImport}>{t('import')}</button><button onClick={onManual}>{t('manual')}</button></div></div>}
  {textDraft&&textDraft.cellIndex===undefined&&<div className="inline-text" style={{left:Math.max(4,Math.min(size.width-240,textPosition.x)),top:Math.max(4,Math.min(size.height-150,textPosition.y))}}><textarea autoFocus aria-label={t('content')} placeholder={t('newText')} value={textDraft.value} onChange={e=>setTextDraft({...textDraft,value:e.target.value})} onKeyDown={e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.nativeEvent.isComposing){e.preventDefault();finishText()}if(e.key==='Escape')setTextDraft(null)}}/><div className="row"><button className="primary" onClick={finishText}>{t('apply')}</button><button onClick={()=>setTextDraft(null)}>{t('cancel')}</button></div></div>}
  {editingCell&&textDraft?.object?.table&&<TableCellEditor key={`${textDraft.object.id}:${textDraft.cellIndex}:${textDraft.session}`} parts={textDraft.object.table.cells[textDraft.cellIndex!].text} t={t} propertiesOpen={objectPropertiesId===textDraft.object.id} onProperties={()=>onObjectProperties?.(textDraft.object!.id)} onCommit={(parts,enter)=>commitCell(parts,undefined,enter)} onCancel={()=>setTextDraft(null)} onNext={(parts,dir)=>commitCell(parts,dir)} onPasteCells={(plain,rich)=>pasteCells(textDraft.object!.id,textDraft.cellIndex!,plain,rich)} style={{left:toScreen({x:textDraft.position.x+editingCell.x,y:textDraft.position.y+editingCell.y}).x,top:toScreen({x:textDraft.position.x+editingCell.x,y:textDraft.position.y+editingCell.y}).y,width:editingCell.width*zoom,height:editingCell.height*zoom,padding:textDraft.object.table.padding*zoom,fontSize:(textDraft.object.table.cells[textDraft.cellIndex!].fontSizePt??textDraft.object.style.fontSizePt)*4/3*zoom,color:editingCell.color,textAlign:textDraft.object.table.cells[textDraft.cellIndex!].align}}/>}
  {tablePaste&&<div className="diagram-table-prompt table-paste-prompt" role="alertdialog"><p>{t('tableExpand')}</p><button onClick={()=>{const pending=tablePaste;setTablePaste(null);pasteCells(pending.objectId,pending.index,pending.plain,pending.rich,true)}}>{t('apply')}</button><button onClick={()=>setTablePaste(null)}>{t('cancel')}</button></div>}{tablePasteError&&<div className="diagram-table-prompt table-paste-prompt" role="alert">{tablePasteError}<button onClick={()=>setTablePasteError('')}>{t('close')}</button></div>}
  {axisDraft&&<div className="inline-text inline-axis" style={{left:Math.max(4,Math.min(size.width-244,axisDraft.position.x-120)),top:Math.max(4,Math.min(size.height-60,axisDraft.position.y-18))}}><input autoFocus data-symbol-target="axis-label" aria-label={t('label')+' '+axisDraft.axis.toUpperCase()} value={axisDraft.value} onFocus={e=>e.target.select()} onChange={e=>setAxisDraft({...axisDraft,value:e.target.value})} onKeyDown={e=>{e.stopPropagation();if(e.key==='Enter'){e.preventDefault();finishAxis()}if(e.key==='Escape'){e.preventDefault();setAxisDraft(null)}}}/><AxisCopyButton axis={axisDraft.axis} source={axisLabelSource} t={t} disabled={readOnly} onApply={label=>{onChange('SetAxis',q=>({...q,axes:{...q.axes,[axisDraft.axis]:{...q.axes[axisDraft.axis],label}}}));setAxisDraft(null)}}/></div>}
  {candidate&&tooltipPoint&&!gesture.current&&<div role="tooltip" className="point-tooltip" style={{left:Math.max(4,Math.min(size.width-224,candidate.px+15)),maxWidth:Math.min(220,size.width-8),top:Math.max(6,candidate.py-68)}}><strong>{candidate.name}</strong><div>X {tooltipPoint.x} · Y {tooltipPoint.y}</div>{(dxError!==undefined||dyError!==undefined)&&<><div>ΔX {dxError??'—'} · ΔY {dyError??'—'}</div>{dxError!==undefined&&<div>X [{tooltipPoint.x-dxError}; {tooltipPoint.x+dxError}]</div>}{dyError!==undefined&&<div>Y [{tooltipPoint.y-dyError}; {tooltipPoint.y+dyError}]</div>}</>}<small>{t('row')} {candidate.row}{hover.length>1?` · ${candidateIndex+1}/${hover.length} · Tab`:''}</small></div>}
 </div>
}
