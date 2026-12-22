import {Modal} from './ui/Modal';
import {UiPreferencesProvider} from './ui/UiPreferences';
import {schemaAtLeast} from '../domain/model';
import {DecisionDialog} from './DecisionDialog';
import {copyDiagramObjects,pasteDiagramObjects,appendDiagramObjects} from '../domain/diagramClipboard';
import {CreateTableDialog} from '../features/inspector/CreateTableDialog';
import type {DiagramTable} from '../domain/diagramTable';
import {useCallback,useEffect,useLayoutEffect,useMemo,useRef,useState} from 'react';
import {FolderOpen,Upload,Table2,Save,Download,Settings2,Undo2,Redo2,Scan,History as HistoryIcon,ChevronDown,Plus,TriangleAlert,Sigma,ListTree} from 'lucide-react';
import {WindowControls,macDesktop} from './WindowControls';
import {DocumentTabs} from './DocumentTabs';
import {SymbolPalette} from '../features/inspector/SymbolPalette';
import {setWindowLayout} from '../platform/window';
import {HistoryPanel} from '../features/history/HistoryPanel';
import {id,createProject,type ProjectDocument,type CalculationKind} from '../domain/model';
import {type Transform} from '../domain/commands';
import {Workspace,graphDisplayNames,graphName,graphFilename,graphCopyFilename,tabDirty,type GraphTab} from '../domain/workspace';
import {SeriesPanel} from '../features/inspector/SeriesPanel';
import {ObjectPanel} from '../features/inspector/ObjectPanel';
import {deserialize,validateProject,validateEdit} from '../domain/project';
import {serializeAsync,serializeBytesAsync,retainSerializationCache} from '../platform/serialization';
import {createCoordinates,textRotation} from '../domain/geometry';
import {editViewport} from '../domain/editViewport';
import {fitContent,fitContentResult} from '../domain/fitContent';
import {translate,addTranslations} from './i18n';
import {errorMessage} from './errors';
import {loadSettings,saveSettings,type Settings} from '../features/settings/store';
import {applyCreationPreferences,applyGraphPreferences,rememberAppliedPreferences,consumePreferenceNotice} from '../features/settings/toolPreferences';
import {SettingsPanel} from '../features/settings/SettingsPanel';
import {PageCanvas} from '../features/chart/PageCanvas';
import {syncArea,plotAreas,areaProject} from '../domain/plotAreas';
import {ToolBar,toolKeys,shortcutLetter,type Tool} from '../features/tools/ToolBar';
import {ImportPanel} from '../features/import/ImportPanel';
import {EncodingPanel} from '../features/import/EncodingPanel';
import {appendOrigin} from '../features/origin/append';
import {OriginDocumentView} from '../features/origin/OriginDocumentView';
import {openOrigin,saveOrigin,releaseOrigin,releaseOriginReference,originTab,writeOriginRecovery,readOriginRecovery,clearOriginRecovery} from '../features/origin/platform';
import {decodeText} from '../features/import/parser';
import {DataTable} from '../features/table/DataTable';
import {Inspector} from '../features/inspector/Inspector';
import {ExportPanel} from '../features/export/ExportPanel';
import {AnalysisPanel} from '../features/analysis/AnalysisPanel';
import {SignalInteractionStore} from '../features/analysis/signalInteraction';
import {DataResultsPanel,createDataPanelState,type DataPanelState} from '../features/analysis/DataResultsPanel';
import {invalidateDataEdit} from '../domain/dependencies';
import {openFile,saveProject,readRecovery,writeRecovery,clearRecovery,initialFile,isDesktop,onDroppedFile,browserDroppedFile,type DroppedFile,type OpenedFile} from '../platform/files';
import {workspaceKind} from '../features/workspace/archive';
import {captureWorkspace,workspaceBytes,prepareWorkspace,disposeWorkspaceTabs} from '../features/workspace/session';
import {readWorkspaceRecovery,restoreWorkspaceRecovery,writeWorkspaceRecovery,clearWorkspaceRecovery} from '../features/workspace/recovery';
import {readWorkspaceFile,saveWorkspaceFile} from '../platform/files';
import {buildDroppedGraphs,isBatchText} from '../features/import/batchDrop';
addTranslations({manual:['Вручную','Manual'],MoveObjects:['Переместить объекты','Move objects'],ClearTableCells:['Очистить ячейки','Clear cell contents'],AddObject:['Создать объект','Add object'],MoveObject:['Переместить объект','Move object'],EditObject:['Изменить объект','Edit object'],RemoveObject:['Удалить объект','Remove object'],SetAxis:['Изменить ось','Change axis'],SetSeriesStyle:['Оформить серию','Style series'],ImportBatch:['Импорт данных','Import data'],EditPoint:['Изменить точку','Edit point'],pan:['Перемещение','Pan'],zoom:['Увеличить масштаб','Zoom in'],markers:['Исходные маркеры','Source markers'],CopyObject:['Дублировать объект','Duplicate object'],RemoveSeries:['Удалить серию','Remove series'],PageSize:['Размер страницы','Page size'],PagePadding:['Поля страницы','Page padding'],PageBackground:['Фон страницы','Page background'],ProjectTitle:['Название проекта','Project title'],Legend:['Легенда','Legend']});
addTranslations({blankSheet:['Пустой лист','Blank sheet'],welcome:['Научные графики из ваших данных','Scientific charts from your data'],openProject:['Открыть проект','Open project'],newHint:['Откройте TXT, CSV, TSV, вставьте таблицу или введите точки вручную.','Open TXT, CSV, TSV, paste a table or enter points manually.'],openData:['Открыть файл данных','Open data file'],pasteTable:['Вставить таблицу','Paste a table'],seriesProperties:['Свойства графика','Graph properties'],hiddenSeries:['скрыта','hidden'],back:['Назад','Back']});
addTranslations({fitTickLimit:['F9: заданный шаг делений не допускает такой диапазон. Увеличьте шаг или выберите автоматические деления оси.','F9: the explicit tick step cannot support this range. Increase the step or choose automatic axis ticks.'],saveOptions:['Варианты сохранения','Save options'],graph:['График','Graph'],openGraphs:['Открытые графики','Open graphs'],closeGraph:['Закрыть график','Close graph'],unsavedChanges:['Есть несохранённые изменения','Unsaved changes']});
addTranslations({closeGraphSaveAllPrompt:['Сохранить все открытые графики перед закрытием «{name}»?','Save all open graphs before closing “{name}”?'],closeGraphSaveAll:['Сохранить все и закрыть','Save all and close'],closeGraphDiscard:['Закрыть без сохранения','Close without saving']});
addTranslations({workspaceOpen:['Открыть все графики из файла? Текущие можно заменить или добавить к ним новые.','Open all graphs from this file? Replace the current workspace or append these graphs.'],workspaceReplace:['Заменить рабочее пространство','Replace workspace'],workspaceAppend:['Добавить графики','Append graphs'],saveCurrentGraph:['Сохранить текущий график отдельно','Save current graph separately'],workspaceTitle:['Все графики','All graphs'],workspaceChanged:['Состав вкладок изменен. Сохранить все графики?','The set of tabs has changed. Save all graphs?'],workspaceNoData:['Нет графиков для сохранения','There are no graphs to save']});
addTranslations({
 batchPrompt:['Файлов: {n}. Куда построить графики? X и Y берутся из первых двух столбцов.','{n} files. Where should APIO plot them? X and Y come from the first two columns.'],
 batchOverlay:['Один график','One graph'],batchTabs:['Отдельные вкладки','Separate tabs'],batchTitle:['Импортированные кривые','Imported curves'],
 batchDropBusy:['Новые файлы не добавлены. Перетащи их снова после закрытия этого окна.','The new files were not added. Drop them again after closing this dialog.'],
 batchReading:['Читаем файлы','Reading files'],batchDone:['Импортировано файлов: {n}','Imported files: {n}'],
 batchNone:['Ни один файл не импортирован.','No files were imported.'],
 batchSkipped:['Не импортированы (можно открыть по одному):','Not imported (you can open these individually):'],
 batchErrorCell:[' (строка {n}, столбец {col})',' (line {n}, column {col})'],
 batchErrorLine:[' (строка {n})',' (line {n})'],
 'import.batchEncoding':['Не удалось определить кодировку текста. Открой этот файл отдельно, чтобы выбрать кодировку.','Text encoding could not be detected. Open this file separately to choose its encoding.'],
 'import.batchNoRows':['Нет строк с данными','No data rows found'],
 batchXY:['Не удалось прочитать все строки X/Y','Could not read all X/Y rows'],
 batchTabLimit:['В проекте может быть не больше 100 вкладок. Выбери один график или освободи вкладки.','A workspace can hold up to 100 tabs. Choose one graph or close some tabs.'],
 batchUnsupported:['Ни один файл не импортирован. Повтори перенос без неподдерживаемых файлов, таких как {file}.','No files were imported. Try again without unsupported files such as {file}.'],
 batchMixed:['Таблицы и проекты нужно переносить отдельно.','Drop data files and projects separately.'],
});
type PanelName='objects'|'series'|'data-results'|'none'|'import'|'table'|'analysis'|'export'|'settings'|'history';
interface Decision {message:string;feedback?:string;buttons:{key:string;text:string}[];resolve:(s:string)=>void}
export function App(){
 const workspace=useRef(new Workspace()),recoveryQueue=useRef(Promise.resolve()),startupRecoveryPending=useRef(true),startupGate=useRef(Promise.resolve());const [,refresh]=useState(0);const render=()=>refresh(n=>n+1);
 const active=workspace.current.active,history=active.history,readOnly=active.readOnly;

 const tabVisit=useRef({active:active.id,previous:''});if(tabVisit.current.active!==active.id){tabVisit.current.previous=tabVisit.current.active;tabVisit.current.active=active.id}
 const previousGraph=workspace.current.tabs.find(tab=>tab.id===tabVisit.current.previous&&!tab.origin)??[...workspace.current.tabs].reverse().find(tab=>tab.id!==active.id&&!tab.origin&&!tab.placeholder);
 const axisLabelSource=previousGraph?{name:graphName(previousGraph,'Graph'),read:async(axis:'x'|'y')=>{await workspace.current.materialize(previousGraph);return previousGraph.history.current.axes[axis].label}}:undefined;
 const [settings,setSettingsState]=useState(loadSettings),[panel,setPanel]=useState<PanelName>('none'),[selection,setSelection]=useState<string[]>([]),[tool,setTool]=useState<Tool>('select'),[sourceText,setSourceText]=useState(''),[sourceName,setSourceName]=useState(''),[notice,setNotice]=useState(''),[error,setError]=useState(''),[saveMenu,setSaveMenu]=useState(false),[decision,setDecision]=useState<Decision|null>(null);
 const graphPropertiesButton=useRef<HTMLButtonElement>(null);
 const toolbarPanelOpener=useRef<{kind:'series'|'export';button:HTMLButtonElement;keyboard:boolean;tabId:string}|null>(null);
 const focusToolbarPanel=(kind:'series'|'export')=>{
  const section=document.querySelector<HTMLElement>(kind==='series'?'#graph-editor-panel > .graph-properties':'#graph-editor-panel > .export-panel');
  (section?.querySelector<HTMLElement>('select:not(:disabled)')??section?.querySelector<HTMLElement>('button:not(:disabled)'))?.focus();
 };
 useLayoutEffect(()=>{
  const opener=toolbarPanelOpener.current;
  if(!opener)return;
  if(opener.kind!==panel||opener.tabId!==active.id){toolbarPanelOpener.current=null;return}
  if(opener.keyboard){opener.keyboard=false;focusToolbarPanel(opener.kind)}
 },[panel,active.id]);
 const closeToolbarPanel=(kind:'series'|'export')=>{
  const opener=toolbarPanelOpener.current;
  toolbarPanelOpener.current=null;
  setPanel('none');
  if(opener?.kind===kind&&opener.tabId===active.id&&opener.button.isConnected&&!opener.button.disabled)opener.button.focus();
 };
 const openToolbarPanel=(kind:'series'|'export',button:HTMLButtonElement,keyboard:boolean)=>{
  if(panel===kind){
   if(kind==='series'){closeToolbarPanel(kind);return}
   if(keyboard)focusToolbarPanel(kind);
   return;
  }
  toolbarPanelOpener.current={kind,button,keyboard,tabId:active.id};setPanel(kind);
 };

 const [objectProperties,setObjectProperties]=useState<string|null>(null),[focusObjectName,setFocusObjectName]=useState(false);
 const [tableCreate,setTableCreate]=useState(false),[tableDraft,setTableDraft]=useState<DiagramTable>();
 const chooseTool=(next:Tool)=>{if(next==='table')setTableCreate(true);else setTool(next)};
 const [encodingFile,setEncodingFile]=useState<OpenedFile|null>(null);
 const [importSource,setImportSource]=useState<'file'|'text'>('text');
 const [importDestination,setImportDestination]=useState<'new'|'append'>('new'),[importSession,setImportSession]=useState(0);
 const importToolbarOpener=useRef<{session:number;node:HTMLButtonElement}|null>(null);
 const [importLocked,setImportLocked]=useState(false);
 const dataStates=useRef(new Map<string,DataPanelState>());
 const signalInteraction=useMemo(()=>new SignalInteractionStore(),[]);
 useEffect(()=>signalInteraction.subscribe(()=>{const source=signalInteraction.getSnapshot()?.sourceDatasetId,project=history.current,layout=plotAreas(project),area=source&&layout?.areas.find(a=>a.seriesIds.some(id=>project.series.some(s=>s.id===id&&s.datasetId===source)));if(area&&layout?.activeId!==area.id){history.activateArea(area.id);render()}}),[signalInteraction,history]);
 const [analysisIntent,setAnalysisIntent]=useState<{sourceId?:string;calculationId?:string;operation?:CalculationKind;session:number}>({session:0});
 const [tableIntent,setTableIntent]=useState<{seriesId?:string;manual?:boolean;session:number}>({session:0});
 if(!dataStates.current.has(active.id))dataStates.current.set(active.id,createDataPanelState());
 const showAnalysis=(sourceId?:string,calculationId?:string,operation?:CalculationKind)=>{const requested=history.current.calculations.find(c=>c.id===calculationId);if(requested?.kind==='peak-fit-output'||requested?.kind==='xrd-output')calculationId=String(requested.parameters.masterCalculationId);const sid=sourceId??selection.find(s=>s.startsWith('series:'))?.slice(7),area=plotAreas(history.current)?.areas.find(a=>sid&&a.seriesIds.includes(sid));if(area)history.activateArea(area.id);setTool('select');setAnalysisIntent(old=>({sourceId,calculationId,operation,session:old.session+1}));setPanel('analysis')};
 const showTable=(seriesId?:string,manual=false)=>{setTableIntent(old=>({seriesId,manual,session:old.session+1}));setPanel('table')};
 const [welcome,setWelcome]=useState<'start'|'new'|null>('start'),[preview,setPreview]=useState<number|null>(null),[startupReady,setStartupReady]=useState(!isDesktop());
 const launcher=welcome!==null;
 const windowLayout=launcher?(panel==='import'||encodingFile?'data':'welcome'):'editor';
 useEffect(()=>{if(startupReady)void setWindowLayout(windowLayout).catch(e=>setError(String(e)))},[windowLayout,startupReady]);
 useEffect(()=>setPreview(null),[panel]);
 useEffect(()=>{if(panel!=='analysis')signalInteraction.set(null)},[panel,active.id,signalInteraction]);
 const inputFile=useRef<HTMLInputElement>(null),actions=useRef({save:async(_as=false,_tab?:GraphTab)=>false,load:async(_file:OpenedFile,_destination?:'new'|'append',_startup=false)=>{},drop:async(_files:readonly DroppedFile[])=>{},canDiscard:async(_tab?:GraphTab)=>true,canCloseAll:async()=>true,closing:false});
 const p=history.current,t=useMemo(()=>translate(settings.language),[settings.language]),dirty=tabDirty(active);
 const [originLoading,setOriginLoading]=useState<AbortController|null>(null);const [loadingLabel,setLoadingLabel]=useState('originReading');
 const setSettings=(s:Settings)=>{setSettingsState(s);saveSettings(s)};
 const choose=useCallback((message:string,buttons:Decision['buttons'])=>{setStartupReady(true);return new Promise<string>(resolve=>setDecision({message,buttons,resolve}))},[]);
 const navigate=(viewport:ProjectDocument['viewport'])=>{if(preview!==null)return;history.navigate(viewport);render()};
 const activatePlotArea=(id:string,source?:'picker')=>{
  history.activateArea(id);
  if(source==='picker'){
   const current=history.current,area=plotAreas(current)?.areas.find(a=>a.id===id);
   const oldId=selection.find(s=>s.startsWith('series:'))?.slice(7);
   const series=area?.seriesIds.includes(oldId??'')?oldId:area?.seriesIds[0];
   setObjectProperties(null);
   setSelection(panel==='series'&&series?[`series:${series}`]:[]);
   if(panel==='series'&&!series)setPanel('none');
  }
  render();
 };
 const fitGraph=()=>{if(active.origin)return;setPreview(null);const canvas=document.querySelector<HTMLElement>('.chart-host'),box=canvas?.getBoundingClientRect(),docked=document.querySelector<HTMLElement>('.panel[data-docked=true]:not(.collapsed)')?.getBoundingClientRect();const current=history.current,layout=plotAreas(current);if(layout){history.navigateAreas(new Map(layout.areas.map(a=>[a.id,fitContent(areaProject(current,a),box?.width??1200,box?.height??800)])));render();return}const next=fitContentResult(current,box?.width??p.page.widthPx,box?.height??p.page.heightPx,docked&&box&&docked.left>box.left?{right:docked.left-box.left}:{});if(next.status==='tick-limit')setNotice(t('fitTickLimit'));history.navigate(next.viewport);render()};
 const onChange: (label:string,apply:Transform)=>void = (label,apply)=>{if(preview!==null)return;if(active.origin){setNotice(t('readOnly'));return}if(readOnly){setNotice(t('readOnly'));return}try{const before=history.current;history.execute(label,q=>{let applied=apply(q);if(q.extensions.documentMode==='sheet'&&applied.datasets.length)applied={...applied,extensions:{...applied.extensions,documentMode:'graph'}};if(applied.objects.some(o=>o.type==='table'))applied={...applied,schemaVersion:schemaAtLeast(applied.schemaVersion,applied.objects.some(o=>o.table?.cells.some(c=>c.numberFormat))?'1.3.0':'1.2.0')};if(!/Copy|Duplicate/i.test(label))applied=applyCreationPreferences(q,applied);if(active.placeholder&&!q.datasets.length&&applied.datasets.length)applied=applyGraphPreferences(applied);const next=editViewport(q,invalidateDataEdit(q,syncArea(applied),label),label);const result=validateEdit(q,next);if(result.errors.length)throw new Error(result.errors.join('\n'));return next});rememberAppliedPreferences(before,history.current);if(consumePreferenceNotice())setNotice(t('lastTickReset'));if(history.dirty)active.placeholder=false;setWelcome(null);render()}catch(e){setError(String(e))}};
 const undo=()=>{window.dispatchEvent(new Event('apio:commit-editor'));setPreview(null);if(active.origin)active.origin.history.undo();else history.undo();setSelection(previous=>previous.filter(key=>key.startsWith('object:')?history.current.objects.some(o=>key===`object:${o.id}`):key.startsWith('series:')?history.current.series.some(s=>key===`series:${s.id}`):true));render()},redo=()=>{window.dispatchEvent(new Event('apio:commit-editor'));setPreview(null);if(active.origin)active.origin.history.redo();else history.redo();setSelection(previous=>previous.filter(key=>key.startsWith('object:')?history.current.objects.some(o=>key===`object:${o.id}`):key.startsWith('series:')?history.current.series.some(s=>key===`series:${s.id}`):true));render()};
 const persistRecovery=()=>{
  if(workspace.current.unified){const snapshot=workspace.current.dirty?captureWorkspace(workspace.current):null;const next=recoveryQueue.current.catch(()=>{}).then(async()=>{if(snapshot)await writeWorkspaceRecovery(snapshot);else await clearWorkspaceRecovery();await clearRecovery();await clearOriginRecovery()});recoveryQueue.current=next;return next;}

  if(workspace.current.tabs.some(tab=>tab.origin)){
   const tabs=workspace.current.tabs.map(tab=>({path:tab.path,dirty:tabDirty(tab),readOnly:tab.readOnly,...(tab.origin?{sessionId:tab.origin.sessionId,view:tab.origin.history.current}:{project:tab.history.current})})),activeIndex=workspace.current.tabs.findIndex(tab=>tab.id===workspace.current.activeId),hasDirty=workspace.current.dirty;
   const next=recoveryQueue.current.catch(()=>{}).then(async()=>{if(hasDirty){const snapshot={activeIndex,tabs:await Promise.all(tabs.map(async tab=>({...tab,graphText:'project'in tab?await serializeAsync(tab.project):undefined,project:undefined})))};await writeOriginRecovery(snapshot);await clearRecovery()}else{await clearOriginRecovery();await clearRecovery()}});recoveryQueue.current=next;return next;
  }

  const data=workspace.current.dirty?workspace.current.recoveryDocument():null,path=workspace.current.recoveryPath();
  const retained=data??workspace.current.recoveryDocument();
  const next=recoveryQueue.current.catch(()=>{}).then(async()=>{if(data){await writeRecovery(isDesktop()?await serializeBytesAsync(data):await serializeAsync(data),path);await clearOriginRecovery()}else{await retainSerializationCache(retained);await clearRecovery();await clearOriginRecovery()}});recoveryQueue.current=next;return next;
 };
 const tabViews=useRef(new Map<string,{selection:string[];panel:PanelName}>());
 useEffect(()=>{tabViews.current.set(active.id,{selection,panel:['none','series','objects','data-results'].includes(panel)?panel:'none'})},[active.id,selection,panel]);
 const resetEditor=()=>{setObjectProperties(null);if(consumePreferenceNotice())setNotice(t('lastTickReset'));setWelcome(null);setPanel('none');setSelection([]);setPreview(null);setTool('select');setEncodingFile(null);setSaveMenu(false);setSourceText('');setSourceName('');setAnalysisIntent(old=>({session:old.session+1}));setTableIntent(old=>({session:old.session+1}));render()};
 const switchTab=async(tabId:string)=>{window.dispatchEvent(new Event('apio:commit-editor'));if(decision||workspace.current.activeId===tabId)return;const tab=workspace.current.tabs.find(t=>t.id===tabId);if(!tab)return;try{if(tab.deferred)await workspace.current.materialize(tab)}catch(error){setError(String(error));return}if(!workspace.current.tabs.includes(tab))return;const retained=tabViews.current.get(tabId);workspace.current.activate(tabId);resetEditor();if(retained&&!workspace.current.active.origin){const q=workspace.current.active.history.current;setSelection(retained.selection.filter(key=>key.startsWith('series:')?q.series.some(s=>key===`series:${s.id}`):key.startsWith('object:')?q.objects.some(o=>key===`object:${o.id}`):key.startsWith('axis:')||key==='legend'));setPanel(retained.panel)}};
 const copyFilename=(target:GraphTab)=>graphCopyFilename(workspace.current.tabs,target,t('graph'));
 const saveSingle=async(saveAs=false,target:GraphTab=active):Promise<boolean>=>{window.dispatchEvent(new Event('apio:commit-editor'));
  if(target.readOnly){setNotice(t('readOnly'));return false}
  if(target.origin&&workspace.current.unified){try{const isolated=new Workspace();isolated.tabs=[target];isolated.activeId=target.id;const bytes=await workspaceBytes(captureWorkspace(isolated)),path=await saveWorkspaceFile(bytes,copyFilename(target),true);if(path){setNotice(t('saved'));return true}return false}catch(error){setError(String(error));return false}}
  if(target.origin){try{const confirmSaved=target.origin.history.saveCheckpoint(),path=await saveOrigin(target.origin,target.path??graphFilename(target,t('graph')),saveAs);if(!path)return false;workspace.current.savedPath(target,path);if(!workspace.current.unified)confirmSaved();await persistRecovery();setNotice(t('saved'));render();return true}catch(e){setError(String(e));return false}}
  try{
   const copy=saveAs&&workspace.current.unified,filename=copy?copyFilename(target):target.path??graphFilename(target,t('graph'));
   const confirmSaved=target.history.saveCheckpoint(),q=target.history.current,output={...q,project:{...q.project,updatedAt:new Date().toISOString()}},bytes=isDesktop()?await serializeBytesAsync(output,true):await serializeAsync(output,true),path=await saveProject(bytes,filename,saveAs);
   if(!path)return false;
   if(!copy){workspace.current.savedPath(target,path);target.placeholder=false;if(!workspace.current.unified)confirmSaved()}
   await persistRecovery();
   setNotice(t('saved'));render();return true;
  }catch(e){setError(String(e));return false}
 };
 const save=async(saveAs=false,target:GraphTab=active):Promise<boolean>=>{window.dispatchEvent(new Event('apio:commit-editor'));
  if(!workspace.current.unified)return saveSingle(saveAs,target);
  if(originLoading)return false;const controller=new AbortController();setLoadingLabel('workspaceSaving');setOriginLoading(controller);
  try{const snapshot=captureWorkspace(workspace.current,controller.signal),bytes=await workspaceBytes(snapshot,controller.signal);controller.signal.throwIfAborted();const path=await saveWorkspaceFile(bytes,workspace.current.commonPath??'APIO GRAPH.aph',saveAs,controller.signal);if(!path)return false;workspace.current.commonPath=path;snapshot.confirm();await persistRecovery();setNotice(t('saved'));render();return true}catch(error){if(!controller.signal.aborted)setError(String(error));return false}finally{setOriginLoading(null)}
 };
 const canDiscard=async(target:GraphTab=workspace.current.active,closingTab=false)=>{
  if(!tabDirty(target)||target.readOnly)return true;
  const name=graphDisplayNames(workspace.current.tabs,t('graph')).get(target.id)?.display??graphName(target,t('graph')),savesAll=closingTab&&workspace.current.tabs.length>1;
  const message=savesAll?t('closeGraphSaveAllPrompt').replace('{name}',()=>name):`${name}\n${t('unsaved')}`;
  const answer=await choose(message,[{key:'save',text:t(savesAll?'closeGraphSaveAll':'save')},{key:'discard',text:t(savesAll?'closeGraphDiscard':'discard')},{key:'cancel',text:t('cancel')}]);
  if(answer==='save')return await save(false,target)&&!tabDirty(target);
  return answer==='discard'
 };
 const canCloseAll=async()=>{if(workspace.current.structureDirty){const answer=await choose(t('workspaceChanged'),[{key:'save',text:t('save')},{key:'discard',text:t('discard')},{key:'cancel',text:t('cancel')}]);if(answer==='cancel'||(answer==='save'&&!await save()))return false}if(startupRecoveryPending.current&&!workspace.current.dirty){actions.current.closing=true;return true}const approved=new Map<GraphTab,unknown>();for(const tab of [...workspace.current.tabs]){if(!(await canDiscard(tab)))return false;approved.set(tab,tab.origin?.history.current??tab.deferred??tab.history.current)}const unchanged=()=>workspace.current.tabs.length===approved.size&&workspace.current.tabs.every(tab=>approved.get(tab)===(tab.origin?.history.current??tab.deferred??tab.history.current));if(!unchanged())return false;actions.current.closing=true;try{await recoveryQueue.current.catch(()=>{});if(!unchanged()){actions.current.closing=false;return false}await clearRecovery();await clearOriginRecovery();await clearWorkspaceRecovery();if(!unchanged()){actions.current.closing=false;await persistRecovery();return false}return true}catch(e){actions.current.closing=false;setError(String(e));return false}};
 const closeTab=async(tabId:string)=>{const focused=document.activeElement,restoreTabFocus=focused instanceof HTMLElement&&focused.closest('.document-tab')?.querySelector('[role=tab]')?.id===`graph-tab-${tabId}`;window.dispatchEvent(new Event('apio:commit-editor'));const tab=workspace.current.tabs.find(item=>item.id===tabId);if(!tab||!(await canDiscard(tab,true)))return;const wasActive=workspace.current.activeId===tabId;if(wasActive){const remaining=workspace.current.tabs.filter(t=>t.id!==tabId);if(remaining.length)await workspace.current.materialize(remaining[Math.min(workspace.current.tabs.indexOf(tab),remaining.length-1)])}workspace.current.close(tabId);tab.deferred?.release();tabViews.current.delete(tabId);if(tab.origin)void releaseOrigin(tab.origin).catch(e=>setError(String(e)));if(wasActive){resetEditor();if(workspace.current.active.placeholder)setWelcome('start')}try{await persistRecovery()}catch(e){setError(String(e))}render();if(restoreTabFocus)requestAnimationFrame(()=>{if(workspace.current.tabs.some(tab=>tab.id===tabId)||document.activeElement!==document.body)return;const next=document.getElementById(`graph-tab-${workspace.current.activeId}`);next?.focus()})};
 const load=async(file:OpenedFile,destination?:'new'|'append',fromStartup=false)=>{if(!fromStartup)await startupGate.current;setEncodingFile(null);try{
  if(file.workspaceSize!==undefined||workspaceKind(file.bytes)){
   if(originLoading)throw new Error('ORIGIN_BUSY');const controller=new AbortController();setLoadingLabel('workspaceReading');setOriginLoading(controller);let incoming:Awaited<ReturnType<typeof prepareWorkspace>>|undefined;
   try{incoming=await prepareWorkspace(await readWorkspaceFile(file,controller.signal),controller.signal);setOriginLoading(null);const meaningful=workspace.current.tabs.some(t=>!t.placeholder);const answer=meaningful?await choose(t('workspaceOpen'),[{key:'replace',text:t('workspaceReplace')},{key:'append',text:t('workspaceAppend')},{key:'cancel',text:t('cancel')}]):'replace';if(answer==='cancel')return;
    const old=[...workspace.current.tabs];if(answer==='replace'){if(workspace.current.structureDirty){const choice=await choose(t('workspaceChanged'),[{key:'save',text:t('save')},{key:'discard',text:t('discard')},{key:'cancel',text:t('cancel')}]);if(choice==='cancel'||choice==='save'&&!await save())return;}for(const tab of old)if(!await canDiscard(tab))return;}
    controller.signal.throwIfAborted();workspace.current.applyTabs(incoming.tabs,incoming.manifest.activeId,answer==='replace'?file.path:workspace.current.commonPath,incoming.manifest.id,answer==='append');incoming=undefined;if(answer==='replace')await disposeWorkspaceTabs(old);resetEditor();if(workspace.current.active.placeholder)setWelcome('start');await persistRecovery();return;
   }finally{await incoming?.dispose();setOriginLoading(null)}
  }

  if(file.origin||/\.(opj|opju|org)$/i.test(file.name)||(file.bytes[0]===80&&file.bytes[1]===75)){
   if(originLoading)throw new Error('ORIGIN_BUSY');const controller=new AbortController();setLoadingLabel('originReading');setOriginLoading(controller);
   try{let origin;try{origin=await openOrigin(file,controller.signal)}catch(error){if(controller.signal.aborted||!/\.(opj|opju|org)$/i.test(file.name)||!String(error).includes('ORIGIN_'))throw error;const answer=await choose(`${t('originArchiveOffer')}\n\n${errorMessage(String(error),t)}`,[{key:'archive',text:t('originKeepArchive')},{key:'cancel',text:t('cancel')}]);if(answer!=='archive')return;origin=await openOrigin(file,controller.signal,true)}workspace.current.addOrigin(origin,file.name.toLowerCase().endsWith('.aph')?file.path:null);resetEditor();await persistRecovery()}finally{setOriginLoading(null)}return;
  }
  if(file.name.toLowerCase().endsWith('.aph')){
   const text=decodeText(file.bytes);let readonly=false;let result:ReturnType<typeof deserialize>;
   try{result=deserialize(text)}catch(e){if(e instanceof SyntaxError)throw new Error('WORKSPACE_INVALID_PROJECT: '+e.message);const raw=JSON.parse(text) as ProjectDocument;if(!/^\d+\./.test(raw.schemaVersion)||parseInt(raw.schemaVersion)<=1)throw e;result=deserialize(JSON.stringify({...raw,schemaVersion:'1.0.0'}));readonly=true}
   if(result.warnings.some(w=>w.includes('MISSING_POINT'))||readonly){const answer=await choose(t('safeMode')+'\n'+result.warnings.map(w=>errorMessage(w,t)+'\n'+w).join('\n'),[{key:'open',text:t('open')},{key:'cancel',text:t('cancel')}]);if(answer!=='open')return;readonly=true}
   workspace.current.add(result.project,{path:file.path,readOnly:readonly});resetEditor();if(result.warnings.some(w=>w.includes('MANY_TICKS')))setNotice(t('manyTicks'));if(workspace.current.dirty)await persistRecovery();
  }else{setImportSource('file');if(destination)setImportDestination(destination);else if(panel!=='import'){setImportDestination('new');setImportLocked(false)}let decoded:string;try{decoded=decodeText(file.bytes)}catch{setPanel('none');setSelection([]);setEncodingFile(file);return}setSourceName(file.name);setSourceText(decoded);setPanel('import')}
 }catch(e){if((e instanceof DOMException&&e.name==='AbortError')||String(e).includes('ORIGIN_CANCELLED'))return;setError(`${file.name}: ${String(e)}`)}};
 const dropBusy=useRef(false);
 const drop=async(files:readonly DroppedFile[])=>{
  if(!files.length)return;
  if(dropBusy.current&&decision){
   setDecision(current=>current?{...current,feedback:t('batchDropBusy')}:current);
   return;
  }
  if(dropBusy.current||decision||originLoading)return;
  dropBusy.current=true;
  try{
   await startupGate.current;
   if(files.length===1||files.every(file=>!isBatchText(file.name))){
    for(const entry of files){try{const file=await entry.read();if(file)await actions.current.load(file)}catch(e){setError(entry.name+': '+String(e))}}
    return;
   }
   const nonTabular=files.filter(file=>!isBatchText(file.name));
   if(nonTabular.length){
    const unsupported=nonTabular.find(file=>!/\.(aph|opj|opju|org)$/i.test(file.name));
    setNotice(unsupported?t('batchUnsupported').replace('{file}',()=>unsupported.name):t('batchMixed'));
    return;
   }
   const batchOpener=document.activeElement;
   const mode=await choose(t('batchPrompt').replace('{n}',String(files.length)),[{key:'overlay',text:t('batchOverlay')},{key:'tabs',text:t('batchTabs')},{key:'cancel',text:t('cancel')}]);
   if(mode!=='tabs'&&mode!=='overlay')return;
   const controller=new AbortController();
   setLoadingLabel('batchReading');setOriginLoading(controller);
   try{
    const {graphs,failed}=await buildDroppedGraphs(files,mode,t('batchTitle'),controller.signal);
    const existing=workspace.current.tabs.filter(tab=>!tab.placeholder).length;
    if(existing+graphs.length>100){setNotice(t('batchTabLimit'));return}
    const prepared=graphs.map(applyGraphPreferences);
    for(const graph of prepared){const result=validateProject(graph);if(result.errors.length)throw new Error(result.errors.join('\n'))}
    controller.signal.throwIfAborted();
    if(prepared.length){
     for(const graph of prepared)workspace.current.add(graph,{dirty:true});
     resetEditor();
     try{await persistRecovery()}catch(e){setError(String(e))}
    }
    const imported=files.length-failed.length;
    const summary=imported?t('batchDone').replace('{n}',String(imported)):t('batchNone');
    setNotice(failed.length?'':summary);
    if(!failed.length&&prepared.length&&batchOpener?.getAttribute('role')==='tab'){
     const destination=workspace.current.activeId;
     requestAnimationFrame(()=>{
      if(workspace.current.activeId===destination&&(document.activeElement===batchOpener||document.activeElement===document.body))
       document.getElementById('graph-tab-'+destination)?.focus();
     });
    }
    if(failed.length){
     setOriginLoading(null);
     await choose(summary+'\n'+t('batchSkipped')+'\n'+failed.map(({name,reason,line,column})=>name+': '+(reason==='batchXY'||reason.startsWith('import.')?t(reason):errorMessage(reason,t))+(line===undefined?'':t(column===undefined?'batchErrorLine':'batchErrorCell').replace('{n}',String(line)).replace('{col}',String(column)))).join('\n'),[{key:'cancel',text:t('close')}]);
    }
   }catch(e){if(!controller.signal.aborted)setError(String(e))}finally{setOriginLoading(null)}
  }finally{dropBusy.current=false}
 };
 actions.current={save,load,drop,canDiscard,canCloseAll,closing:actions.current.closing};
 const open=async()=>{try{const file=await openFile('all');if(file)await actions.current.load(file)}catch(e){setError(String(e))}};
 const beginImport=(destination:'new'|'append'='new')=>{setImportLocked(destination==='append');setImportSource('text');setImportDestination(destination);setImportSession(n=>n+1);setSourceText('');setSourceName('');setPanel('import')};
 const blankSheet=()=>{window.dispatchEvent(new Event('apio:commit-editor'));const sheet=createProject();sheet.schemaVersion='1.3.0';sheet.project.title=t('blankSheet');sheet.extensions.documentMode='sheet';sheet.extensions.sheetCanvasVersion=1;sheet.legend.visible=false;workspace.current.add(sheet,{dirty:true});resetEditor();setWelcome(null);setPanel('none');render()};
 const sendObject=async(objectId:string,tabId:string)=>{const source=workspace.current.active,object=source.origin||source.deferred?undefined:source.history.current.objects.find(o=>o.id===objectId),target=workspace.current.tabs.find(tab=>tab.id===tabId&&!tab.origin&&!tab.readOnly);if(!object||!target||target===source)throw new Error('OBJECT_DESTINATION_MISSING');const node=document.querySelector('.page-object-overlay .chart-host,.chart-host'),c=createCoordinates(source.history.current,node?.clientWidth??1200,node?.clientHeight??800),objects=pasteDiagramObjects(copyDiagramObjects(source.history.current,[object],c))!;await workspace.current.materialize(target);if(!workspace.current.tabs.includes(target))throw new Error('OBJECT_DESTINATION_MISSING');target.history.execute('PasteObjects',q=>{const next=appendDiagramObjects(q,objects),validation=validateEdit(q,next);if(validation.errors.length)throw new Error(validation.errors.join('\n'));return next});await switchTab(target.id);setSelection(objects.map(o=>`object:${o.id}`));setPanel('none');render()};
 const newProject=()=>{setPreview(null);if(launcher){setSelection([]);setWelcome('new');setPanel('none')}else beginImport('new')};
 const openData=async(destination:'new'|'append'='new')=>{try{const file=await openFile('data');if(file){setImportLocked(destination==='append');setImportDestination(destination);setImportSession(n=>n+1);await actions.current.load(file,destination)}}catch(e){setError(String(e))}};
 const acceptImport=async(next:ProjectDocument)=>{
  if(next.project.id!==history.current.project.id){next=applyGraphPreferences(next);const validation=validateProject(next);if(validation.errors.length){setError(validation.errors.join('\n'));return}workspace.current.add(next,{dirty:true});resetEditor();try{await persistRecovery()}catch(e){setError(String(e))}}
  else{onChange('ImportBatch',()=>next);setWelcome(null);setPanel('none');setSelection([]);setPreview(null)}
 };
 const displayNames=graphDisplayNames(workspace.current.tabs,t('graph'));
 const title=displayNames.get(active.id)!.display;

 useEffect(()=>{document.documentElement.lang=settings.language;document.documentElement.dataset.theme=settings.theme;document.documentElement.dataset.motion=settings.animations?'on':'off';document.documentElement.dataset.ui=settings.largeUI?'large':'normal';document.documentElement.dataset.density=settings.density??'compact'},[settings]);
 useEffect(()=>{document.title=`${dirty?'• ':''}${title} — APIO GRAPH`;if(isDesktop())void import('@tauri-apps/api/window').then(m=>m.getCurrentWindow().setTitle(document.title)).catch(e=>setError(String(e)))},[dirty,title]);
 useEffect(()=>{if(!notice)return;const timer=setTimeout(()=>setNotice(''),5000);return()=>clearTimeout(timer)},[notice]);
 useEffect(()=>{
  let disposed=false;const unlisten:(()=>void)[]=[];
  const autosave=()=>{if(workspace.current.dirty&&!actions.current.closing)try{void persistRecovery().catch(e=>setError(String(e)))}catch(e){setError(String(e))}};
  const timer=setInterval(autosave,120000),blur=()=>autosave();window.addEventListener('blur',blur);
  const before=(e:BeforeUnloadEvent)=>{if(workspace.current.dirty&&!isDesktop()){e.preventDefault();e.returnValue=''}};window.addEventListener('beforeunload',before);
  if(isDesktop()){
   void onDroppedFile(file=>actions.current.load(file),e=>setError(String(e)),files=>actions.current.drop(files)).then(off=>{if(disposed)off();else unlisten.push(off)});
   void import('@tauri-apps/api/window').then(async m=>{const off=await m.getCurrentWindow().onCloseRequested(async e=>{e.preventDefault();if(await actions.current.canCloseAll())try{await m.getCurrentWindow().destroy()}catch(e){actions.current.closing=false;setError(String(e))}});if(disposed)off();else unlisten.push(off)});
   void import('@tauri-apps/api/event').then(async m=>{const off=await m.listen('apio://open-file',async()=>{const f=await initialFile();if(f)await actions.current.load(f)});if(disposed)off();else unlisten.push(off)});
  }
  return()=>{disposed=true;clearInterval(timer);window.removeEventListener('blur',blur);window.removeEventListener('beforeunload',before);unlisten.forEach(off=>off())};
 },[]);
 useEffect(()=>{let active=true;let retained:string[]=[];let finishStartup=()=>{};startupGate.current=new Promise<void>(resolve=>{finishStartup=resolve});void (async()=>{try{const startup=await initialFile();if(startup){if(active)await actions.current.load(startup,undefined,true);startupRecoveryPending.current=false;return}const workspaceRecovery=await readWorkspaceRecovery();const mixed=workspaceRecovery?null:await readOriginRecovery();retained=mixed?.tabs.flatMap(tab=>tab.origin?[tab.origin.sessionId]:[])??[];const recovery=mixed||workspaceRecovery?null:await readRecovery();if(!active)return;if(!recovery&&!mixed&&!workspaceRecovery){startupRecoveryPending.current=false;return;}setStartupReady(true);const answer=await choose(translate(loadSettings().language)('recovery'),[{key:'restore',text:translate(loadSettings().language)('restore')},{key:'discard',text:translate(loadSettings().language)('discard')}]);if(answer==='restore'){if(workspaceRecovery)await restoreWorkspaceRecovery(workspace.current,workspaceRecovery);else if(mixed){const entries=mixed.tabs.map(tab=>tab.origin?{...tab,origin:originTab(tab.origin,tab.dirty)}:{...tab,graphText:tab.graphText??''});workspace.current.restoreMixed(entries,mixed.activeIndex);retained=[]}else if(recovery)workspace.current.restore(recovery.text,recovery.path);resetEditor()}else{await clearRecovery();await clearOriginRecovery();await clearWorkspaceRecovery()}startupRecoveryPending.current=false;}catch(e){setError(String(e))}finally{await Promise.allSettled(retained.map(releaseOriginReference));finishStartup();if(active)setStartupReady(true)}})();return()=>{active=false}},[choose]);
 useEffect(()=>{
  const keyboard=(e:KeyboardEvent)=>{
   if(e.defaultPrevented||e.isComposing||e.getModifierState('AltGraph')||e.ctrlKey&&e.altKey)return;
   const editing=e.target instanceof HTMLElement&&!!e.target.closest('input,textarea,select,[contenteditable]');const mod=e.ctrlKey||e.metaKey;
   if(e.key==='Escape'&&encodingFile){e.preventDefault();setEncodingFile(null);return}
   if(decision)return;
   if(mod&&e.key.toLowerCase()==='w'&&!launcher){e.preventDefault();void closeTab(active.id);return}
   if(mod&&e.key==='Tab'&&!launcher){
    e.preventDefault();const tabs=workspace.current.tabs,index=tabs.findIndex(tab=>tab.id===active.id),nextId=tabs[(index+(e.shiftKey?tabs.length-1:1))%tabs.length].id;
    const focused=document.activeElement,fromTab=focused instanceof HTMLElement&&!!focused.closest('.document-tab');
    void switchTab(nextId).then(()=>{if(fromTab)requestAnimationFrame(()=>{if(workspace.current.activeId===nextId&&(document.activeElement===focused||document.activeElement===document.body))document.getElementById(`graph-tab-${nextId}`)?.focus()})});
    return;
   }
   if(preview!==null){if(e.key==='Escape'){e.preventDefault();setPreview(null)}return}
   if(mod&&e.key.toLowerCase()==='s'){e.preventDefault();void save(e.shiftKey);return}
   if(e.key==='F9'&&!launcher&&!decision){e.preventDefault();fitGraph();return}
   if(launcher){if(mod&&e.key.toLowerCase()==='o'){e.preventDefault();void open()}return}
   if(active.origin){if(mod&&e.key.toLowerCase()==='o'){e.preventDefault();void open()}if(!editing&&mod&&e.key.toLowerCase()==='z'){e.preventDefault();if(e.shiftKey)redo();else undo()}if(!editing&&mod&&e.key.toLowerCase()==='y'){e.preventDefault();redo()}return}
   if(mod&&['z','y'].includes(shortcutLetter(e))&&e.target instanceof Element&&e.target.closest('.diagram-table-editor')&&!e.target.closest('.text-editor')){e.preventDefault();if(shortcutLetter(e)==='y'||e.shiftKey)redo();else undo();return}
   // Close an uncommitted import without resetting the editor's tools or selection.
   if(editing&&panel==='import'&&e.key==='Escape'&&!mod&&!e.altKey&&!e.shiftKey&&e.target instanceof Element&&e.target.closest('.import-panel:not(.standalone-import)')){e.preventDefault();setPanel('none');const opener=importToolbarOpener.current;if(opener?.session===importSession&&opener.node.isConnected)opener.node.focus({preventScroll:true});return}
   if(editing)return;
   if(mod){const key=shortcutLetter(e);if(['o','z','y','d','c'].includes(key))e.preventDefault();if(key==='o')void open();if(key==='z'){if(e.shiftKey)redo();else undo();}if(key==='y')redo();if(key==='d')duplicate();if(key==='c'){const objs=p.objects.filter(o=>selection.includes(`object:${o.id}`));if(objs.length){const host=document.querySelector('.page-object-overlay .chart-host,.chart-host'),c=createCoordinates(p,host?.clientWidth??1200,host?.clientHeight??800);void navigator.clipboard.writeText(copyDiagramObjects(p,objs,c)).catch(e=>setError(String(e)))}}return}
   if(e.key==='Escape'){setPanel('none');setSelection([]);setTool('select');return}
   const shortcut=!e.altKey&&toolKeys[shortcutLetter(e)];if(shortcut){e.preventDefault();setTool(shortcut)}
   if(['Delete','Backspace'].includes(e.key)&&selection.length){e.preventDefault();onChange('RemoveObject',q=>({...q,objects:q.objects.filter(o=>o.locked||!selection.includes(`object:${o.id}`))}));setSelection([])}
   if(e.key.startsWith('Arrow')&&selection.length){e.preventDefault();const c=createCoordinates(p,document.querySelector('.chart-host')?.clientWidth??1200,document.querySelector('.chart-host')?.clientHeight??800),step=e.shiftKey?10:1,dx=e.key==='ArrowLeft'?-step:e.key==='ArrowRight'?step:0,dy=e.key==='ArrowUp'?-step:e.key==='ArrowDown'?step:0;onChange('MoveObject',q=>({...q,objects:q.objects.map(o=>selection.includes(`object:${o.id}`)&&!o.locked?{...o,anchors:o.anchors.map((a,i)=>o.type==='callout'&&i===0?a:a.mode==='data'?{...a,x:a.x+c.x.invert(dx)-c.x.invert(0),y:a.y+c.y.invert(dy)-c.y.invert(0)}:a.mode==='point'?{...a,offsetXpx:a.offsetXpx+dx,offsetYpx:a.offsetYpx+dy}:{...a,pageX:Math.max(0,Math.min(1,a.pageX+dx/c.width)),pageY:Math.max(0,Math.min(1,a.pageY+dy/c.height))})}:o)}))}
  };
  const paste=(e:ClipboardEvent)=>{if(decision||error||originLoading)return;if(e.target instanceof HTMLElement&&e.target.closest('input,textarea,[contenteditable]'))return;const text=e.clipboardData?.getData('text/plain');if(text){e.preventDefault();try{const objects=pasteDiagramObjects(text);if(objects){if(active.origin||readOnly){setNotice(t('readOnly'));return}onChange('PasteObjects',q=>appendDiagramObjects(q,objects));setSelection(objects.map(o=>`object:${o.id}`));setTool('select');return}}catch(error){setError(String(error));return}setImportLocked(false);setImportSource('text');setSourceText(text);setSourceName(t('paste'));setImportDestination('new');setImportSession(n=>n+1);setPanel('import')}};
  window.addEventListener('apio:undo',undo);window.addEventListener('keydown',keyboard);window.addEventListener('paste',paste);return()=>{window.removeEventListener('apio:undo',undo);window.removeEventListener('keydown',keyboard);window.removeEventListener('paste',paste)};
 });
 const dismissSaveMenu=(restoreFocus=false)=>{setSaveMenu(false);if(restoreFocus)document.querySelector<HTMLButtonElement>('.save-options')?.focus()};
 const duplicate=()=>{const selected=p.objects.filter(o=>selection.includes(`object:${o.id}`)),copies=selected.map(o=>({...structuredClone(o),id:id(),zIndex:p.objects.length+1}));onChange('CopyObject',q=>({...q,objects:[...q.objects,...copies],extensions:{...q.extensions,textRotation:{...(q.extensions.textRotation&&typeof q.extensions.textRotation==='object'?q.extensions.textRotation:{}),...Object.fromEntries(copies.map((copy,i)=>[copy.id,textRotation(q,selected[i].id)]))}}}));setSelection(copies.map(o=>`object:${o.id}`))};
 return <UiPreferencesProvider settings={settings}><div className={`app ${launcher?'launcher':''}`} onDragOver={e=>e.preventDefault()} onDrop={e=>{e.preventDefault();if(!isDesktop())void actions.current.drop(Array.from(e.dataTransfer.files,browserDroppedFile)).catch(e=>setError(String(e)))}}>
  {launcher?<div className={`launcher-titlebar ${macDesktop()?'mac-titlebar':''}`} data-tauri-drag-region><span>APIO GRAPH</span><select className="launcher-language" aria-label={t('language')} value={settings.language} onChange={e=>setSettings({...settings,language:e.target.value as Settings['language']})}><option value="ru">RU</option><option value="en">EN</option></select><WindowControls compact t={t} onError={setError}/></div>:<>
  <header className={`app-header ${macDesktop()?'mac-titlebar':''}`}>

   <DocumentTabs tabs={workspace.current.tabs} activeId={active.id} t={t} onSelect={switchTab} onClose={id=>void closeTab(id)} onNew={newProject} onRename={(id,name)=>{const tab=workspace.current.tabs.find(t=>t.id===id);if(!tab||tab.readOnly)return;if(tab.origin){tab.origin.history.edit({tabName:name});render()}else if(!tab.deferred){tab.history.execute('RenameTab',q=>({...q,extensions:{...q.extensions,tabName:name}}));tab.placeholder=false;render()}}}/>
   <div className="header-spacer titlebar-drag" data-tauri-drag-region/>
   <button aria-label={t('undo')} title={t('undo')} disabled={!(active.origin?.history.canUndo??history.canUndo)} onClick={undo}><Undo2 size={16}/></button><button aria-label={t('redo')} title={t('redo')} disabled={!(active.origin?.history.canRedo??history.canRedo)} onClick={redo}><Redo2 size={16}/></button>
   <button hidden={!!active.origin} disabled={!!active.origin} aria-label={t('fit')} title={`${t('fit')} · F9`} onClick={fitGraph}><Scan size={16}/></button><button hidden={!!active.origin} disabled={!!active.origin} aria-label={t('history')} title={t('history')} onClick={()=>{setPreview(null);setPanel(panel==='history'?'none':'history')}}><HistoryIcon size={16}/></button><span className="header-divider"/>
   <button aria-label={t('open')} title={t('open')} onClick={()=>void open()}><FolderOpen size={16}/></button>
   <button aria-label={t('import')} title={t('import')} onClick={e=>{importToolbarOpener.current={session:importSession+1,node:e.currentTarget};beginImport()}}><Upload size={16}/></button>
   <button ref={graphPropertiesButton} hidden={!!active.origin} disabled={!!active.origin} aria-label={t('seriesProperties')} title={t('seriesProperties')} onClick={e=>openToolbarPanel('series',e.currentTarget,e.detail===0)}><ListTree size={16}/></button>
   <button hidden={!!active.origin} disabled={!!active.origin} aria-label={t('table')} title={t('table')} onClick={()=>panel==='table'?setPanel('none'):showTable(selection.find(s=>s.startsWith('series:'))?.slice(7))}><Table2 size={16}/></button>
   <button hidden={!!active.origin} disabled={!!active.origin} aria-label={t('analysis')} title={t('analysis')} onClick={()=>panel==='analysis'?setPanel('none'):showAnalysis(selection.find(s=>s.startsWith('series:'))?.slice(7))}><Sigma size={16}/></button>
   <button aria-label={t('save')} title={t('save')} onClick={()=>void save()}><Save size={16}/></button><button className="save-options" aria-label={t('saveOptions')} title={t('saveAs')} aria-haspopup="menu" aria-expanded={saveMenu} onClick={()=>setSaveMenu(!saveMenu)}><ChevronDown size={12}/></button>
   <button hidden={!!active.origin} disabled={!!active.origin} aria-label={t('export')} title={t('export')} onClick={e=>openToolbarPanel('export',e.currentTarget,e.detail===0)}><Download size={16}/></button>
   <button aria-label={t('settings')} title={t('settings')} onClick={()=>setPanel('settings')}><Settings2 size={16}/></button>
   {p.calculations.some(c=>c.status!=='valid')&&<button className="analysis-alert" aria-label={t('outdated')} title={t('outdated')} onClick={()=>setPanel('data-results')}><TriangleAlert size={16}/></button>}<WindowControls t={t} onError={setError}/>
  </header>
  {saveMenu&&<div className="menu-dismiss" onPointerDown={()=>dismissSaveMenu()}><div className="save-menu glass-menu" role="menu" aria-label={t('saveOptions')} onPointerDown={e=>e.stopPropagation()} onKeyDown={e=>{if(e.key==='Escape'){e.preventDefault();e.stopPropagation();dismissSaveMenu(true);return}
   if(!['ArrowDown','ArrowUp','Home','End'].includes(e.key))return;
   const items=[...e.currentTarget.querySelectorAll<HTMLButtonElement>('button[role=menuitem]:not(:disabled)')];
   if(!items.length)return;
   e.preventDefault();e.stopPropagation();
   const at=items.indexOf(document.activeElement as HTMLButtonElement);
   const next=e.key==='Home'?0:e.key==='End'?items.length-1:e.key==='ArrowDown'?(at+1)%items.length:at<0?items.length-1:(at+items.length-1)%items.length;
   items[next].focus();
  }}><button autoFocus role="menuitem" onClick={e=>{dismissSaveMenu(e.detail===0);void save(true)}}>{t('saveAs')}</button><button role="menuitem" onClick={e=>{dismissSaveMenu(e.detail===0);void saveSingle(true)}}>{t('saveCurrentGraph')}</button></div></div>}
  </>}
  <main key={active.id} className={settings.left?'tools-left':undefined} id="graph-editor"><div id="graph-editor-panel" style={{position:'absolute',inset:0}} role={launcher?undefined:'tabpanel'} aria-labelledby={launcher?undefined:`graph-tab-${active.id}`}>
   {launcher?<section className="welcome-screen" aria-label="APIO GRAPH"><div className="welcome-card"><h1>APIO GRAPH</h1><p>{t(welcome==='start'?'welcome':'newHint')}</p>{welcome==='start'?<div className="welcome-actions"><button className="primary" onClick={()=>void newProject()}><Plus size={16}/>{t('new')}</button><button onClick={()=>void open()}><FolderOpen size={16}/>{t('openProject')}</button><button onClick={()=>void openData()}><Upload size={16}/>{t('import')}</button></div>:<><div className="welcome-actions"><button className="primary" onClick={()=>void openData()}><FolderOpen size={16}/>{t('openData')}</button><button onClick={()=>beginImport('new')}><Upload size={16}/>{t('pasteTable')}</button><button onClick={()=>{setWelcome(null);setPanel('table')}}><Table2 size={16}/>{t('manual')}</button></div><button onClick={blankSheet}>{t('blankSheet')}</button><button onClick={()=>setWelcome('start')}>{t('back')}</button></>}</div></section>:active.origin?<OriginDocumentView key={active.id} targets={workspace.current.tabs.filter(tab=>!tab.origin&&!tab.readOnly&&!tab.deferred).map(tab=>({id:tab.id,name:displayNames.get(tab.id)!.display}))} onConvert={(project,destination)=>{const result=validateProject(project);if(result.errors.length)throw new Error(result.errors.join('\n'));if(destination==='new'){workspace.current.add(project,{dirty:true})}else{const target=workspace.current.tabs.find(tab=>tab.id===destination&&!tab.origin&&!tab.readOnly);if(!target)throw new Error('ORIGIN_DESTINATION_MISSING');target.history.execute('ImportBatch',base=>{const next=appendOrigin(base,project),validation=validateEdit(base,next);if(validation.errors.length)throw new Error(validation.errors.join('\n'));return next});workspace.current.activate(target.id)}resetEditor();render();void persistRecovery().catch(e=>setError(String(e)))}} origin={active.origin} t={t} language={settings.language} onChange={render}/>:<>

   <div className="graph-live-view"><PageCanvas objectPropertiesId={objectProperties} onObjectProperties={id=>{setFocusObjectName(false);setSelection([`object:${id}`]);setObjectProperties(id);setPanel('none')}} axisLabelSource={axisLabelSource} tableDraft={tableDraft} onAreaActivate={activatePlotArea} onAreaNavigate={(id,v)=>{history.activateArea(id);history.navigate(v);render()}} signalInteraction={signalInteraction} project={preview===null?p:history.snapshot(preview)??p} tool={tool} setTool={setTool} selection={preview===null?selection:[]} onSelect={s=>{window.dispatchEvent(new Event('apio:commit-editor'));if(s.length!==1||s[0]!==`object:${objectProperties}`)setObjectProperties(null);setSelection(s);if(s.length)setPanel(s[0].startsWith('series:')?'series':'none')}} onChange={onChange} onNavigate={navigate} previewing={preview!==null} settings={settings} t={t} onImport={()=>beginImport()} onManual={()=>setPanel('table')} readOnly={readOnly||preview!==null}/>
   <ToolBar tool={tool} setTool={chooseTool} settings={settings} setSettings={setSettings} t={t} onAnalysis={()=>showAnalysis(selection.find(s=>s.startsWith('series:'))?.slice(7))}/></div>
   </>}
   {preview!==null&&panel==='history'&&<div className="history-preview-banner" role="status">{t('historyPreview')} · {history.steps[preview]?.number}<button onClick={()=>setPreview(null)}>{t('cancel')}</button></div>}
   {encodingFile&&<EncodingPanel file={encodingFile} t={t} onClose={()=>setEncodingFile(null)} onAccept={(decoded)=>{setSourceName(encodingFile.name);setSourceText(decoded);setEncodingFile(null);setPanel('import')}}/>}
   {panel==='import'&&<ImportPanel key={importSession} source={importSource} onBlank={!importLocked?blankSheet:undefined} standalone={launcher} lockDestination={importLocked} initialDestination={launcher?'new':importDestination} text={sourceText} setText={setSourceText} name={sourceName} project={p} onFile={file=>actions.current.load(file)} onImport={next=>{void acceptImport(next)}} t={t} onClose={()=>setPanel('none')}/>}
   {panel==='objects'&&<ObjectPanel project={p} t={t} onChange={onChange} onClose={()=>setPanel('none')} onSelect={(id,keyboard)=>{setFocusObjectName(keyboard);setSelection([`object:${id}`]);setObjectProperties(id);setPanel('none')}}/>}
   {panel==='series'&&<SeriesPanel onHistogram={(source,calculation)=>showAnalysis(source,calculation,'histogram')} onDataResults={()=>setPanel('data-results')} onObjects={()=>setPanel('objects')} project={p} selectedId={selection.find(s=>s.startsWith('series:'))?.slice(7)} t={t} onChange={onChange} onSelect={seriesId=>setSelection([`series:${seriesId}`])} onClose={()=>closeToolbarPanel('series')}/>}
   {panel==='data-results'&&<DataResultsPanel project={p} selectedSeriesId={selection.find(s=>s.startsWith('series:'))?.slice(7)} state={dataStates.current.get(active.id)!} t={t} onChange={onChange} onSelect={id=>setSelection(id?[`series:${id}`]:[])} onProperties={id=>{setSelection([`series:${id}`]);setPanel('series')}} onAnalysis={showAnalysis} onTable={showTable} onImport={source=>source==='file'?void openData('append'):beginImport('append')} onObjects={()=>setPanel('objects')} onClose={()=>setPanel('none')}/>}
   {panel==='table'&&<DataTable key={`${active.id}:${tableIntent.session}`} initialSeriesId={tableIntent.seriesId} initialManual={tableIntent.manual} project={p} onChange={onChange} t={t} onProperties={id=>{setSelection([`series:${id}`]);setPanel('series')}} onAddData={source=>source==='file'?void openData('append'):beginImport('append')} onClose={()=>setPanel('none')}/>}
   {panel==='analysis'&&<AnalysisPanel interaction={signalInteraction} onRevealPeak={point=>{const v=history.current.viewport,dx=point.x-(v.xMin/2+v.xMax/2),dy=point.y-(v.yMin/2+v.yMax/2);navigate({xMin:v.xMin+dx,xMax:v.xMax+dx,yMin:v.yMin+dy,yMax:v.yMax+dy})}} key={analysisIntent.session} choose={choose} sourceSeriesId={analysisIntent.sourceId} calculationId={analysisIntent.calculationId} initialOperation={analysisIntent.operation} onCreateGraph={project=>{const validation=validateProject(project);if(validation.errors.length)throw new Error(validation.errors.join('\n'));workspace.current.add(project,{dirty:true});resetEditor();render();void persistRecovery().catch(e=>setError(String(e)))}} onDataResults={()=>setPanel('data-results')} project={p} onChange={onChange} t={t} onClose={()=>setPanel('none')}/>}
   {panel==='export'&&<ExportPanel project={p} notice={notice} t={t} onClose={()=>closeToolbarPanel('export')} onMessage={setNotice}/>}
   {panel==='settings'&&<SettingsPanel applicationOnly={!!active.origin} project={p} onChange={onChange} settings={settings} setSettings={setSettings} t={t} onClose={()=>setPanel('none')}/>}
   {panel==='none'&&selection.length===1&&!selection[0].startsWith('series:')&&!readOnly&&(!selection[0].startsWith('object:')||objectProperties===selection[0].slice(7))&&<Inspector onKeyboardDelete={()=>graphPropertiesButton.current?.focus()} focusObjectName={focusObjectName} axisLabelSource={axisLabelSource} destinations={workspace.current.tabs.filter(tab=>tab.id!==active.id).map(tab=>({id:tab.id,name:displayNames.get(tab.id)!.display,disabled:!!tab.origin||tab.readOnly}))} onSendObject={sendObject} key={selection[0]} project={p} selection={selection[0]} onChange={onChange} t={t} onClose={()=>{setObjectProperties(null);setSelection([])}}/>}
   {panel==='history'&&<HistoryPanel history={history} preview={preview} onPreview={setPreview} onJump={index=>{history.jump(index);setPreview(null);setSelection([]);render()}} t={t} onClose={()=>{setPreview(null);setPanel('none')}}/>}

  </div></main>

  {tableCreate&&<CreateTableDialog t={t} onClose={()=>setTableCreate(false)} onCreate={table=>{setTableDraft(table);setTableCreate(false);setTool('table')}}/>}
  <input ref={inputFile} type="file" accept=".aph,.txt,.csv,.tsv,.opj,.opju,.org" hidden onChange={e=>{const file=e.target.files?.[0];if(file)void file.arrayBuffer().then(bytes=>actions.current.load({name:file.name,path:file.name,bytes:new Uint8Array(bytes)}));e.currentTarget.value=''}}/>
  {!launcher&&<SymbolPalette t={t} language={settings.language}/>}
  {originLoading&&!decision&&<Modal title={t(loadingLabel)} onClose={()=>originLoading.abort()} footer={<button onClick={()=>originLoading.abort()}>{t('cancel')}</button>}/>}
  {notice&&<div className="toast" role="status">{notice}</div>}
  {error&&<Modal title={t('error')} role="alertdialog" onClose={()=>setError('')} footer={<button className="primary" onClick={()=>setError('')}>{t('close')}</button>}><p>{errorMessage(error,t)}</p><details><summary>{t('details')}</summary><pre>{error}</pre></details></Modal>}
  {decision&&<DecisionDialog message={decision.message} feedback={decision.feedback} buttons={decision.buttons} onSelect={key=>{decision.resolve(key);setDecision(null)}}/>}
 </div></UiPreferencesProvider>
}
