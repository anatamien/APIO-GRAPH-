import {expect,test} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {addPairs,createProject} from '../../src/domain/model';
import {analysisRunLabel} from './helpers';
import {downloadedGraph} from './projectDownload';

test('downloaded CSV and TSV keep blank peak characteristics and re-import exact mapped X/Y',async({page,context})=>{
 await context.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 let p=addPairs(createProject(),[{x:0,y:0},{x:1,y:100},{x:2,y:0}],'Other grid');
 p=addPairs(p,[{x:1.25,y:9},{x:2.1,y:1},{x:3.4,y:6},{x:4.8,y:2},{x:7.2,y:0}],'Peak grid');
 await page.goto('/');
 await page.locator('input[type=file]').setInputFiles({name:'peaks.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('header').getByRole('button',{name:'Mathematics',exact:true}).click();
 const panel=page.locator('.analysis-panel');
 await panel.getByLabel('Operation',{exact:true}).selectOption('peaks');
 await panel.getByLabel('Source series',{exact:true}).selectOption(p.series[1].id);
 await panel.getByRole('button',{name:analysisRunLabel,exact:true}).click();
 const report=panel.getByRole('region',{name:'Peak characteristics'});
 await expect(report.locator('tr[data-peak-index]')).toHaveCount(2);
 for(const [extension,delimiter] of [['csv',','],['tsv','\t']] as const){
  const [download]=await Promise.all([page.waitForEvent('download'),report.getByRole('button',{name:'Export '+extension.toUpperCase(),exact:true}).click()]);
  expect(download.suggestedFilename()).toBe('peaks.'+extension);
  const bytes=await readFile((await download.path())!);
  const rows=bytes.toString('utf8').trimEnd().split('\r\n').map(row=>row.split(delimiter));
  expect(rows.map(row=>row.length)).toEqual([9,9,9]);
  expect(rows[1]).toEqual(['1','1.25','9','max','','','','','true']);
  expect(rows[2].slice(0,4)).toEqual(['2','3.4','6','max']);
  expect(rows[2][8]).toBe('false');
  const reopened=await context.newPage();
  await reopened.goto('/');
  await reopened.locator('input[type=file]').setInputFiles({name:'peaks.'+extension,mimeType:'text/plain',buffer:bytes});
  const importer=reopened.locator('.import-panel');
  await importer.locator('.import-advanced > summary').click();
  await importer.getByLabel('Delimiter',{exact:true}).selectOption(extension==='tsv'?'tab':delimiter);
  await importer.getByLabel('Header row',{exact:true}).selectOption('true');
  await importer.getByLabel('X column 1',{exact:true}).selectOption('1');
  await importer.getByLabel('Y column 1',{exact:true}).selectOption('2');
  await expect(importer.getByText('Rows read: 2 · Valid rows: 2 · Problems: 0')).toBeVisible();
  await importer.getByRole('button',{name:'Plot',exact:true}).click();
  const [saved]=await Promise.all([reopened.waitForEvent('download'),reopened.locator('header').getByRole('button',{name:'Save',exact:true}).click()]);
  const actual=await downloadedGraph(await readFile((await saved.path())!));
  expect(actual.datasets[0].points.map(({x,y})=>[x,y])).toEqual([[1.25,9],[3.4,6]]);
  await reopened.close();
 }
});
