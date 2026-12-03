import {useState} from 'react';
import {ListTree,Search} from 'lucide-react';
import type {CalculationKind} from '../../domain/model';
import {addTranslations} from '../../app/i18n';
import type {T} from '../../app/controls';
import {analysisOperations} from './AnalysisPanel';

addTranslations({uiOperationSearch:['Найти операцию','Find an operation'],uiOperationNone:['Операции не найдены','No operations found'],uiParameters:['Параметры','Parameters'],uiMethodHelp:['Метод и ограничения','Method and limitations']});

export function OperationSelect({operation,onChange,t}:{operation:CalculationKind;onChange:(kind:CalculationKind)=>void;t:T}){
 return <select className="analysis-operation" aria-label={t('operation')} title={t(operation)} value={operation} onChange={e=>onChange(e.target.value as CalculationKind)}>{analysisOperations.map(kind=><option key={kind} value={kind}>{t(kind)}</option>)}</select>;
}
export function OperationMenu({operation,onChange,onDataResults,t,canChange=true}:{operation:CalculationKind;onChange:(kind:CalculationKind)=>void;onDataResults?:()=>void;t:T;canChange?:boolean}){
 const [query,setQuery]=useState(''),matches=analysisOperations.filter(kind=>`${t(kind)} ${kind}`.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase()));
 return <>{onDataResults&&<button type="button" role="menuitem" onClick={onDataResults}><ListTree size={16}/>{t('data.results')}</button>}{canChange&&<div className="operation-search"><label><Search size={14}/><input autoFocus type="search" aria-label={t('uiOperationSearch')} placeholder={t('uiOperationSearch')} value={query} onChange={e=>setQuery(e.target.value)}/></label><div className="operation-matches">{matches.map(kind=><button type="button" role="menuitem" key={kind} aria-current={kind===operation?'true':undefined} onClick={()=>onChange(kind)}>{t(kind)}</button>)}{!matches.length&&<p role="status">{t('uiOperationNone')}</p>}</div></div>}</>;
}
