export interface XrdFcjGeometry {
 model:'parallel-rectangular';radius_mm:number;sample_height_mm:number;detector_height_mm:number;
}
/** Full axial heights in mm; the kernel uses half-height/radius ratios. */
export function assertFcjGeometry(g:XrdFcjGeometry|undefined):void{
 if(!g||g.model!=='parallel-rectangular'||Object.keys(g).some(k=>!['model','radius_mm','sample_height_mm','detector_height_mm'].includes(k))||![g.radius_mm,g.sample_height_mm,g.detector_height_mm].every(v=>typeof v==='number'&&Number.isFinite(v))||g.radius_mm<=0||g.sample_height_mm<0||g.detector_height_mm<0)throw new Error('XRD_FCJ_GEOMETRY');
 const s=.5*(g.sample_height_mm/g.radius_mm),h=.5*(g.detector_height_mm/g.radius_mm);
 if(!Number.isFinite(s+h)||s+h>.05)throw new Error('XRD_FCJ_GEOMETRY');
}
