import {execFileSync,spawn} from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
const root=execFileSync('git',['rev-parse','--show-toplevel'],{encoding:'utf8'}).trim();
const files=execFileSync('git',process.argv.includes('--all')?['ls-files','-z']:['diff','--cached','--name-only','--diff-filter=ACMR','-z'],{encoding:'utf8',cwd:root}).split('\0').filter(Boolean);
const productRoot=path.dirname(import.meta.dirname);
const productRelative=path.relative(root,productRoot).replaceAll('\\','/');
const prefix=productRelative?productRelative+'/':'';
const docs=/^docs\/(?:\d{2}-[A-Z-]+|APIO_GRAPH_MASTER|IMPLEMENTATION_GUIDE|ACCEPTANCE_STATUS|USER_GUIDE|THIRD_PARTY_NOTICES)\.md$/;
const top=new Set(['README.md','README.ru.md','LICENSE','CHANGELOG.md','CONTRIBUTING.md','CITATION.cff','.editorconfig','.gitattributes','.gitignore','index.html','package.json','pnpm-lock.yaml','tsconfig.json','vite.config.ts','playwright.config.ts','eslint.config.js','public/icon.png']);
const forbidden=[];
// Drain staged blobs without buffering entire generated validators. Preserve
// token boundaries across chunks and the original unbounded PEM-header rule.
async function containsCredential(file){
 return new Promise((resolve,reject)=>{
  const child=spawn('git',['show',':'+file],{cwd:root,windowsHide:true,stdio:['ignore','pipe','pipe']});
  const token=/\bAKIA[0-9A-Z]{16}|\bgh[pousr]_[a-zA-Z0-9]{30,}|\bsk-(?:proj-)?[a-zA-Z0-9_-]{35,}/;
  let found=false,tail='',context=' ',begin='',header=false,capitals='',dashes=0;
  child.stdout.setEncoding('latin1');
  child.stdout.on('data',chunk=>{
   // These patterns have a bounded required prefix; a completed prefix already
   // establishes a match, so trailing token runs never need to be retained.
   const joined=tail+chunk;
   if(token.test(context+joined))found=true;
   const removed=Math.max(0,joined.length-64);
   if(removed)context=/\w/.test(joined[removed-1])?'x':' ';
   tail=joined.slice(-64);
   for(const c of chunk){
    if(header){
     if(c===' '||c>='A'&&c<='Z')capitals=(capitals+c).slice(-11);
     else{dashes=c==='-'&&capitals.endsWith('PRIVATE KEY')?1:0;header=false;}
    }else if(dashes){if(c==='-'){if(++dashes===5){found=true;dashes=0;}}else dashes=0;}
    begin=(begin+c).slice(-11);
    if(begin==='-----BEGIN '){header=true;capitals='';dashes=0;}
   }
  });
  child.stderr.resume();
  child.on('error',reject);child.stdout.on('error',reject);
  child.on('close',code=>code===0?resolve(found):reject(new Error(`Could not read staged file: ${file}`)));
 });
}
for(const file of files){
 const rel=file.startsWith(prefix)?file.slice(prefix.length):file;
 const community=/^\.github\/(?:workflows\/[a-z-]+\.ya?ml|ISSUE_TEMPLATE\/[a-z_]+\.ya?ml|pull_request_template\.md)$/.test(rel);
 const distributionDocs=/^docs\/(?:images\/[\w-]+\.png|licenses\/(?:README\.md|[\w.+-]+\/[\w.-]+))$/.test(rel);
 const originSource=/^src-tauri\/native\/origin\/(?:liborigin\/)?(?:[\w.-]+\.(?:cpp|h|hpp|hh|md)|CMakeLists\.txt|COPYING)$/.test(rel);
 const allowed=file==='README.md'||file==='LICENSE'||/^\.github\/workflows\/[a-z-]+\.ya?ml$/.test(file)||file.startsWith(prefix)&&(top.has(rel)||community||distributionDocs||docs.test(rel)||/^schemas\/[^/]+\.json$/.test(rel)||rel==='examples/batch-import-example.zip'||/^examples\/[^/]+\.aph$/.test(rel)||/^design\/(?:VISUAL_REFERENCE\.md|reference\/[^/]+\.(?:png|html))$/.test(rel)||/^src\/(?!.*(?:^|\/)\.)(?:[\w-]+\/)*[\w.-]+\.(?:ts|tsx|css|json|js)$/.test(rel)||/^tests\/(?:unit|integration|e2e)\/(?:[\w-]+\/)*[\w.-]+\.tsx?$/.test(rel)||/^tests\/fixtures\/(?:[\w-]+\/)*[\w.-]+\.(?:txt|csv|tsv|json|aph|ts)$/.test(rel)||/^scripts\/[\w-]+\.mjs$/.test(rel)||['scripts/signal-references.py','scripts/peak-references.py'].includes(rel)||/^src-tauri\/(?:README\.md|Cargo\.(?:toml|lock)|build\.rs|tauri(?:\.macos)?\.conf\.json|installer-hooks\.nsh|Info\.plist|(?:src|capabilities|permissions)\/(?:[\w-]+\/)*[\w.-]+\.(?:rs|json|toml)|icons\/[\w@.-]+\.(?:svg|png|ico|icns))$/.test(rel));
 const xrdSource=/^src-tauri\/xrd-core\/(?:Cargo\.(?:toml|lock)|README\.md|src\/(?:[\w-]+\/)*[\w.-]+\.(?:rs|tsv)|tests\/(?:[\w.-]+\.rs|fixtures\/[\w.-]+\.cif))$/.test(rel)||rel==='scripts/calibration-references.py';
 if(!allowed&&!originSource&&!xrdSource){forbidden.push(file);continue}
 if(/\.(?:png|ico|icns)$/.test(file))continue;
 if(await containsCredential(file))forbidden.push(file+' (credential pattern)');
}
if(forbidden.length){process.stderr.write(forbidden.join('\n')+'\n');process.exit(1)}
execFileSync('git',['diff','--cached','--check'],{stdio:'inherit',cwd:root});
process.stdout.write(`Checked ${files.length} product paths.\n`);
// Ensure checks are run from a real checkout rather than an exported directory.
if(!fs.existsSync(path.join(root,'.git')))process.exit(1);
