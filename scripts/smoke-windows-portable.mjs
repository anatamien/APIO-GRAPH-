// Run only in the disposable Windows GitHub Actions runner.
import assert from 'node:assert/strict';
import {execFile,spawn} from 'node:child_process';
import {promisify} from 'node:util';
import {mkdtemp,readFile,readdir,stat,writeFile} from 'node:fs/promises';
import {join,resolve} from 'node:path';
import {createHash} from 'node:crypto';
import {setTimeout as pause} from 'node:timers/promises';

assert.equal(process.env.GITHUB_ACTIONS,'true','do not run the production binary smoke in a real user profile');
assert.equal(process.platform,'win32');
assert.ok(process.env.RUNNER_TEMP);
const [directory,publicFixture,uiScript,dialogScript]=process.argv.slice(2).map(a=>resolve(a));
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
const runUi=async(app,stage,destination)=>{
 const args=['-NoProfile','-NonInteractive','-STA','-File',uiScript,'-AppProcess',String(app.pid),'-Stage',stage];
 if(destination)args.push('-DialogScript',dialogScript,'-Destination',destination);
 try{
  const {stdout}=await promisify(execFile)('powershell.exe',args,{timeout:90000,windowsHide:true,maxBuffer:4096});
  if(stdout.trim())console.log(stdout.trim());
 }catch(e){
  // The PowerShell runner emits only enumerated stages and numeric control counts on failure.
  const report=(e.stdout??'').trim().split(/\r?\n/).filter(line=>/^UIA (stage|diagnostic): [a-z0-9= ,_-]+$/i.test(line));
  for(const line of report)console.log(line);
  throw Error('Native UI Automation failed at '+stage+' (isolated runner)');
 }
};
async function startup(stage,project=path,destination){
 const profile=await mkdtemp(join(work,'isolated-webview-'));
 const app=spawn(binary,[project],{cwd:directory,windowsHide:false,stdio:'ignore',env:{
  ...process.env,WEBVIEW2_USER_DATA_FOLDER:profile,
 }});
 app.on('error',()=>{});
 await new Promise((yes,no)=>{app.once('spawn',yes);app.once('error',()=>no(Error('Packaged APIO was not launched')))});
 try{
  await runUi(app,stage,destination);
  return app;
 }catch(error){if(app.exitCode===null)app.kill();throw error}
}
async function stop(app){
 if(app?.exitCode===null){
  app.kill();
  await waitFor('Previous native APIO process stopped',()=>app.exitCode!==null||app.signalCode!==null,5000);
 }
}
async function readSaved(){return JSON.parse(await readFile(path,'utf8'))}
let app;
try{
 const firstCopy=join(work,'native-save-as-first.aph'), reopenedCopy=join(work,'native-save-as-reopened.aph');
 const originalRows=seed.datasets[0].points.map(p=>[p.x,p.y]);
 const verifyCopy=async target=>{
  await waitFor('New APH copy written through native Save dialog',()=>stat(target).then(s=>s.size>100,()=>false));
  const saved=JSON.parse(await readFile(target,'utf8'));
  assert.equal(saved.project.title,seed.project.title);
  assert.deepEqual(saved.datasets.map(d=>d.points.map(p=>[p.x,p.y])),[originalRows]);
 };
 app=await startup('SaveAs',path,firstCopy);
 await verifyCopy(firstCopy);
 console.log('PASS: first native process opened the synthetic launch file and saved a new APH with exact rows');
 await stop(app);app=undefined;
 app=await startup('SaveAs',firstCopy,reopenedCopy);
 await verifyCopy(reopenedCopy);
 console.log('PASS: a second native process reopened and saved the first APH copy with exact rows');
 await stop(app);app=undefined;
 app=await startup('Save');
 await waitFor('APH file saved through native app',async()=>{
  try{return (await readSaved()).datasets[0].points[0].y===42}catch{return false}
 });
 const expected=seed.datasets[0].points.map(p=>[p.x,p.y]);expected[0][1]=42;
 assert.deepEqual((await readSaved()).datasets[0].points.map(p=>[p.x,p.y]),expected);
 console.log('PASS: exact packaged PE opened and saved a synthetic APH with exact rows');
 await stop(app);app=undefined;
 app=await startup('Export',path,result);
 await waitFor('SVG file written by native export',()=>stat(result).then(s=>s.size>100,()=>false));
 const svg=await readFile(result,'utf8');
 assert.match(svg,/<svg(?:\s|>)/);assert.match(svg,/<\/svg>/);
 console.log('PASS: second native process reopened edited values and exported SVG through Save dialog');
}finally{await stop(app)}
