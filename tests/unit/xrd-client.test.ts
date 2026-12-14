import {it,expect,vi} from 'vitest';
const native=vi.hoisted(()=>({started:[] as string[],requests:[] as unknown[],release:null as null|(()=>void),gate:null as Promise<void>|null}));
vi.mock('@tauri-apps/api/core',()=>({isTauri:()=>true,invoke:async(command:string,args:{requestId:string;request?:unknown})=>{
 if(command==='xrd_start'){native.started.push(args.requestId);native.requests.push(args.request);return}
 if(command==='xrd_poll')return{status:'running',stage:'phases',error:null};
 if(command==='xrd_cancel'&&native.gate)await native.gate;
}}));
import {XrdClient} from '../../src/features/analysis/xrd/client';
import {initialXrdSettings} from '../../src/features/analysis/xrd/types';

it('waits for the owned worker to stop before another client starts an inspection or fit',async()=>{
 const first=new XrdClient(),second=new XrdClient(),request={action:'parameters' as const,phases:[],settings:initialXrdSettings()};
 const outcome=first.run(request).then(()=>null,e=>e as Error);
 await vi.waitFor(()=>expect(native.started).toHaveLength(1));
 native.gate=new Promise<void>(resolve=>{native.release=resolve});first.cancel();
 const next=second.run(request).then(()=>null,e=>e as Error);
 try{
  await new Promise(resolve=>setTimeout(resolve,30));expect(native.started).toHaveLength(1);
 }finally{native.release?.();native.gate=null;}
 await vi.waitFor(()=>expect(native.started).toHaveLength(2));second.cancel();
 expect((await outcome)?.name).toBe('AbortError');expect((await next)?.name).toBe('AbortError');
});

it('preserves explicit FCJ dimensions as exact decimals before the native JSON decode',async()=>{
 const client=new XrdClient(),settings={...initialXrdSettings(),profile_model:'fcj-voigt' as const,fcj_geometry:{model:'parallel-rectangular' as const,radius_mm:200.00000000000003,sample_height_mm:4.000000000000001,detector_height_mm:2.0000000000000004}};
 const count=native.requests.length,outcome=client.run({action:'parameters',phases:[],settings}).then(()=>null,e=>e as Error);
 try{await vi.waitFor(()=>expect(native.requests.length).toBe(count+1));const sent=native.requests.at(-1) as {settings:{fcj_geometry:Record<string,string>}};
 expect(sent.settings.fcj_geometry.radius_mm).toBe(String(settings.fcj_geometry.radius_mm));expect(Number(sent.settings.fcj_geometry.sample_height_mm)).toBe(settings.fcj_geometry.sample_height_mm);
 }finally{client.cancel();await outcome}
});

it('preserves free-intensity starting widths and source floats through the worker wire',async()=>{
 const client=new XrdClient(),settings={...initialXrdSettings(),profile_model:'voigt' as const,decomposition:{method:'pawley' as const,gaussian_fwhm_deg:.15000000000000002,lorentzian_fwhm_deg:.10000000000000002,refine_cell:false,refine_zero:false,refine_width:false}};
 const count=native.requests.length,outcome=client.run({action:'fit',request:{x:[10.000000000000002],y:[-0],weights:null,phases:[],settings}}).then(()=>null,e=>e as Error);
 try{await vi.waitFor(()=>expect(native.requests.length).toBe(count+1));const sent=native.requests.at(-1) as {request:{x:string[];y:string[];settings:{decomposition:{gaussian_fwhm_deg:string;lorentzian_fwhm_deg:string}}}};
 expect(sent.request.settings.decomposition.gaussian_fwhm_deg).toBe(String(settings.decomposition.gaussian_fwhm_deg));expect(sent.request.x[0]).toBe('10.000000000000002');expect(sent.request.y[0]).toBe('-0');
 }finally{client.cancel();await outcome}
});


it('sends explicit ordered line weights and canonical primary wavelength as exact decimals',async()=>{
 const client=new XrdClient(),radiation_lines=[{wavelength_a:1.5406000000000002,relative_intensity:0.9999999999999999},{wavelength_a:1.539,relative_intensity:0.257}];
 const settings={...initialXrdSettings(),wavelength:radiation_lines[0].wavelength_a,ratio:0,profile_model:'voigt' as const,decomposition:{method:'pawley' as const,gaussian_fwhm_deg:.15,lorentzian_fwhm_deg:.1,refine_cell:false,refine_zero:false,refine_width:false},radiation_lines};
 const count=native.requests.length,outcome=client.run({action:'fit',request:{x:[10],y:[42],weights:null,phases:[],settings}}).then(()=>null,e=>e as Error);
 try{await vi.waitFor(()=>expect(native.requests.length).toBe(count+1));const sent=native.requests.at(-1) as {request:{settings:Record<string,unknown>}};
  expect(sent.request.settings.wavelength).toBe(String(settings.wavelength));
  expect(sent.request.settings.radiation_lines).toEqual(radiation_lines.map(line=>({wavelength_a:String(line.wavelength_a),relative_intensity:String(line.relative_intensity)})));
 }finally{client.cancel();await outcome}
});
