import {ActionButton} from '../../app/controls';
import {useParsedTable} from '../import/useParsedTable';
import '../inspector/UncertaintyEditor';
import { useEffect, useId, useMemo, useRef, useState } from 'react'
import {Plus,Copy,Trash2,SlidersHorizontal,ChevronDown} from 'lucide-react'
import type { ClipboardEvent, KeyboardEvent } from 'react'
import type { ProjectDocument } from '../../domain/model'
import { addPairs, id,schemaAtLeast } from '../../domain/model'
import { deletePoint, editPoint,editPointUncertainty } from '../../domain/commands'
import { createCoordinates,pointIndex } from '../../domain/geometry'
import { addTranslations } from '../../app/i18n'
import { parseNumber } from '../import/parser'
import type { ParseOptions } from '../import/parser'
import {Check,Panel,ContextHelp} from '../../app/controls'
import {seriesByDataset} from '../../domain/dependencies'
import {virtualRows} from './virtualRows'

addTranslations({'table.editHelp':['Редактирование ячеек','Editing cells'],
  'table.firstPoint':['Добавить первую точку','Add first point'], 'table.pasteValues':['Вставить значения','Paste values'],
  'table.addData':['Добавить данные к графику','Add data to graph'], 'table.fromFile':['Из файла','From file'], 'table.fromPaste':['Вставить таблицу','Paste a table'], 'table.fromManual':['Ввести вручную','Enter manually'],
  'table.raw':['Исходные данные','Source data'], 'table.calculated':['Расчёт · только чтение','Calculated · read-only'], 'table.properties':['Свойства выбранной серии','Selected series properties'], 'table.newX':['Новая точка X','New point X'], 'table.newY':['Новая точка Y','New point Y'], 'table.commitRow':['Добавить точку','Add point'],
  'table.emptyTitle':['Данных пока нет','No data yet'], 'table.emptyHint':['Добавьте первую точку или вставьте значения X/Y.','Add the first point or paste X/Y values.'], 'table.draftHint':['Новая серия на текущих осях. Сохранится после ввода X и Y.','A new series on the current axes. Saved after entering X and Y.'],
  'table.sortConfirm':['Сортировка изменит исходный порядок точек. Продолжить?','Sorting changes the original point order. Continue?'], 'table.copy':['Копировать таблицу','Copy table'], 'table.copyError':['Не удалось скопировать данные.','Could not copy data.'],
  'table.derivedReadOnly': ['Расчетный ряд доступен только для чтения. Измените исходные данные и пересчитайте результат.', 'Calculated data is read-only. Edit the source data and recalculate the result.'],
  'common.close': ['Закрыть', 'Close'], 'import.decimal': ['Десятичный символ', 'Decimal symbol'],
  'table.title': ['Таблица данных', 'Data table'], 'table.dataset': ['Серия / набор данных', 'Series / dataset'], 'table.noData': ['Нет данных', 'No data'],
  'table.edit': ['Изменить координату', 'Edit coordinate'], 'table.addRow': ['Добавить строку', 'Add row'], 'table.newSeries': ['Новая серия', 'New series'],
  'table.manualSeries': ['Ручные данные', 'Manual data'], 'table.duplicate': ['Дублировать строку', 'Duplicate row'], 'table.delete': ['Удалить строку', 'Delete row'],
  'table.sortX': ['Сортировать по X', 'Sort by X'], 'table.sortY': ['Сортировать по Y', 'Sort by Y'], 'table.rowCount': ['Всего строк', 'Total rows'],
  'table.editHint': ['Двойной щелчок или F2 — изменить; Enter — применить, Esc — отменить.', 'Double-click or F2 to edit; Enter applies, Esc cancels.'],
  'table.data': ['Координаты точек', 'Point coordinates'], 'table.row': ['Строка', 'Row'], 'table.selectRow': ['Выбрать строку', 'Select row'],
  'table.detachConfirm': ['Точка связана с объектами. Удалить точку и отвязать объекты с сохранением координат?', 'This point has linked objects. Delete it and detach objects at their last coordinates?'],
  'table.editError': ['Не удалось изменить строку.', 'Could not edit the row.'], 'table.paste': ['Вставить диапазон', 'Paste range'],
  'table.pastePreview': ['Предпросмотр вставки', 'Paste preview'], 'table.pasteTarget': ['Начать со строки', 'Start at row'], 'table.pasteColumn': ['Начать со столбца', 'Start at column'], 'table.pasteWholeRow': ['Укажите целое число в поле «Начать со строки».', 'Enter a whole number in Start at row.'],
  'table.pasteApply': ['Применить диапазон', 'Apply range'], 'table.pasteHint': ['Существующие точки сохранят свои идентификаторы; новые пары будут добавлены в конец.', 'Existing points keep their IDs; new pairs are appended at the end.'],
  'table.pasteColumns': ['Диапазон поддерживает столбцы X, Y, ΔX и ΔY.', 'A range supports X, Y, ΔX and ΔY numeric columns.'],
  'table.pasteOverflow': ['Два столбца можно вставить начиная с X.', 'Start at X to paste two columns.'],
  'table.pasteNeedsPairs': ['Для новых строк укажите обе координаты X и Y.', 'New rows require both X and Y coordinates.'],
  'table.skipPasteErrors': ['Пропустить ошибочные строки', 'Skip invalid rows'], 'table.pasteCount': ['Строк к вставке', 'Rows to paste'],
  'table.pasteAppended': ['Новых точек', 'New points'],
  'diagnostic.empty_value': ['Пустое числовое значение', 'Empty numeric value'], 'diagnostic.invalid_number': ['Недопустимое число', 'Invalid number'],
  'diagnostic.non_finite_number': ['Число должно быть конечным', 'Number must be finite'], 'diagnostic.column_count': ['Число колонок отличается от остальных строк', 'Column count differs from the other rows'],
  'diagnostic.ambiguous_format': ['Неоднозначный формат данных', 'Ambiguous data format'], 'diagnostic.unclosed_quote': ['Незакрытая кавычка', 'Unclosed quote'],
  'diagnostic.unexpected_quote': ['Неожиданная кавычка внутри поля', 'Unexpected quote in a field'], 'diagnostic.characters_after_quote': ['Символы после закрывающей кавычки', 'Characters after a closing quote'],
})

