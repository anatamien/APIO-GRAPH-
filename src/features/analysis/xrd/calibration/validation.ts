import type {Calculation,Dataset,ProjectDocument} from '../../../../domain/model';
import type {CalibrationRequest,CalibrationResult,Triple} from './types';
const finite=(v:unknown):v is number=>typeof v==='number'&&Number.isFinite(v);
function fail(code='XRD_CALIBRATION_RECORD'):never{throw new Error(code)}
const near=(a:number,b:number)=>finite(a)&&finite(b)&&Math.abs(a-b)<=1e-10*Math.max(1e-8,Math.abs(a),Math.abs(b));
const agree=(a:number,b:number,roundoff=0)=>{if(!near(a,b)&&(!finite(a)||!finite(b)||Math.abs(a-b)>roundoff))fail()};
export const basis=(angle:number):Triple=>{const t=Math.tan(angle*Math.PI/360);return[t*t,t,1]};
export const caglioti=(c:Triple,angle:number)=>{const t=Math.tan(angle*Math.PI/360);return(c[0]*t+c[1])*t+c[2]};
export function assertPolynomial(c:Triple,range:readonly number[],positive:boolean){
 if(!Array.isArray(c)||c.length!==3||!c.every(finite)||range.length!==2||!range.every(finite)||range[0]<=0||range[1]>170||range[0]>=range[1])fail();
 const values=[caglioti(c,range[0]),caglioti(c,range[1])],a=Math.tan(range[0]*Math.PI/360),b=Math.tan(range[1]*Math.PI/360),vertex=-c[1]/(2*c[0]);
 if(c[0]>0&&vertex>a&&vertex<b)values.push((c[0]*vertex+c[1])*vertex+c[2]);
 if(values.some(v=>!finite(v)||(positive?v<=0:v<0)))fail('XRD_CALIBRATION_VARIANCE');
}
export function assertCalibrationRequest(r:CalibrationRequest){
 if(!r||r.version!==1||r.geometry!=='bragg-brentano-symmetric'||!finite(r.wavelength)||r.wavelength<.1||r.wavelength>5||!finite(r.tolerance)||r.tolerance<=0||r.tolerance>1||typeof r.squared_input!=='boolean'||!['specified','negligible'].includes(r.specimen_assumption))fail('XRD_CALIBRATION_INPUT');
 if([r.standard,r.reference_source,r.instrument,r.conditions].some(s=>typeof s!=='string'||!s.trim()||[...s].length>1000))fail('XRD_CALIBRATION_METADATA');
 const o=r.observations;
 if(!Array.isArray(o)||o.length<8||o.length>512||o.some((v,i)=>!v||typeof v.id!=='string'||!v.id||new TextEncoder().encode(v.id).length>128||!finite(v.angle)||v.angle<=0||v.angle>170||i>0&&v.angle<=o[i-1].angle||!finite(v.value)||v.value<=0||v.sigma!==null&&(!finite(v.sigma)||v.sigma<=0))||new Set(o.map(v=>v.id)).size!==o.length)fail('XRD_CALIBRATION_INPUT');
 if(!Array.isArray(r.holdout_ids)||r.holdout_ids.length<2||o.length-r.holdout_ids.length<6||new Set(r.holdout_ids).size!==r.holdout_ids.length||r.holdout_ids.some(id=>!o.some(v=>v.id===id)))fail('XRD_CALIBRATION_HOLDOUT');
 if(o.some(v=>v.sigma===null)!==o.every(v=>v.sigma===null))fail('XRD_CALIBRATION_SIGMA');
 assertPolynomial(r.reference,[o[0].angle,o.at(-1)!.angle],false);
 if(r.specimen_assumption==='negligible'&&r.reference.some(v=>v!==0))fail('XRD_CALIBRATION_REFERENCE');
 for(const v of o){const y=r.squared_input?v.value:v.value*v.value,sigma=v.sigma===null?null:r.squared_input?v.sigma:2*v.value*v.sigma;
  if(!finite(y)||y>400||y-caglioti(r.reference,v.angle)<=0)fail('XRD_CALIBRATION_WIDTH');
  if(sigma!==null&&(!finite(sigma)||!finite(sigma*sigma)||sigma*sigma<=0))fail('XRD_CALIBRATION_SIGMA');
  if(!r.squared_input&&v.sigma!==null&&v.sigma/v.value>.1)fail('XRD_CALIBRATION_SIGMA_APPROX');
 }
}
export function sameRequest(a:CalibrationRequest,b:CalibrationRequest){
 const fields=['version','squared_input','standard','reference_source','instrument','conditions','specimen_assumption','wavelength','geometry','tolerance'] as const;
 return fields.every(k=>a[k]===b[k])&&a.reference.every((v,i)=>v===b.reference[i])&&a.holdout_ids.length===b.holdout_ids.length&&new Set(a.holdout_ids).size===b.holdout_ids.length&&a.holdout_ids.every(id=>b.holdout_ids.includes(id))&&a.observations.length===b.observations.length&&a.observations.every((v,i)=>{const o=b.observations[i];return v.id===o.id&&v.angle===o.angle&&v.value===o.value&&v.sigma===o.sigma});
}
export function calibrationCurve(r:CalibrationResult){return r.request.observations.filter(o=>o.angle>=r.range[0]&&o.angle<=r.range[1]).map(o=>{const y=caglioti(r.coefficients,o.angle);return{x:o.angle,y:r.request.squared_input?y:Math.sqrt(y)}})}
/** One-sided Jacobi on the actual weighted, column-normalized N×3 design.
 * Avoid normal-equation eigenvalues: squaring its condition loses narrow-angle rank. */
