import fcjReference from '../fixtures/fcj-diffraction-reference.json' with {type:'json'};
import {test,expect} from '@playwright/test';
import splitReference from '../fixtures/split-voigt-diffraction-reference.json' with {type:'json'};
import {spawn,type ChildProcess} from 'node:child_process';
import {xrdFixture,syntheticCif,syntheticDiffraction} from '../fixtures/xrd';
import {installXrdBridge} from '../fixtures/xrdBridge';
import {id,type ProjectDocument} from '../../src/domain/model';
import {serialize} from '../../src/domain/project';
import {analysisRunLabel} from './helpers';

/** Real Rust stdin/stdout calculation through the browser client and decoder.
 * Native process ownership is tested separately by the Rust broker suite. */
for(const entry of [undefined,[30,35],[24.011,24.019],'voigt','split-voigt','fcj-voigt'] as const){
 const fcj=entry==='fcj-voigt',split=entry==='split-voigt',voigt=entry==='voigt'||split||fcj,range=typeof entry==='string'?undefined:entry;
 test(`real Rust ${fcj?'FCJ-Voigt':split?'split-Voigt':voigt?'Voigt':range?`excluded interval ${range.join('–')}`:'parameter inspection'} and constrained fit survive browser apply and APH saving`,async({page},info)=>{
 if(fcj)test.setTimeout(60000);
 const masked=!!range;
 const exe=process.env.APIO_XRD_WORKER_EXE;test.skip(!exe,'Set APIO_XRD_WORKER_EXE to the built numerical or desktop executable');
 const children=new Map<string,ChildProcess>();
 await page.exposeFunction('runRealXrd',(requestId:string,request:unknown)=>new Promise<string>((resolve,reject)=>{
  const child=spawn(exe!,['--apio-xrd-worker'],{windowsHide:true,stdio:'pipe'});children.set(requestId,child);const output:Buffer[]=[],error:Buffer[]=[];
  child.stdout.on('data',data=>output.push(data));child.stderr.on('data',data=>error.push(data));child.on('error',reject);
  child.stdin.on('error',reject); // Cancellation can close a pipe before its request finishes writing.
  child.on('close',code=>{children.delete(requestId);const line=Buffer.concat(output).toString('utf8').split(/\r?\n/).find(s=>s.startsWith('R'));if(code!==0||!line)reject(new Error(Buffer.concat(error).toString('utf8')||'worker failed'));else resolve(line.slice(1))});
  child.stdin.end(JSON.stringify(request));
 }));
 await page.exposeFunction('cancelRealXrd',(requestId:string)=>{children.get(requestId)?.kill()});
 try{
  await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));await page.goto('/');
  const {project}=xrdFixture();project.datasets[0].points=syntheticDiffraction().map(p=>({...p,id:id(),errorY:2}));project.viewport={xMin:10,xMax:70,yMin:0,yMax:600};
  if(split){project.datasets[0].points=splitReference.x.map((x,i)=>({x,y:splitReference.profiles[0].y[i],id:id(),errorY:2}));project.viewport.yMax=Math.max(...splitReference.profiles[0].y)*1.05;}
  if(fcj){project.datasets[0].points=fcjReference.x.map((x,i)=>({x,y:fcjReference.y[i],id:id(),errorY:2}));project.viewport.yMax=Math.max(...fcjReference.y)*1.05;}
  if(masked)project.datasets[0].points[0].y=-0;
  await page.locator('input[type=file]').setInputFiles({name:'Analytical.aph',mimeType:'application/json',buffer:Buffer.from(serialize(project))});await installXrdBridge(page);
  await page.evaluate(()=>{
   const state=Reflect.get(window,'xrdTest'),internals=Reflect.get(window,'__TAURI_INTERNALS__'),original=internals.invoke;
   const jobs=new Map<string,{status:string;stage:string;error:string|null;result?:string}>();
   internals.invoke=async(command:string,args:{requestId:string;request:unknown},options?:unknown)=>{
    const id=args?.requestId;
    if(command==='xrd_start'){state.requests.push(args.request);const job={status:'running',stage:'fit',error:null} as {status:string;stage:string;error:string|null;result?:string};jobs.set(id,job);void Reflect.get(window,'runRealXrd')(id,args.request).then((result:string)=>{state.realRaw=result;job.result=result;job.status='done'},(error:Error)=>{job.error=String(error);job.status='error'});return}
    if(command==='xrd_poll')return jobs.get(id);
    if(command==='xrd_result')return new TextEncoder().encode(jobs.get(id)!.result).buffer;
    if(command==='xrd_cancel'){await Reflect.get(window,'cancelRealXrd')(id);jobs.delete(id);return}
    return original(command,args,options);
   };
  });
  await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();await page.getByLabel('Operation',{exact:true}).selectOption('xrd-fit');
  const panel=page.locator('.xrd-panel');await panel.getByLabel('Add CIF…',{exact:true}).setInputFiles({name:'Reference.cif',mimeType:'text/plain',buffer:Buffer.from(syntheticCif)});
  await panel.getByLabel('Wavelength λ₁, Å',{exact:true}).fill('1.5406');await panel.getByLabel('Confirm 2θ / intensity assignment',{exact:true}).check();
  if(masked){
   await panel.getByText('Excluded intervals',{exact:true}).click();await panel.getByLabel('From, °',{exact:true}).fill(String(range![0]));await panel.getByLabel('To, °',{exact:true}).fill(String(range![1]));await panel.getByRole('button',{name:'Exclude interval',exact:true}).click();
  }else{await panel.getByText('Parameter control',{exact:true}).click();await panel.getByLabel('Control individual parameters',{exact:true}).check();}
  if(voigt){await panel.getByLabel('Peak profile',{exact:true}).selectOption(fcj?'fcj-voigt':split?'split-voigt':'voigt');if(fcj){await panel.getByLabel('Sample–detector radius L, mm',{exact:true}).fill('200');await panel.getByLabel('Illuminated axial height 2S, mm',{exact:true}).fill('4');await panel.getByLabel('Receiving aperture height 2H, mm',{exact:true}).fill('2');}await panel.getByText('Refinement settings',{exact:true}).click();await panel.getByLabel('Enter a Caglioti instrument function',{exact:true}).check();await panel.getByLabel('W',{exact:true}).fill('.04');}
  if(split||fcj){await panel.getByText('Background',{exact:true}).click();await panel.getByLabel('Automatic supports',{exact:true}).uncheck();await panel.getByLabel('Supports: 2θ, level, tolerance — one per line',{exact:true}).fill('10 50 .01\n30 50 .01\n50 50 .01\n70 50 .01');await panel.getByLabel('Supports reviewed',{exact:true}).check();}
  for(const label of split||fcj?['a=b=c, Å']:['a=b=c, Å','2θ zero, °'])await panel.locator('.xrd-parameter').filter({has:page.getByLabel(label,{exact:true})}).getByRole('radio',{name:'Fixed',exact:true}).click();
  await panel.getByRole('button',{name:analysisRunLabel,exact:true}).click();if(split||fcj){await expect(panel.getByRole('button',{name:'Add result',exact:true})).toBeVisible();if(split)await expect(panel).toContainText('physical crystallite size D is unavailable');await panel.getByText('Parameter values',{exact:true}).click();await panel.locator('.xrd-refinement-report').scrollIntoViewIfNeeded();await page.screenshot({path:info.outputPath(fcj?'fcj-real-result.png':'split-voigt-real-result.png')});}await panel.getByRole('button',{name:'Add result',exact:true}).click();
  if(await page.getByRole('alertdialog').count()){await page.getByRole('alertdialog').locator('summary').click();const raw=await page.evaluate(()=>JSON.parse(Reflect.get(window,'xrdTest').realRaw));const mismatches=project.datasets[0].points.flatMap((p,i)=>p.x!==raw.x[i]||p.y!==raw.observed[i]?[{at:i,expectedX:p.x,actualX:raw.x[i],expectedY:p.y,actualY:raw.observed[i]}]:[]).slice(0,3);throw new Error((await page.getByRole('alertdialog').innerText())+JSON.stringify(mismatches));}
  await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();
  await expect.poll(async()=>await page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)+await page.getByRole('alertdialog').count()).toBeGreaterThan(0);
  if(await page.getByRole('alertdialog').count()){await page.getByRole('alertdialog').locator('summary').click();throw new Error(await page.getByRole('alertdialog').innerText())}
  await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);
  const saved=await page.evaluate(()=>JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved))) as ProjectDocument);
  const result=saved.calculations[0].data!.xrd!;expect(result.engine_version).toBe(fcj?'apio-xrd-6':split?'apio-xrd-5':voigt?'apio-xrd-4':masked?'apio-xrd-3':'apio-xrd-2');expect(result.phases[0].cell.a).toBe(5);if(split){expect(result.zero_shift_deg).toBeCloseTo(.07,4);expect(result.phases[0].size_a).toBeNull();expect(result.refinement!.parameters.find(p=>p.id==='global/asymmetry')!.value).toBeCloseTo(.5,4);expect(result.rwp_pct).toBeLessThan(.001);}else if(fcj){expect(result.zero_shift_deg).toBeCloseTo(.07,4);expect(result.phases[0].size_a).toBeGreaterThan(0);expect(result.refinement!.parameters.find(p=>p.id.endsWith('/width'))!.value).toBeCloseTo(.35,4);expect(result.rwp_pct).toBeLessThan(.001);}else expect(result.zero_shift_deg).toBe(0);expect(result.refinement!.independent_ids).toHaveLength(fcj?2:split?3:1);
  if(masked){const raw=await page.evaluate(()=>JSON.parse(Reflect.get(window,'xrdTest').realRaw));expect(Object.is(raw.observed[0],-0)).toBe(true);}
  if(masked){
   expect(saved.schemaVersion).toBe('1.7.0');expect(result.refinement!.warm_start).toBe('masked-pattern-search-v1');
   const excluded=project.datasets[0].points.filter(p=>p.x>=range![0]&&p.x<=range![1]).length;
   expect(result.exclusions).toEqual({ranges:[range],included_count:project.datasets[0].points.length-excluded,excluded_count:excluded});
   await page.locator('input[type=file]').first().setInputFiles({name:'RealMasked.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(saved))});
   await expect(page.getByRole('alertdialog')).toHaveCount(0);
  }
  if(voigt){expect(saved.schemaVersion).toBe(fcj?'1.11.0':split?'1.10.0':'1.9.0');expect(result.refinement!.warm_start).toBe(fcj?'fcj-voigt-pattern-search-v1':split?'split-voigt-pattern-search-v1':'voigt-pattern-search-v1');await page.locator('input[type=file]').first().setInputFiles({name:'RealVoigt.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(saved))});await expect(page.getByRole('alertdialog')).toHaveCount(0);}
  expect(saved.datasets[0].points).toEqual(project.datasets[0].points);expect(result.rwp_pct).toBeGreaterThan(0);expect(result.refinement!.evaluations).toBeGreaterThan(0);
  if(fcj){
   await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();await page.getByRole('button',{name:'Data and results',exact:true}).click();
   await page.getByRole('treeitem',{name:/Full-profile diffraction/}).first().click();await page.locator('.result-details').getByRole('button',{name:'Edit processing parameters',exact:true}).click();
   const editor=page.locator('.xrd-panel');await expect(editor.getByLabel('Peak profile',{exact:true})).toHaveValue('fcj-voigt');await expect(editor.getByLabel('Sample–detector radius L, mm',{exact:true})).toHaveValue('200');
   await editor.getByLabel('Receiving aperture height 2H, mm',{exact:true}).fill('3');await editor.getByRole('button',{name:analysisRunLabel,exact:true}).click();await editor.getByRole('button',{name:'Apply',exact:true}).click();
   const save=async()=>{await page.evaluate(()=>{Reflect.get(window,'xrdTest').saved=[]});await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);return page.evaluate(()=>JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved))) as ProjectDocument)};
   const updated=await save();expect((updated.calculations[0].parameters.settings as {fcj_geometry:typeof fcjReference.geometry}).fcj_geometry.detector_height_mm).toBe(3);expect(updated.datasets.map(d=>d.id)).toEqual(saved.datasets.map(d=>d.id));expect(updated.datasets[0].points).toEqual(project.datasets[0].points);
   await page.locator('.app-header').getByRole('button',{name:'Undo',exact:true}).click();expect(((await save()).calculations[0].parameters.settings as {fcj_geometry:typeof fcjReference.geometry}).fcj_geometry.detector_height_mm).toBe(2);
   await page.locator('.app-header').getByRole('button',{name:'Redo',exact:true}).click();expect(((await save()).calculations[0].parameters.settings as {fcj_geometry:typeof fcjReference.geometry}).fcj_geometry.detector_height_mm).toBe(3);
  }
  if(split){
   await page.locator('.app-header').getByRole('button',{name:'Graph properties',exact:true}).click();await page.getByRole('button',{name:'Data and results',exact:true}).click();
   await page.getByRole('treeitem',{name:/Full-profile diffraction/}).first().click();await page.locator('.result-details').getByRole('button',{name:'Edit processing parameters',exact:true}).click();
   const editor=page.locator('.xrd-panel');await expect(editor.getByLabel('Peak profile',{exact:true})).toHaveValue('split-voigt');
   await editor.getByLabel('Right / left half-width',{exact:true}).fill('.5');
   await editor.locator('.xrd-parameter').filter({has:page.getByLabel('Right / left half-width',{exact:true})}).getByRole('radio',{name:'Fixed',exact:true}).click();
   await editor.getByRole('button',{name:analysisRunLabel,exact:true}).click();await editor.getByRole('button',{name:'Apply',exact:true}).click();
   const save=async()=>{await page.evaluate(()=>{Reflect.get(window,'xrdTest').saved=[]});await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);return page.evaluate(()=>JSON.parse(new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved))) as ProjectDocument)};
   const updated=await save(),parameter=updated.calculations[0].data!.xrd!.refinement!.parameters.find(p=>p.id==='global/asymmetry')!;
   expect(parameter.value).toBe(.5);expect(parameter.state).toBe('fixed');expect(updated.datasets.map(d=>d.id)).toEqual(saved.datasets.map(d=>d.id));expect(updated.datasets[0].points).toEqual(project.datasets[0].points);
   await page.locator('.app-header').getByRole('button',{name:'Undo',exact:true}).click();expect((await save()).calculations[0].data!.xrd!.refinement!.parameters.find(p=>p.id==='global/asymmetry')!.state).toBe('refined');
   await page.locator('.app-header').getByRole('button',{name:'Redo',exact:true}).click();expect((await save()).calculations[0].data!.xrd!.refinement!.parameters.find(p=>p.id==='global/asymmetry')!.state).toBe('fixed');
  }
 }finally{for(const child of children.values())child.kill()}
});

}
