import type {XrdRadiationLine,XrdSettings} from './types';

export function validRadiationLines(value:unknown):value is XrdRadiationLine[]{
 if(!Array.isArray(value)||value.length<1||value.length>5)return false;
 const seen=new Set<number>();let max=0;
 for(const row of value){
  if(!row||typeof row!=='object'||Object.keys(row).length!==2||!Object.hasOwn(row,'wavelength_a')||!Object.hasOwn(row,'relative_intensity'))return false;
  const {wavelength_a,relative_intensity}=row as XrdRadiationLine;
  if(!Number.isFinite(wavelength_a)||wavelength_a<.1||wavelength_a>5||seen.has(wavelength_a)||!Number.isFinite(relative_intensity)||relative_intensity<=0)return false;
  seen.add(wavelength_a);max=Math.max(max,relative_intensity);
 }
 const scaled=value.map(row=>row.relative_intensity/max),total=scaled.reduce((sum,weight)=>sum+weight,0);
 return scaled.every(weight=>weight/total>0);
}

export function assertRadiationLines(s:XrdSettings):void{
 if(s.radiation_lines===undefined)return;
 if(!s.decomposition||s.profile_model!=='voigt'||s.wpd||s.layered||s.fcj_geometry!==undefined)throw new Error('XRD_RADIATION_LINES_MODE');
 if(!validRadiationLines(s.radiation_lines)||s.wavelength!==s.radiation_lines[0].wavelength_a||s.wavelength2!==null||s.ratio!==0)throw new Error('XRD_RADIATION_LINES');
}

/** Retire an explicit spectrum rather than fitting data with an implicit truncation. */
export function clearRadiationLines(s:XrdSettings):XrdSettings{
 if(s.radiation_lines===undefined)return s;
 const next={...s,wavelength:0,wavelength2:null,ratio:0};delete next.radiation_lines;return next;
}