function designCondition(q:CalibrationRequest){
 const train=q.observations.filter(o=>!q.holdout_ids.includes(o.id)),sigmas=train.map(o=>o.sigma===null?1:q.squared_input?o.sigma:2*o.value*o.sigma),minimum=Math.min(...sigmas);
 const a=train.map((o,i)=>basis(o.angle).map(v=>v*minimum/sigmas[i])),scales=[0,1,2].map(j=>Math.hypot(...a.map(row=>row[j])));
 for(const row of a)for(let j=0;j<3;j++)row[j]/=scales[j];
 for(let sweep=0;sweep<40;sweep++){
  let changed=false;
  for(const [p,r] of [[0,1],[0,2],[1,2]]){
   let alpha=0,beta=0,gamma=0;for(const row of a){alpha+=row[p]*row[p];beta+=row[r]*row[r];gamma+=row[p]*row[r]}
   if(Math.abs(gamma)<=8*Number.EPSILON*Math.sqrt(alpha*beta))continue;
   const tau=(beta-alpha)/(2*gamma),t=(tau>=0?1:-1)/(Math.abs(tau)+Math.hypot(1,tau)),c=1/Math.hypot(1,t),s=c*t;
   for(const row of a){const x=row[p],y=row[r];row[p]=c*x-s*y;row[r]=s*x+c*y}changed=true;
  }
  if(!changed)break;
 }
 const singular=[0,1,2].map(j=>Math.hypot(...a.map(row=>row[j]))).sort((a,b)=>b-a);
 return{rank:singular.filter(v=>v>singular[0]*1e-12).length,condition:singular[0]/singular[2]};
}
export function assertCalibrationResult(r:CalibrationResult){
 if(!r||r.version!==1||r.method!=='gaussian-caglioti-v1'||r.engine_version!=='apio-xrd-calibration-1')fail();
 assertCalibrationRequest(r.request);const q=r.request,held=new Set(q.holdout_ids),train=q.observations.filter(o=>!held.has(o.id)),known=train[0].sigma!==null;
 if(r.training_count!==train.length||r.holdout_count!==held.size||r.degrees_of_freedom!==train.length-3||r.rank!==3||!finite(r.condition)||r.condition<1||r.condition>1e8||r.range[0]!==train[0].angle||r.range[1]!==train.at(-1)!.angle||!Array.isArray(r.rows)||r.rows.length!==q.observations.length||!finite(r.training_sse)||r.training_sse<0||!/^[a-f0-9]{64}$/.test(r.source_sha256)||!Array.isArray(r.notes)||r.notes.length>32||r.notes.some(s=>typeof s!=='string'||s.length>4000))fail();
 const design=designCondition(q);if(design.rank!==3||!finite(design.condition)||design.condition>1e8||Math.abs(r.condition-design.condition)>1e-5*design.condition)fail('XRD_CALIBRATION_IDENTIFIABILITY');
 assertPolynomial(r.coefficients,r.range,true);
 if(r.covariance_model!==(known?q.squared_input?'known-sigma-linear':'delta-method':'residual-estimate'))fail();
 const cov=r.covariance;if(known&&!cov)fail();
 if(cov){if(!Array.isArray(cov)||cov.length!==3||cov.some(v=>!Array.isArray(v)||v.length!==3||!v.every(finite))||cov.some((v,i)=>v[i]<=0||v.some((a,j)=>!near(a,cov[j][i]))))fail();
  // Positive definite on a correlation scale; no units-dependent determinant threshold.
  const c=cov.map((v,i)=>v.map((a,j)=>a/Math.sqrt(cov[i][i])/Math.sqrt(cov[j][j]))),minor=1-c[0][1]**2,det=1+2*c[0][1]*c[0][2]*c[1][2]-c[0][1]**2-c[0][2]**2-c[1][2]**2;
  if(minor<=0||det<=-1e-12)fail();
 }
 const sigmaOf=(o:CalibrationRequest['observations'][number])=>o.sigma===null?1:q.squared_input?o.sigma:2*o.value*o.sigma,minSigma=Math.min(...train.map(sigmaOf));
 let sse=0,rms=0,maxZ=0,maxZRoundoff=0,within=true;const sums=[0,0,0],magnitudes=[0,0,0];
 for(const [i,o] of q.observations.entries()){
  const row=r.rows[i],x=basis(o.angle),observed=q.squared_input?o.value:o.value*o.value,reference=caglioti(q.reference,o.angle),y=observed-reference,predicted=caglioti(r.coefficients,o.angle),residual=y-predicted,sigma=o.sigma===null?null:q.squared_input?o.sigma:2*o.value*o.sigma;
  if(!row||row.id!==o.id||row.angle!==o.angle||row.role!==(held.has(o.id)?'holdout':'training'))fail();
  agree(row.observed_squared,observed);agree(row.reference_squared,reference);agree(row.instrument_squared,y);agree(row.predicted_squared,predicted);const roundoff=32*Number.EPSILON*(Math.abs(y)+Math.abs(predicted));agree(row.residual,residual,roundoff);
  let z:number|null=null;if(sigma!==null){const variance=cov?x.reduce((s,a,j)=>s+x.reduce((v,b,k)=>v+a*cov[j][k]*b,0),0):0;z=residual/Math.sqrt(sigma*sigma+Math.max(0,variance));if(row.standardized===null)fail();agree(row.standardized,z,roundoff/Math.sqrt(sigma*sigma+Math.max(0,variance)));maxZRoundoff=Math.max(maxZRoundoff,roundoff/Math.sqrt(sigma*sigma+Math.max(0,variance)))}else if(row.standardized!==null)fail();
  if(held.has(o.id)){rms+=(residual/y)**2;maxZ=Math.max(maxZ,Math.abs(z??0));within&&=o.angle>=r.range[0]&&o.angle<=r.range[1]}
  else{sse+=(residual/(sigma??1))**2;for(let j=0;j<3;j++){const w=(minSigma/(sigma??1))**2;sums[j]+=x[j]*w*residual;magnitudes[j]+=Math.abs(x[j]*w*y)}}
 }
 agree(r.training_sse,sse);if(sums.some((v,i)=>Math.abs(v)>5e-8*Math.max(1e-20,magnitudes[i])))fail();
 const magnitude=train.reduce((s,o)=>s+((q.squared_input?o.value:o.value*o.value)-caglioti(q.reference,o.angle))**2,0),needCov=known||sse>magnitude*1e-24;
 if(Boolean(cov)!==needCov)fail();
 if(cov){
  const scales=[0,1,2].map(j=>Math.hypot(...train.map(o=>basis(o.angle)[j]*minSigma/sigmaOf(o)))),factor=known?minSigma*minSigma:sse/(train.length-3),info=[0,1,2].map(j=>[0,1,2].map(k=>train.reduce((sum,o)=>{const b=basis(o.angle),w=minSigma/sigmaOf(o);return sum+b[j]*w/scales[j]*(b[k]*w/scales[k])},0))),normalized=cov.map((v,i)=>v.map((a,j)=>a*scales[i]*scales[j]/factor));
  const tolerance=Math.min(.01,Math.max(1e-7,64*Number.EPSILON*r.condition*r.condition));
  for(let i=0;i<3;i++)for(let j=0;j<3;j++){const v=info[i].reduce((sum,a,k)=>sum+a*normalized[k][j],0);if(!finite(v)||Math.abs(v-(i===j?1:0))>tolerance)fail()}
 }
 const v=r.validation,relative=Math.sqrt(rms/held.size);if(!v||v.kind!=='held-out-widths'||v.within_range!==within||v.passed!==(within&&v.relative_rms<=q.tolerance&&(!known||v.maximum_standardized!==null&&v.maximum_standardized<=3)))fail();agree(v.relative_rms,relative,64*Number.EPSILON);
 if(known){if(v.maximum_standardized===null)fail();agree(v.maximum_standardized,maxZ,maxZRoundoff)}else if(v.maximum_standardized!==null)fail();
}
export function validateCalibrationCalculation(c:Calculation,datasets:Map<string,Dataset>,previous?:ProjectDocument):string[]{
 if(c.kind!=='xrd-calibration')return c.data?.xrdCalibration?['XRD_CALIBRATION_OWNER']:[];
 try{
  if(c.algorithmVersion!==1||c.sourceDatasetIds.length!==1||!c.resultDatasetId||c.status==='valid'&&!c.data?.xrdCalibration)fail();
  const r=c.data?.xrdCalibration;if(!r)return[];
  if(c.summary.n!==r.rows.length||c.summary.trainingCount!==r.training_count||c.summary.holdoutCount!==r.holdout_count||c.summary.relativeRms!==r.validation.relative_rms||c.summary.check!==(r.validation.passed?'passed':'failed'))fail();
  const source=datasets.get(c.sourceDatasetIds[0]),result=datasets.get(c.resultDatasetId),old=previous?.calculations.find(v=>v.id===c.id);
  const same=old?.parameters===c.parameters&&old?.data===c.data&&previous?.datasets.find(d=>d.id===c.resultDatasetId)?.points===result?.points;
  if(!same){assertCalibrationResult(r);
   const {observations:_,...params}=r.request;void _;
   if(Object.entries(params).some(([k,v])=>Array.isArray(v)?JSON.stringify(c.parameters[k])!==JSON.stringify(v):c.parameters[k]!==v)||c.parameters.use_uncertainty!==r.request.observations.every(o=>o.sigma!==null))fail();
   const curve=calibrationCurve(r);if(!result||curve.length!==result.points.length||curve.some((o,i)=>o.x!==result.points[i].x||!near(o.y,result.points[i].y)))fail();
  }
  if(c.status==='valid'&&(!same||previous?.datasets.find(d=>d.id===c.sourceDatasetIds[0])!==source)){
   if(!source||source.points.length!==r.request.observations.length||source.points.some((v,i)=>{const o=r.request.observations[i],u=source.uncertainty?.y,sigma=c.parameters.use_uncertainty?(u?.mode==='constant'?u.value:u?.mode==='per-point'?v.errorY:undefined):null;return v.id!==o.id||v.x!==o.angle||v.y!==o.value||sigma!==o.sigma}))fail('XRD_CALIBRATION_SOURCE');
  }
  return[];
 }catch(error){return[`/calculations/${c.id}: ${error instanceof Error?error.message:'XRD_CALIBRATION_RECORD'}`]}
}
