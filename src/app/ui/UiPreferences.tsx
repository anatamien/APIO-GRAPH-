import {createContext,useContext,useMemo,type ReactNode} from 'react';
import type {Settings} from '../../features/settings/store';
import {addTranslations} from '../i18n';

addTranslations({uiMixed:['Разное','Mixed'],uiGroupWarning:['Требуется внимание','Needs attention']});
const Context=createContext({language:'ru' as Settings['language'],fontSize:13});

/** Local UI preferences are independent of project commands and chart rendering. */
export function UiPreferencesProvider({settings,children}:{settings:Pick<Settings,'language'|'density'|'largeUI'>;children:ReactNode}){
 const value=useMemo(()=>({language:settings.language,fontSize:settings.largeUI?15:settings.density==='standard'?14:13}),[settings.language,settings.density,settings.largeUI]);
 return <Context value={value}>{children}</Context>;
}
export const useUiPreferences=()=>useContext(Context);
