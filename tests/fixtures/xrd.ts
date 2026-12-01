import {addPairs,createProject} from '../../src/domain/model';
import {initialXrdSettings,type XrdParameters,type XrdResult} from '../../src/features/analysis/xrd/types';
export const syntheticCif=`data_synthetic_carbon
_cell_length_a 5
_cell_length_b 5
_cell_length_c 5
_cell_angle_alpha 90
_cell_angle_beta 90
_cell_angle_gamma 90
_symmetry_space_group_name_H-M 'P m -3 m'
_symmetry_Int_Tables_number 221
loop_
_space_group_symop_operation_xyz
'x,y,z'
loop_
_atom_site_label
_atom_site_type_symbol
_atom_site_fract_x
_atom_site_fract_y
_atom_site_fract_z
_atom_site_occupancy
_atom_site_B_iso_or_equiv
C1 C 0 0 0 1 0
`;
/** Hypothetical simple-cubic carbon, independent Gaussian profile generator.
 * It is a synthetic numerical reference, not a measured material. */
export function syntheticDiffraction(){
 const multiplicity=new Map<number,number>();
 for(let h=-5;h<=5;h++)for(let k=-5;k<=5;k++)for(let l=-5;l<=5;l++){const n=h*h+k*k+l*l;if(n>0&&n<=12)multiplicity.set(n,(multiplicity.get(n)??0)+1)}
 const peaks=[...multiplicity].map(([n,m])=>{const theta=Math.asin(1.5406*Math.sqrt(n)/10),center=2*theta*180/Math.PI,s2=n/100;
  const factor=2.31*Math.exp(-20.8439*s2)+1.02*Math.exp(-10.2075*s2)+1.5886*Math.exp(-.5687*s2)+.865*Math.exp(-51.6512*s2)+.2156;
  return{center,sigma:.35/Math.cos(theta)/2.354820045,area:.1*m*factor*factor*(1+Math.cos(2*theta)**2)/(Math.sin(theta)**2*Math.cos(theta))};});
 return Array.from({length:1201},(_,i)=>{const x=10+i*.05;let y=50;for(const p of peaks)y+=p.area/(Math.sqrt(2*Math.PI)*p.sigma)*Math.exp(-.5*((x-p.center)/p.sigma)**2);return{x,y}});
}
export function xrdFixture(){
 const p=addPairs(createProject(),Array.from({length:80},(_,i)=>({x:10+i*.1,y:50+Math.sin(i/8),errorY:2})),'Synthetic observations');
 p.axes.x.label='2θ';p.axes.x.unit='°';p.axes.y.label='Intensity';p.axes.y.unit='counts';
 const settings={...initialXrdSettings(),min_angle:10,max_angle:17.9,wavelength:1.5406,wpd:true},parameters:XrdParameters={phases:[{id:'reference',name:'Synthetic cubic reference',text:syntheticCif}],settings,weightMode:'counting'};
 const x=p.datasets[0].points.map(p=>p.x),observed=p.datasets[0].points.map(p=>p.y),calculated=observed.map(y=>y-.1),background=x.map(()=>50),residual=x.map(()=>.1);
 const phase={name:'Synthetic cubic reference',cif:'reference.cif',space_group:'P m -3 m',cell:{a:5,b:5,c:5,alpha:90,beta:90,gamma:90},cell_sigma:[null,null,null,null,null,null],volume_a3:125,size_a:80,size_sigma_a:null,size_001_a:null,size_001_sigma_a:null,weight_pct:100,active:true,weight_sigma_pp:null,weight_background_shift_pp:0,weight_nearby_fit_range_pct:[100,100] as [number,number],cif_diagnostics:[]};
 const result:XrdResult={engine_version:'test-fixture',x,observed,calculated,background,residual,weights:observed.map(y=>1/y),contributions:[{phase_id:'reference',name:phase.name,values:observed.map(y=>y-50)}],phases:[phase],rwp_pct:.2,zero_shift_deg:0,notes:['Synthetic UI fixture; numerical engine is tested separately.'],composition_sensitive:false,background_diagnostics:null,elapsed_ms:1,wpd:{summary:{rwp_pct:.1,cif_rwp_pct:.2,zero_shift_deg:0,fwhm_reference_angles_deg:[10,30,60],starts:3,asymmetric:true,phases:[{name:phase.name,cell:phase.cell,apparent_size_a:80,fwhm_at_2theta_deg:[.2,.25,.3],active_lines:1,reached_bound:false}],reflections:[{phase:0,hkl:[1,0,0],two_theta_deg:17.72,fwhm_deg:.2,scherrer_apparent_a:80,integrated_intensity:10}]},profile:observed.slice(),background:background.slice(),residual:x.map(()=>0)}};
 return{project:p,parameters,result};
}
