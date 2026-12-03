export const DEFAULT_PANEL_WIDTH=348;
export const MIN_PANEL_WIDTH=320;
export const MAX_PANEL_WIDTH=520;
const key='apio.panel.width';
export interface PanelSizing {key:string;defaultWidth:number;maxWidth:number}

export function readPanelWidth(policy?:PanelSizing):number{
 const fallback=policy?.defaultWidth??DEFAULT_PANEL_WIDTH,max=policy?.maxWidth??MAX_PANEL_WIDTH;
 try{const value=Number(localStorage.getItem(policy?.key??key));return Number.isFinite(value)&&value>=MIN_PANEL_WIDTH&&value<=max?value:fallback}catch{return fallback}
}
export function savePanelWidth(value:number,policy?:PanelSizing){
 try{localStorage.setItem(policy?.key??key,String(Math.round(Math.max(MIN_PANEL_WIDTH,Math.min(policy?.maxWidth??MAX_PANEL_WIDTH,value)))))}catch{/* A local view preference must not block editing. */}
}
