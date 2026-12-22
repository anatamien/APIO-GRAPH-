// Run only in the disposable Windows GitHub Actions runner.
import assert from 'node:assert/strict';
import {execFile,spawn} from 'node:child_process';
import {get} from 'node:http';
import {promisify} from 'node:util';
import {createServer} from 'node:net';
import {mkdtemp,readFile,readdir,stat,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {createHash} from 'node:crypto';
import {setTimeout as pause} from 'node:timers/promises';

assert.equal(process.env.GITHUB_ACTIONS,'true','do not run the production binary smoke in a real user profile');
assert.equal(process.platform,'win32');
assert.ok(process.env.RUNNER_TEMP);
const [directory,publicFixture,dialogScript,diagnosticsScript]=process.argv.slice(2).map(a=>resolve(a));
const binary=join(directory,'apio-graph.exe');
const manifest=JSON.parse(await readFile(join(directory,'MANIFEST.json'),'utf8'));
const extracted=[];
async function collect(base,rel=''){
 for(const item of await readdir(base,{withFileTypes:true})){
  const key=rel+item.name,file=join(base,item.name);
  if(item.isDirectory())await collect(file,key+'/');
  else {
   assert.ok(item.isFile(),'unexpected extracted entry type');
   extracted.push(key);
   if(key==='MANIFEST.json')continue;
   const expected=manifest.files[key],bytes=await readFile(file);
   assert.ok(expected,'unexpected extracted file');
   assert.equal(bytes.length,expected.bytes);
   assert.equal(createHash('sha256').update(bytes).digest('hex'),expected.sha256);
  }
 }
}
await collect(directory);
assert.deepEqual(extracted.sort(),['MANIFEST.json',...Object.keys(manifest.files)].sort());
const digest=createHash('sha256').update(await readFile(binary)).digest('hex');
assert.equal(digest,manifest.files['apio-graph.exe'].sha256);
assert.equal(digest,'71d0c909ffdb0eec86f8995e919fc0076eefe994de42499fbd5f37637bb6cf97');
assert.match(directory,/[^\x00-\x7F]/);
assert.ok(directory.includes(' '));
const work=await mkdtemp(join(process.env.RUNNER_TEMP,'portable-check-'));
const path=join(work,'\u0421\u0438\u043d\u0442\u0435\u0442\u0438\u0447\u0435\u0441\u043a\u0438\u0439 APH.aph');
const result=join(work,'native-export.svg');
// The fixture is read from the frozen public Git tree by the qualification workflow.
const seed=JSON.parse(await readFile(publicFixture,'utf8'));
assert.equal(seed.datasets.length,1);
assert.equal(seed.datasets[0].points.length,5);
seed.datasets[0].points.forEach((p,i)=>{p.x=i+1;p.y=2*i+5});
seed.project.title='Portable smoke synthetic';
await writeFile(path,JSON.stringify(seed),{flag:'wx'});

async function waitFor(label,check,limit=25000){
 const end=Date.now()+limit;
 while(Date.now()<end){
  const ok=await check();if(ok)return ok;
  await pause(150);
 }
 throw Error(label+' was not observed');
}
async function reserve(){
 const s=createServer();
 await new Promise((yes,no)=>s.listen(0,'127.0.0.1',yes).once('error',no));
 const p=s.address().port;
 await new Promise(yes=>s.close(yes));
 return p;
}
// Direct loopback only: no proxy, HTTP redirects, environment proxy policy, or fetch port filtering.
function cdpJson(port,path){
 return new Promise(yes=>{
  const req=get({host:'127.0.0.1',port,path,agent:false,timeout:1000},response=>{
   let body='';
   response.setEncoding('utf8');
   response.on('data',chunk=>{body+=chunk;if(body.length>65536)req.destroy()});
   response.on('error',()=>yes(null));
   response.on('end',()=>{
    try{yes(response.statusCode===200?JSON.parse(body):null)}catch{yes(null)}
   });
  });
  req.on('timeout',()=>req.destroy());
  req.on('error',()=>yes(null));
 });
}
function appOrigin(value){
 try{
  const url=new URL(value);
  return ['http:','https:','tauri:'].includes(url.protocol)
     && (url.hostname==='tauri.localhost'||(url.protocol==='tauri:'&&url.hostname==='localhost'))
     && !url.username&&!url.password&&!url.port;
 }catch{return false}
}
async function startupDiagnostics(pid,port,discovery){
 try{
  const {stdout}=await promisify(execFile)('pwsh',['-NoProfile','-NonInteractive','-File',
   diagnosticsScript,'-AppProcess',String(pid??0),'-DebugPort',String(port)],
   {timeout:10000,windowsHide:true,maxBuffer:8192});
  const diagnostics=JSON.parse(stdout);
  const safe={};
  for(const [key,value] of Object.entries(diagnostics)){
   if(typeof value==='boolean'||(Number.isInteger(value)&&value>=0))safe[key]=value;
  }
  console.log('Native startup diagnostics: '+JSON.stringify({...discovery,...safe}));
 }catch{console.log('Native startup diagnostics: '+JSON.stringify({...discovery,processDiagnosticsAvailable:false}))}
}
async function start(){
 const port=await reserve();
 const profile=await mkdtemp(join(work,'isolated-webview-'));
 const app=spawn(binary,[path],{cwd:directory,windowsHide:false,stdio:'ignore',env:{
  ...process.env,WEBVIEW2_USER_DATA_FOLDER:profile,
  WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port='+port,
 }});
 let failed=false,ws;
 app.on('error',()=>{failed=true});
 app.on('exit',()=>{failed=true});
 try{
  const observed={versionEndpoint:false,targetEndpoint:false,targetCount:0,pageCount:0,appOriginCount:0,eligibleCount:0};
  let target;
  try{
   target=await waitFor('Windows WebView2 APIO inspection target',async()=>{
    if(failed)throw Error('APIO process exited before window start');
    const [version,list]=await Promise.all([cdpJson(port,'/json/version'),cdpJson(port,'/json/list')]);
    observed.versionEndpoint ||= !!version?.webSocketDebuggerUrl;
    if(!Array.isArray(list))return;
    observed.targetEndpoint=true;
    observed.targetCount=Math.max(observed.targetCount,list.length);
    observed.pageCount=Math.max(observed.pageCount,list.filter(t=>t.type==='page').length);
    observed.appOriginCount=Math.max(observed.appOriginCount,list.filter(t=>appOrigin(t.url)).length);
    const eligible=list.filter(t=>t.type==='page'&&appOrigin(t.url)&&typeof t.webSocketDebuggerUrl==='string');
    observed.eligibleCount=Math.max(observed.eligibleCount,eligible.length);
    if(eligible.length===1)return eligible[0];
   });
  }catch(error){await startupDiagnostics(app.pid,port,observed);throw error}
  console.log('PASS: packaged APIO local WebView2 target detected');
  const endpoint=new URL(target.webSocketDebuggerUrl);
  assert.equal(endpoint.protocol,'ws:');
  assert.ok(['127.0.0.1','localhost'].includes(endpoint.hostname));
  assert.equal(endpoint.port,String(port));
  endpoint.hostname='127.0.0.1';
  ws=new WebSocket(endpoint);
  await new Promise((yes,no)=>{
   const timer=setTimeout(()=>no(Error('CDP connect timeout')),5000);
   ws.addEventListener('open',()=>{clearTimeout(timer);yes()},{once:true});
   ws.addEventListener('error',()=>{clearTimeout(timer);no(Error('CDP connection failed'))},{once:true});
  });
  let next=0;
  const pending=new Map();
  ws.addEventListener('message',({data})=>{
   const q=JSON.parse(data),handler=pending.get(q.id);
   if(!handler)return;
   pending.delete(q.id);clearTimeout(handler.timer);
   if(q.error||q.result?.exceptionDetails)handler.no(Error('WebView2 script evaluation failed'));
   else handler.yes(q.result?.result?.value);
  });
  const run=expression=>new Promise((yes,no)=>{
   const id=++next;
   const timer=setTimeout(()=>{pending.delete(id);no(Error('WebView2 eval timeout'))},8000);
   pending.set(id,{yes,no,timer});
   ws.send(JSON.stringify({id,method:'Runtime.evaluate',params:{expression,returnByValue:true}}));
  });
  return {run,app,close:async()=>{ws.close();app.kill();await waitFor('APIO process exit',()=>failed,5000)}};
 }catch(e){
  ws?.close();app.kill();throw e;
 }
}
function button(labels,scope='document'){
 return '[...'+scope+'.querySelectorAll("button")].find(b=>!b.disabled&&[b.textContent.trim(),b.title,b.getAttribute("aria-label")].some(x=>'+JSON.stringify(labels)+'.includes(x)))';
}
async function click(run,labels,scope){
 const find=button(labels,scope);
 await waitFor('APIO control',()=>run('!!('+find+')'));
 await run(find+'.click()');
}
async function readSaved(){
 return JSON.parse(await readFile(path,'utf8'));
}
const chart='document.querySelector("[data-testid=chart]")';
const rows=()=>seed.datasets[0].points.map(p=>[p.x,p.y]);
let instance;
try{
 instance=await start();
 let {run}=instance;
 await waitFor('Synthetic APH displayed by packaged app',()=>run(chart+'?.getAttribute("data-raw-point-count")==="5"'));
 await click(run,['Data table','\u0422\u0430\u0431\u043b\u0438\u0446\u0430'],'document.querySelector("header")');
 const cell=button(['Y 1: 5'],'document.querySelector(".data-panel")');
 await waitFor('Synthetic editable table cell',()=>run('!!(document.querySelector(".data-panel")&&'+cell+')'));
 await run(cell+'.dispatchEvent(new MouseEvent("dblclick",{bubbles:true}))');
 await waitFor('Measurement editor',()=>run('!!document.querySelector(\'.data-panel input[aria-label="Y 1"]\')'));
 await run('(()=>{const i=document.querySelector(\'.data-panel input[aria-label="Y 1"]\'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(i,"42"); i.dispatchEvent(new Event("input",{bubbles:true}));})()');
 await run('document.querySelector(\'.data-panel input[aria-label="Y 1"]\').dispatchEvent(new KeyboardEvent("keydown",{key:"Enter",bubbles:true,cancelable:true}))');
 await waitFor('Edited measurement shown',()=>run('!!('+button(['Y 1: 42'],'document.querySelector(".data-panel")')+')'));
 await click(run,['Save','\u0421\u043e\u0445\u0440\u0430\u043d\u0438\u0442\u044c'],'document.querySelector("header")');
 await waitFor('APH file saved through native app',async()=> (await readSaved()).datasets[0].points[0].y===42);
 const saved=await readSaved(),expected=rows();
 expected[0][1]=42;
 assert.deepEqual(saved.datasets[0].points.map(p=>[p.x,p.y]),expected);
 console.log('PASS: exact packaged PE opened and saved a synthetic APH using existing path');
 await instance.close();instance=undefined;
 instance=await start();({run}=instance);
 await waitFor('Saved APH rendered after launch of a second process',()=>run(chart+'?.getAttribute("data-raw-point-count")==="5"'));
 await click(run,['Data table','\u0422\u0430\u0431\u043b\u0438\u0446\u0430'],'document.querySelector("header")');
 await waitFor('Reopened edited measurement',()=>run('!!(document.querySelector(".data-panel")&&'+button(['Y 1: 42'],'document.querySelector(".data-panel")')+')'));
 console.log('PASS: second native process reopened edited values');
 await click(run,['Export','\u042d\u043a\u0441\u043f\u043e\u0440\u0442'],'document.querySelector("header")');
 const selector='[...document.querySelectorAll(".export-panel select")].find(s=>[...s.options].some(o=>o.value==="svg"))';
 await waitFor('Native export format controls',()=>run('!!('+selector+')'));
 await run('(()=>{const s='+selector+';Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,"value").set.call(s,"svg");s.dispatchEvent(new Event("change",{bubbles:true}));})()');
 await click(run,['Save image','\u0421\u043e\u0445\u0440\u0430\u043d\u0438\u0442\u044c \u0438\u0437\u043e\u0431\u0440\u0430\u0436\u0435\u043d\u0438\u0435'],'document.querySelector(".export-panel")');
 const dialog=spawn('pwsh',['-NoProfile','-NonInteractive','-File',dialogScript,'-AppProcess',String(instance.app.pid),'-Destination',result],{stdio:'inherit',windowsHide:true});
 await new Promise((yes,no)=>{dialog.once('error',no);dialog.once('exit',code=>code===0?yes():no(Error('native Save dialog automation did not complete')))});
 await waitFor('SVG file written by native export',()=>stat(result).then(s=>s.size>100,()=>false));
 const svg=await readFile(result,'utf8');
 assert.match(svg,/<svg(?:\s|>)/);assert.match(svg,/<\/svg>/);
 console.log('PASS: SVG bytes written through native Save dialog');
}finally{if(instance)await instance.close()}
