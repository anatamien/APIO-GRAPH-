import {useId,type ReactNode} from 'react';
import {CircleHelp} from 'lucide-react';

/** Local disclosure retains keyboard access without adding a modal or hiding warnings. */
export function ContextHelp({label,children}:{label:string;children:ReactNode}){
 const id=useId();
 return <details className="context-help" onKeyDown={e=>{if(e.key==='Escape'){e.preventDefault();e.stopPropagation();e.currentTarget.open=false;e.currentTarget.querySelector('summary')?.focus()}}}><summary aria-controls={id}><CircleHelp size={14}/><span>{label}</span></summary><div id={id} className="context-help-body">{children}</div></details>;
}