export interface DataTableProps {
  project: ProjectDocument
  onChange: (label: string, transform: (project: ProjectDocument) => ProjectDocument) => void
  t: (key: string) => string
  onClose: () => void
  onAddData?: (source:'file'|'text') => void
  onProperties?: (seriesId:string) => void
  initialSeriesId?:string
  initialManual?:boolean
}

type PointField='x'|'y'|'errorX'|'errorY'
const pointFields:PointField[]=['x','y','errorX','errorY']
const fieldName=(field:PointField)=>field==='errorX'?'ΔX':field==='errorY'?'ΔY':field.toUpperCase()
type Editing = { pointId: string; field: PointField; draft: string }
const rowHeight = 34
const viewportHeight = 360
const numberText = (value: number|undefined) =>value===undefined?'': Object.is(value, -0) ? '-0' : String(value)

export function DataTable({ project, onChange, t, onClose,onAddData,onProperties,initialSeriesId,initialManual=false }: DataTableProps) {
  const [seriesId, setSeriesId] = useState(initialSeriesId??project.series[0]?.id ?? '')
  const [addMenu,setAddMenu]=useState(false)
  const [newSeriesDraft,setNewSeriesDraft]=useState(initialManual)
  const [rowDraft,setRowDraft]=useState<{datasetId?:string;x:string;y:string}|null>(initialManual?{x:'',y:''}:null)
  const [showErrors,setShowErrors]=useState<boolean|null>(null)
  const [tableHeight,setTableHeight]=useState(viewportHeight)
  const [headerHeight,setHeaderHeight]=useState(rowHeight)
  const [selectedPointId, setSelectedPointId] = useState('')
  const [selectedField, setSelectedField] = useState<PointField>('x')
  const [editing, setEditing] = useState<Editing | null>(null)
  const [decimal, setDecimal] = useState<'.' | ','>('.')
  const [scrollTop, setScrollTop] = useState(0)
  const [error, setError] = useState('')
  const [pasteText, setPasteText] = useState<string | null>(null)
  const [pasteOptions, setPasteOptions] = useState<ParseOptions>({ delimiter: 'auto', decimal: 'auto', header: 'auto' })
  const [pasteRow, setPasteRow] = useState(0)
  const [pasteField, setPasteField] = useState<PointField>('x')
  const [skipPasteErrors, setSkipPasteErrors] = useState(false)
  const pasteRowErrorId=useId()
  const scroller = useRef<HTMLDivElement>(null)
  const pasteOpener = useRef<HTMLElement|null>(null)
  const series=newSeriesDraft?undefined:project.series.find(item=>item.id===seriesId)
  const dataset = newSeriesDraft?undefined:project.datasets.find(item => item.id === (series?.datasetId??(seriesId.startsWith('dataset:')?seriesId.slice(8):'')))
  const unplotted=useMemo(()=>{const curves=seriesByDataset(project.series);return project.datasets.filter(d=>!curves.has(d.id))},[project.datasets,project.series])
  const derived = dataset?.role === 'derived'
  const errorsVisible=showErrors??!!(dataset?.uncertainty||series?.uncertainty)
  const points = dataset?.points ?? []
  const indices=useMemo(()=>pointIndex(points),[points])
  const selectedIndex=indices.get(selectedPointId)
  const selected = selectedIndex===undefined?undefined:points[selectedIndex]
  const rows=virtualRows(points.length,rowHeight,tableHeight,scrollTop,headerHeight)
  const {first,last}=rows
  useEffect(()=>{const node=scroller.current;if(!node)return;const header=node.querySelector('thead');const measure=()=>{setTableHeight(node.clientHeight);setHeaderHeight(header?.getBoundingClientRect().height??rowHeight)};const observer=new ResizeObserver(measure);observer.observe(node);if(header)observer.observe(header);measure();return()=>observer.disconnect()},[])
  const revealRow=(index:number,count=points.length)=>{const node=scroller.current;if(!node)return;node.scrollTop=virtualRows(count,rowHeight,tableHeight,0,headerHeight).scrollForRow(index);setScrollTop(node.scrollTop)}
  const gridKeys=(event:KeyboardEvent<HTMLDivElement>)=>{
    const source=event.target as HTMLElement
    if(!(event.ctrlKey||event.metaKey)||!['Home','End'].includes(event.key)||source.closest('input,textarea')||!points.length)return
    event.preventDefault();event.stopPropagation()
    const grid=event.currentTarget,index=event.key==='End'?points.length-1:0
    const column=source.closest<HTMLTableCellElement>('td,th')?.cellIndex
    revealRow(index)
    if(column!==undefined)requestAnimationFrame(()=>{
      if(document.activeElement!==source&&document.activeElement!==document.body)return
      const target=grid.querySelector<HTMLTableRowElement>(`tr[aria-rowindex="${index+2}"]`)?.cells[column]?.querySelector<HTMLButtonElement>('button')
      ;(target??grid).focus({preventScroll:true})
    })
  }
  const cancelRow=()=>{setRowDraft(null);setNewSeriesDraft(false);setError('')}
  let draftValid=false
  if(rowDraft)try{parseNumber(rowDraft.x,decimal);parseNumber(rowDraft.y,decimal);draftValid=true}catch{/* Incomplete drafts never enter the document. */}
  const {table:pasted,pending:pastePending,error:pasteParseError}=useParsedTable(pasteText??'',pasteOptions)
  const pasteBadLines = useMemo(()=>new Set(pasted.diagnostics.map(item=>item.line)),[pasted])
  const pasteRows = useMemo(()=>pasted.rows.filter(row=>!pasteBadLines.has(row.line)),[pasted,pasteBadLines])
  const pasteColumns = pasted.headers.length || pasted.rows[0]?.cells.length || 0
  const pasteErrorValues=pasteRows.some(row=>row.values.some((value,i)=>pointFields[pointFields.indexOf(pasteField)+i]?.startsWith('error')&&(typeof value!=='number'||value<0)))
  const invalidPasteRow=!Number.isInteger(pasteRow)
  const pasteProblem = invalidPasteRow?'table.pasteWholeRow':pasteErrorValues?'uncertaintyNegative':pasteColumns < 1 || pasteColumns > 4 ? 'table.pasteColumns'
    : pointFields.indexOf(pasteField)+pasteColumns>4 ? 'table.pasteOverflow'
    : (pasteColumns<2||pasteField!=='x')&&pasteRow + pasteRows.length > points.length ? 'table.pasteNeedsPairs' : ''
  const canPaste = !pastePending&&!pasteParseError&&pasteRows.length > 0 && !pasted.ambiguous && !pasteProblem && (!pasted.diagnostics.length || skipPasteErrors)

  const startEditing = (pointId: string, field: PointField) => {
    if (derived) return
    const index=indices.get(pointId),point=index===undefined?undefined:points[index]
    if (!point) return
    setSelectedPointId(pointId)
    setSelectedField(field)
    setEditing({ pointId, field, draft: decimal === ',' ? numberText(point[field]).replace('.', ',') : numberText(point[field]) })
    setError('')
  }
  const commitEditing = () => {
    if (!editing || !dataset) return true
    let value: number|undefined
    const uncertainty=editing.field==='errorX'||editing.field==='errorY'
    try { value = uncertainty&&!editing.draft.trim()?undefined:parseNumber(editing.draft, decimal);if(uncertainty&&value!==undefined&&value<0){setError(t('uncertaintyNegative'));return false} }
    catch (caught) { setError(t(`diagnostic.${caught instanceof Error ? caught.message : 'invalid_number'}`)); return false }
    const targetDataset = dataset.id
    const { pointId, field } = editing
    onChange('table.edit', current => {
      const point = current.datasets.find(item => item.id === targetDataset)?.points.find(item => item.id === pointId)
      if(!point||Object.is(point[field],value))return current
      return field==='errorX'||field==='errorY'?editPointUncertainty(current,targetDataset,pointId,field==='errorX'?'x':'y',value):editPoint(current,targetDataset,pointId,{x:point.x,y:point.y,[field]:value!})
    })
    setEditing(null)
    setError('')
    return true
  }
  const editKeys = (event: KeyboardEvent<HTMLInputElement>) => {
    if ((event.ctrlKey||event.metaKey)&&!event.altKey&&!event.nativeEvent.isComposing&&event.key.toLowerCase()==='s') {
      // The project shortcut takes its snapshot after the cell's synchronous history edit.
      if(!commitEditing()){event.preventDefault();event.stopPropagation()}
      return
    }
    event.stopPropagation()
    if (event.key !== 'Escape' && event.key !== 'Enter') return
    event.preventDefault()
    const cell = event.currentTarget.closest('td')
    if (event.key === 'Escape') { setEditing(null); setError('') }
    else commitEditing()
    requestAnimationFrame(() => {
      if (document.activeElement === document.body) cell?.querySelector<HTMLButtonElement>('.cell-button')?.focus()
    })
  }
  const beginManual=()=>{setAddMenu(false);setNewSeriesDraft(true);setRowDraft({x:'',y:''});setSelectedPointId('');setEditing(null);setError('')}
  const commitRow=()=>{
    if(!rowDraft||!draftValid)return
    const xy={x:parseNumber(rowDraft.x,decimal),y:parseNumber(rowDraft.y,decimal)},pointId=id();let created=''
    onChange('table.addRow',current=>{
      if(!rowDraft.datasetId){const next=addPairs(current,[xy],`${t('table.manualSeries')} ${current.series.length+1}`,{kind:'manual'});created=next.series.at(-1)!.id;return next}
      const target=current.datasets.find(d=>d.id===rowDraft.datasetId);if(!target||target.role==='derived')return current
      const next={...current,datasets:current.datasets.map(d=>d.id===target.id?{...d,points:[...d.points,{id:pointId,...xy}]}:d)}
      return editPoint(next,target.id,pointId,xy)
    })
    if(created)setSeriesId(created);setNewSeriesDraft(false);setRowDraft(null);setSelectedPointId(created?'':pointId);setError('')
    revealRow(points.length,points.length+1)
  }
  const addRow = (duplicate = false) => {
    if (derived) return
    if(!duplicate){setRowDraft({...(dataset?{datasetId:dataset.id}:{}),x:'',y:''});setEditing(null);setError('');return}
    if (!dataset||!selected) return
    const targetDataset = dataset.id
    const pointId = id()
    const {id:_originalId,...source}=selected;void _originalId
    onChange(duplicate ? 'table.duplicate' : 'table.addRow', current => {
      const currentDataset = current.datasets.find(item => item.id === targetDataset)
      if (!currentDataset) return current
      const index = duplicate ? currentDataset.points.findIndex(point => point.id === selected?.id) + 1 : currentDataset.points.length
      const nextPoints = [...currentDataset.points.slice(0, index), { id: pointId, ...source }, ...currentDataset.points.slice(index)]
      const next = { ...current, datasets: current.datasets.map(item => item.id === targetDataset ? { ...item, points: nextPoints } : item) }
      return editPoint(next, targetDataset, pointId, source)
    })
    setSelectedPointId(pointId)
    setEditing(null)
    const index = duplicate ? points.findIndex(point => point.id === selected?.id) + 1 : points.length
    revealRow(index,points.length+1)
  }
  const removeRow = () => {
    if (derived) return
    if (!selected || !dataset) return
    const targetDataset = dataset.id
    const pointId = selected.id
    onChange('table.delete', current => {
      try { return deletePoint(current, targetDataset, pointId, false) }
      catch (caught) {
        if (caught instanceof Error && caught.message === 'POINT_HAS_LINKS') {
          const canvas=document.querySelector<HTMLElement>('.chart-host');
          return window.confirm(t('table.detachConfirm')) ? deletePoint(current, targetDataset, pointId, true, createCoordinates(current,canvas?.clientWidth??current.page.widthPx,canvas?.clientHeight??current.page.heightPx)) : current
        }
        setError(t('table.editError'))
        return current
      }
    })
    setEditing(null)
  }
  const sortRows = (field: 'x' | 'y') => {
    if (derived) return
    if (!dataset || !points.length || !window.confirm(t('table.sortConfirm'))) return
    const targetDataset = dataset.id
    onChange(field === 'x' ? 'table.sortX' : 'table.sortY', current => {
      const original = current.datasets.find(item => item.id === targetDataset)
      if (!original) return current
      const sorted = [...original.points].sort((left, right) => left[field] - right[field])
      if (sorted.every((point, index) => point.id === original.points[index].id)) return current
      const next = { ...current, datasets: current.datasets.map(item => item.id === targetDataset ? { ...item, points: sorted } : item) }
      return editPoint(next, targetDataset, sorted[0].id, sorted[0])
    })
    setEditing(null)
  }
  const closePaste = () => {
    const opener=pasteOpener.current
    pasteOpener.current=null
    setPasteText(null)
    requestAnimationFrame(()=>{
      if(document.activeElement===document.body)(opener?.isConnected?opener:scroller.current)?.focus()
    })
  }
  const openPaste = (text: string) => {
    if (derived) { setError(t('table.derivedReadOnly')); return }
    pasteOpener.current=document.activeElement instanceof HTMLElement&&document.activeElement!==document.body?document.activeElement:null
    setPasteRow(Math.max(0, points.findIndex(point => point.id === selected?.id)))
    const field=editing?.field ?? (selected ? selectedField : 'x')
    setPasteField(!errorsVisible&&(field==='errorX'||field==='errorY')?'x':field)
    setPasteText(text)
    setSkipPasteErrors(false)
    setEditing(null)
  }
  const paste = (event: ClipboardEvent<HTMLElement>) => {
    event.stopPropagation()
    const text = event.clipboardData.getData('text/plain')
    if (!text) return
    const target = event.target as HTMLElement
    if (target.tagName === 'TEXTAREA' || (target.tagName === 'INPUT' && !/[\t\r\n]/.test(text))) return
    event.preventDefault()
    openPaste(text)
  }
  const copyTable=async()=>{try{await navigator.clipboard.writeText(points.map(p=>(errorsVisible?pointFields:['x','y'] as const).map(field=>numberText(p[field])).join('\t')).join('\n'))}catch{setError(t('table.copyError'))}}
  const applyPaste = () => {
    if (!canPaste || derived) return
    const targetDataset = dataset?.id
    let created=''
    onChange('table.paste', current => {
      if (!targetDataset) {
        let next = addPairs(current,pasteRows.map(row=>({x:row.values[0]!,y:row.values[1]!,...(pasteColumns>2?{errorX:row.values[2]!}:{}),...(pasteColumns>3?{errorY:row.values[3]!}:{})})),`${t('table.manualSeries')} ${current.series.length+1}`,{kind:'clipboard'})
        if(pasteColumns>2){const d=next.datasets.at(-1)!;next={...next,schemaVersion:schemaAtLeast(next.schemaVersion,'1.3.0'),datasets:next.datasets.map(item=>item.id===d.id?{...item,uncertainty:{x:{mode:'per-point'},y:{mode:pasteColumns>3?'per-point':'none'}}}:item)}}
        created=next.series.at(-1)!.id
        return next
      }
      const original = current.datasets.find(item => item.id === targetDataset)
      if (!original) return current
      const nextPoints = [...original.points]
      for (const [offset, row] of pasteRows.entries()) {
        const position = pasteRow + offset
        const point = nextPoints[position]
        const fields=pointFields.slice(pointFields.indexOf(pasteField),pointFields.indexOf(pasteField)+pasteColumns),patch:Partial<import('../../domain/model').Point>={};for(let i=0;i<fields.length;i++){const value=row.values[i];if(typeof value!=='number'||!Number.isFinite(value)||fields[i].startsWith('error')&&value<0)throw new Error('UNCERTAINTY_INVALID');patch[fields[i]]=value}
        if(point)nextPoints[position]={...point,...patch};else nextPoints.push({id:id(),x:row.values[0]!,y:row.values[1]!,...patch})
      }
      const errorX=pointFields.indexOf(pasteField)<=2&&pointFields.indexOf(pasteField)+pasteColumns>2,errorY=pointFields.indexOf(pasteField)+pasteColumns>3
      const next = { ...current,schemaVersion:errorX||errorY?schemaAtLeast(current.schemaVersion,'1.3.0'):current.schemaVersion, datasets: current.datasets.map(item => item.id === targetDataset ? { ...item,points:nextPoints,...(errorX||errorY?{uncertainty:{x:errorX?{mode:'per-point' as const}:item.uncertainty?.x??{mode:'none' as const},y:errorY?{mode:'per-point' as const}:item.uncertainty?.y??{mode:'none' as const}}}:{})} : item) }
      return editPoint(next, targetDataset, nextPoints[pasteRow].id, nextPoints[pasteRow])
    })
    if(created)setSeriesId(created)
    setNewSeriesDraft(false)
    setRowDraft(null)
    closePaste()
  }
  const cell = (pointId: string, field: PointField, value: number|undefined, index: number) => editing?.pointId === pointId && editing.field === field
    ? <input autoFocus aria-label={`${fieldName(field)} ${index + 1}`} value={editing.draft} spellCheck={false} onFocus={event => event.target.select()} onChange={event => setEditing(previous => previous ? { ...previous, draft: event.target.value } : null)} onBlur={commitEditing} onKeyDown={editKeys} />
    : <button type="button" className="cell-button" title={numberText(value)} aria-label={`${fieldName(field)} ${index + 1}: ${numberText(value)}`} onClick={() => { setSelectedPointId(pointId); setSelectedField(field) }} onDoubleClick={() => startEditing(pointId, field)} onKeyDown={event => { if (event.key === 'F2' || event.key === 'Enter') { event.preventDefault(); event.stopPropagation(); startEditing(pointId, field) } }}>{numberText(value)}</button>

  return <Panel title={t('table.title')} t={t} role="dialog" className={`data-panel ${errorsVisible?'with-errors':''}`} bodyClassName="data-table-body" sizing={{key:'apio.panel.measurements.width',defaultWidth:520,maxWidth:960}} onClose={onClose} onPaste={paste}>
    <div className="data-context"><label className="field">{t('table.dataset')}<select title={series?.name??dataset?.name} aria-label={t('table.dataset')} value={newSeriesDraft?'draft':series?.id || (dataset?`dataset:${dataset.id}`:'')} disabled={!project.datasets.length} onChange={event => { setSeriesId(event.target.value);setShowErrors(null);cancelRow();setSelectedPointId('');setEditing(null);setScrollTop(0); if (scroller.current) scroller.current.scrollTop = 0 }}>
      {(!dataset||newSeriesDraft)&&<option value={newSeriesDraft?'draft':''}>{t(newSeriesDraft?'table.manualSeries':'table.noData')}</option>}{project.series.map(item => <option value={item.id} key={item.id}>{item.name}</option>)}{unplotted.map(d=><option key={d.id} value={`dataset:${d.id}`}>{d.name}</option>)}
    </select></label>
    <div className="data-meta"><span className="data-badge">{t(derived?'table.calculated':'table.raw')}</span><span>{t('table.rowCount')}: {points.length}</span>{onProperties&&<button type="button" className="icon-button" aria-label={t('table.properties')} title={t('table.properties')} disabled={!series} onClick={()=>series&&onProperties(series.id)}><SlidersHorizontal size={16}/></button>}</div>
    <button className="data-add-menu" type="button" aria-expanded={addMenu} onClick={()=>setAddMenu(value=>!value)}><Plus size={16}/>{t('table.addData')}<ChevronDown size={14}/></button>
    {addMenu&&<div className="data-add-options" role="group" aria-label={t('table.addData')}><button type="button" onClick={()=>onAddData?.('file')}>{t('table.fromFile')}</button><button type="button" onClick={()=>onAddData?.('text')}>{t('table.fromPaste')}</button><button type="button" onClick={beginManual}>{t('table.fromManual')}</button></div>}
    </div>
    <div className="data-row-actions" role="group" aria-label={t('table.data')}><button type="button" className="primary" disabled={derived} onClick={() => addRow()}><Plus size={16}/>{t('table.addRow')}</button><button type="button" className="icon-button" aria-label={t('table.duplicate')} title={t('table.duplicate')} disabled={!selected || derived} onClick={() => addRow(true)}><Copy size={16}/></button><button type="button" className="icon-button" aria-label={t('table.delete')} title={t('table.delete')} disabled={!selected || derived} onClick={removeRow}><Trash2 size={16}/></button><button type="button" className="icon-button" aria-label={t('table.copy')} title={t('table.copy')} disabled={!points.length} onClick={()=>void copyTable()}><Copy size={16}/></button></div>
    <div className="data-commands"><button type="button" disabled={derived} onClick={() => openPaste('')}>{t('table.paste')}</button><button type="button" title={t('table.sortConfirm')} disabled={!points.length || derived} onClick={() => sortRows('x')}>{t('table.sortX')}</button><button type="button" title={t('table.sortConfirm')} disabled={!points.length || derived} onClick={() => sortRows('y')}>{t('table.sortY')}</button><label className="data-decimal" title={t('import.decimal')}><select aria-label={t('import.decimal')} value={decimal} onChange={event => { setDecimal(event.target.value as '.' | ','); setEditing(null); setError('') }}><option value=".">.</option><option value=",">,</option></select></label></div>
    <Check label={t('uncertaintySource')} value={errorsVisible} onChange={setShowErrors}/>
    {derived ? <p className="muted data-help">{t('table.derivedReadOnly')}</p>:<ContextHelp label={t('table.editHelp')}>{t('table.editHint')}</ContextHelp>}
    {rowDraft&&<div className="data-row-draft" onKeyDown={e=>{if(e.key==='Escape'){e.preventDefault();e.stopPropagation();cancelRow()}if(e.key==='Enter'){e.preventDefault();e.stopPropagation();commitRow()}}}>{newSeriesDraft&&<small className="muted">{t('table.draftHint')}</small>}<div className="draft-coordinates"><label className="field">X<input autoFocus aria-label={t('table.newX')} value={rowDraft.x} spellCheck={false} onChange={e=>setRowDraft({...rowDraft,x:e.target.value})}/></label><label className="field">Y<input aria-label={t('table.newY')} value={rowDraft.y} spellCheck={false} onChange={e=>setRowDraft({...rowDraft,y:e.target.value})}/></label></div><div className="row"><button type="button" onClick={cancelRow}>{t('cancel')}</button><button type="button" className="primary" disabled={!draftValid} onClick={commitRow}>{t('table.commitRow')}</button></div></div>}
    {error && <p className="error" role="alert">{error}</p>}
    <div ref={scroller} className="table-scroll data-grid" tabIndex={0} aria-label={t('table.data')} onScroll={event => setScrollTop(event.currentTarget.scrollTop)} onKeyDown={gridKeys}>
      <table aria-label={t('table.data')} aria-rowcount={points.length + 1} style={{ minWidth:'100%', width:`calc(${errorsVisible?4:2} * (25ch + 12px) + 60px)`, tableLayout:'fixed' }}><thead style={{ position: 'sticky', top: 0, zIndex: 1 }}><tr style={{ height: rowHeight }}><th style={{ width: 66 }}>{t('table.row')}</th><th>X</th><th>Y</th>{errorsVisible&&<><th>ΔX</th><th>ΔY</th></>}</tr></thead><tbody style={{transform:rows.shift?`translateY(${rows.shift}px)`:undefined}}>
        {rows.before > 0 && <tr aria-hidden="true" style={{ height: rows.before }}><td colSpan={errorsVisible?5:3} style={{ padding: 0, border: 0 }} /></tr>}
        {points.slice(first, last).map((point, offset) => {
          const index = first + offset
          return <tr key={point.id} data-point-id={point.id} aria-rowindex={index + 2} aria-selected={selected?.id === point.id} style={{ height: rowHeight }} className={selected?.id === point.id ? 'selected-row' : undefined}><th scope="row"><button type="button" aria-label={`${t('table.selectRow')} ${index + 1}`} onClick={() => setSelectedPointId(point.id)} title={`${t('table.selectRow')} ${index + 1}`}>{index + 1}</button></th><td>{cell(point.id, 'x', point.x, index)}</td><td>{cell(point.id, 'y', point.y, index)}</td>{errorsVisible&&<><td>{cell(point.id,'errorX',point.errorX,index)}</td><td>{cell(point.id,'errorY',point.errorY,index)}</td></>}</tr>
        })}
        {rows.after > 0 && <tr aria-hidden="true" style={{ height: rows.after }}><td colSpan={errorsVisible?5:3} style={{ padding: 0, border: 0 }} /></tr>}
      </tbody></table>
      {!points.length && !rowDraft&&<div className="data-empty"><strong>{t('table.emptyTitle')}</strong><p>{t('table.emptyHint')}</p><button type="button" onClick={()=>addRow()}>{t('table.firstPoint')}</button><button type="button" onClick={()=>openPaste('')}>{t('table.pasteValues')}</button></div>}
    </div>
    {pasteText !== null && <Panel title={t('table.pastePreview')} t={t} role="dialog" className="paste-panel" fullPage onClose={closePaste} onEscape={()=>{closePaste();return true}} footer={<div className="row"><button type="button" onClick={closePaste}>{t('cancel')}</button><ActionButton type="button" className="primary" disabled={!canPaste} onClick={applyPaste}>{t('table.pasteApply')}</ActionButton></div>}>
      <label className="field">{t('sourceText')}<textarea autoFocus aria-label={t('sourceText')} value={pasteText} rows={4} onKeyDown={event=>{if(event.key==='Escape'&&!event.nativeEvent.isComposing&&!event.altKey&&!event.ctrlKey&&!event.metaKey&&!event.shiftKey){event.preventDefault();event.stopPropagation();closePaste()}}} onChange={event => { setPasteText(event.target.value); setSkipPasteErrors(false) }} /></label>
      <div className="fields"><label className="field">{t('delimiter')}<select aria-label={t('delimiter')} value={pasteOptions.delimiter} onChange={event => { setPasteOptions(previous => ({ ...previous, delimiter: event.target.value as ParseOptions['delimiter'] })); setSkipPasteErrors(false) }}><option value="auto">{t('auto')}</option><option value="tab">{t('tab')}</option><option value="space">{t('space')}</option><option value=",">,</option><option value=";">;</option></select></label>
        <label className="field">{t('decimal')}<select aria-label={t('decimal')} value={pasteOptions.decimal} onChange={event => { setPasteOptions(previous => ({ ...previous, decimal: event.target.value as ParseOptions['decimal'] })); setSkipPasteErrors(false) }}><option value="auto">{t('auto')}</option><option value=".">.</option><option value=",">,</option></select></label>
        <label className="field">{t('table.pasteTarget')}<input type="number" min={1} max={points.length + 1} aria-invalid={invalidPasteRow||undefined} aria-describedby={invalidPasteRow?pasteRowErrorId:undefined} value={pasteRow + 1} onChange={event => setPasteRow(Math.max(0, Math.min(points.length, (Number(event.target.value) || 1) - 1)))} /></label>
        <label className="field">{t('table.pasteColumn')}<select aria-label={t('table.pasteColumn')} value={pasteField} onChange={event => setPasteField(event.target.value as PointField)}><option value="x">X</option><option value="y">Y</option><option value="errorX">ΔX</option><option value="errorY">ΔY</option></select></label>
      </div>{invalidPasteRow&&<p id={pasteRowErrorId} className="error" role="alert">{t('table.pasteWholeRow')}</p>}<p className="muted">{t('table.pasteHint')}</p><p aria-live="polite">{t('table.pasteCount')}: {pasteRows.length} · {t('table.pasteAppended')}: {invalidPasteRow?0:Math.max(0, pasteRow + pasteRows.length - points.length)}</p>
      <div className="table-scroll" style={{ maxHeight: 180, overflow: 'auto' }}><table aria-label={t('preview')}><thead><tr><th>{t('row')}</th>{Array.from({length:pasteColumns},(_,index)=>pointFields[pointFields.indexOf(pasteField)+index]).map((field,index)=><th key={index}>{field?fieldName(field):'—'}</th>)}</tr></thead><tbody>{pasted.rows.slice(0, 100).map(row => <tr key={row.line} className={pasteBadLines.has(row.line) ? 'invalid-row' : undefined}><th>{row.line}</th>{row.cells.map((value, index) => <td key={index}>{value}</td>)}</tr>)}</tbody></table></div>
      {pastePending&&<p role="status">{t('import.parsing')}</p>}{pasteParseError&&<p role="alert">{t('import.parseFailure')}</p>}
      {!invalidPasteRow && !pastePending && !!pasteText.trim() && pasteProblem && <p className="error" role="alert">{t(pasteProblem)}</p>}
      {pasted.diagnostics.length > 0 && <div className="error" role="alert"><p>{t('reported')}: {pasted.diagnostics.length}</p><ul>{pasted.diagnostics.slice(0, 100).map((diagnostic, index) => <li key={index}>{t('row')} {diagnostic.line}, {t('column')} {diagnostic.column}: {t(`diagnostic.${diagnostic.code}`)} <code>{diagnostic.raw}</code></li>)}</ul></div>}
      {pasted.diagnostics.length > 0 && !pasted.ambiguous && <Check label={`${t('table.skipPasteErrors')} (${pasteBadLines.size})`} value={skipPasteErrors} onChange={setSkipPasteErrors}/>}
    </Panel>}
  </Panel>
}
export default DataTable
