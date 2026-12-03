import {useId,type ReactNode} from 'react';
import {CircleAlert} from 'lucide-react';
import {translate} from '../i18n';
import {useUiPreferences} from './UiPreferences';

export function ParameterGroup({title,children,collapsible=false,open=false,invalid=false,className=''}:{title:string;children:ReactNode;collapsible?:boolean;open?:boolean;invalid?:boolean;className?:string}){
 const label=useId(),{language}=useUiPreferences(),warning=translate(language)('uiGroupWarning'),heading=<>{title}{invalid&&<CircleAlert size={14} className="parameter-group-error" aria-label={warning}><title>{warning}</title></CircleAlert>}</>;
 return collapsible?<details className={`parameter-group ${className}`} open={open||invalid||undefined} data-invalid={invalid}><summary>{heading}</summary><div className="parameter-group-body">{children}</div></details>:<section className={`parameter-group ${className}`} aria-labelledby={label}><h3 id={label}>{heading}</h3><div className="parameter-group-body">{children}</div></section>;
}
