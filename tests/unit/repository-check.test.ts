import {it,expect} from 'vitest';
import fs from 'node:fs';
import path from 'node:path';
import {execFileSync,spawnSync} from 'node:child_process';

it('scans large staged source blobs and detects credentials beyond the old buffer without printing contents',()=>{
 // Git expands Windows8.3 usernames while Node's tmpdir can retain the alias.
 // Use this checkout's canonical root so the copied checker's prefix agrees.
 const checkout=execFileSync('git',['rev-parse','--show-toplevel'],{encoding:'utf8'}).trim();
 const base=path.join(checkout,'local-only');fs.mkdirSync(base,{recursive:true});
 const folder=fs.mkdtempSync(path.join(base,'apio-repository-check-'));
 try{
  const product=path.join(folder,'product'),scripts=path.join(product,'scripts'),source=path.join(product,'src/domain/generated/large.js');
  fs.mkdirSync(scripts,{recursive:true});fs.mkdirSync(path.dirname(source),{recursive:true});
  fs.copyFileSync(new URL('../../scripts/check-staged.mjs',import.meta.url),path.join(scripts,'check-staged.mjs'));
  const git=(args:string[])=>execFileSync('git',args,{cwd:folder,stdio:'pipe'});
  git(['init','--quiet']);const content='/*'+ 'x'.repeat(5*1024*1024)+'*/\n';fs.writeFileSync(source,content);git(['add','product']);
  const run=()=>spawnSync(process.execPath,[path.join(scripts,'check-staged.mjs'),'--all'],{cwd:product,encoding:'utf8',maxBuffer:64*1024,timeout:30000});
  const clean=run();expect(clean.status,clean.stderr.slice(0,200)).toBe(0);expect(clean.stdout).toContain('Checked 2 product paths.');
  // Synthetic marker assembled here; no credential is embedded in the repo.
  fs.writeFileSync(source,content+'// '+'gh'+'p_'+'a'.repeat(40)+'\n');git(['add','product']);
  const blocked=run();expect(blocked.status).toBe(1);expect(blocked.stderr.trim()).toBe('product/src/domain/generated/large.js (credential pattern)');
  expect(blocked.stdout).not.toContain('x'.repeat(128));
  fs.writeFileSync(source,content+'// '+'-----BE'+'GIN '+'A'.repeat(8192)+' PRIVATE '+'KEY-----\n');git(['add','product']);
  expect(run().stderr.trim()).toBe('product/src/domain/generated/large.js (credential pattern)');
 }finally{
  const resolved=path.resolve(folder);
  if(path.dirname(resolved)!==base||!path.basename(resolved).startsWith('apio-repository-check-'))throw new Error('Unexpected temporary checkout path');
  fs.rmSync(resolved,{recursive:true,force:true});
 }
});
