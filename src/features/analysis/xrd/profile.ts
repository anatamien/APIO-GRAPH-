import {assertDecompositionParameters} from './decomposition';
import {assertFcjGeometry} from './fcj';
import type {XrdParameters,XrdSettings} from './types';

/** Includes every retained unshifted center for any allowed global zero shift. */
export function voigtInstrumentDomain(s:XrdSettings):[number,number]{
 if(![s.min_angle,s.max_angle,s.zero_range].every(Number.isFinite)||s.min_angle<0||s.min_angle>=s.max_angle||s.max_angle>170||s.zero_range<0||s.zero_range>1)throw new Error('XRD_PROFILE_INSTRUMENT');
 return [Math.max(0,s.min_angle-10-s.zero_range),Math.min(2*Math.asin(.999)*180/Math.PI,s.max_angle+10+s.zero_range)];
}
export function assertProfileCalibrationRange(p:XrdParameters,range:readonly [number,number]):void{
 if(p.settings.profile_model===undefined)return;
 const [lo,hi]=voigtInstrumentDomain(p.settings);
 if(lo<range[0]||hi>range[1])throw new Error('XRD_PROFILE_CALIBRATION_RANGE');
}

/** Validate the new physical branch separately; legacy coefficients retain their historical rules. */
export function assertProfileModel(p:XrdParameters):void{
 assertDecompositionParameters(p);
 if(p.settings.profile_model==='fcj-voigt'){assertFcjGeometry(p.settings.fcj_geometry);if(p.calibrationId!==undefined)throw new Error('XRD_FCJ_CALIBRATION_UNSUPPORTED')}else if(p.settings.fcj_geometry!==undefined)throw new Error('XRD_FCJ_MODE');
 if(p.settings.profile_model===undefined)return;
 if(!['voigt','split-voigt','fcj-voigt'].includes(p.settings.profile_model))throw new Error('XRD_PROFILE_MODEL');
 if(p.settings.decomposition){assertDecompositionParameters(p);if(p.settings.instrument===null)return;}
 if(!p.refinement&&!p.settings.decomposition)throw new Error('XRD_PROFILE_REQUIRES_CONTROL');
 const c=p.settings.instrument,[lo,hi]=voigtInstrumentDomain(p.settings);
 if(!Array.isArray(c)||c.length!==3||!c.every(Number.isFinite))throw new Error('XRD_PROFILE_INSTRUMENT');
 const [u,v,w]=c,ta=Math.tan(lo*Math.PI/360),tb=Math.tan(hi*Math.PI/360),values=[(u*ta+v)*ta+w,(u*tb+v)*tb+w];
 if(u>0){const t=-v/(2*u);if(t>ta&&t<tb)values.push((u*t+v)*t+w)}
 if(values.some(value=>!Number.isFinite(value)||value<0))throw new Error('XRD_PROFILE_INSTRUMENT');
}

/** Entering the physical model must not reinterpret a previously observed width. */
export function changeProfile(p:XrdParameters,mode:string):XrdParameters{
 const settings={...p.settings};
 if(mode==='voigt'||mode==='split-voigt'||mode==='fcj-voigt')settings.profile_model=mode;else delete settings.profile_model;
 if(mode==='fcj-voigt'&&p.settings.profile_model!=='fcj-voigt'){settings.instrument=null;delete settings.fcj_geometry}
 if(mode!=='fcj-voigt')delete settings.fcj_geometry;
 let refinement=p.refinement;
 if(settings.profile_model&&!refinement)refinement={version:1,algorithm:'bounded-lm-v1',overrides:[],links:[]};
 if(refinement&&mode!=='split-voigt')refinement={...refinement,overrides:refinement.overrides.filter(o=>o.id!=='global/asymmetry'),links:refinement.links.filter(l=>l.source!=='global/asymmetry'&&l.target!=='global/asymmetry')};
 return{...p,settings,...(refinement?{refinement}:{})};
}
