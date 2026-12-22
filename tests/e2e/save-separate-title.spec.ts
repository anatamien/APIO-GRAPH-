import {test,expect} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {createProject,addPairs} from '../../src/domain/model';
import {downloadedGraph} from './projectDownload';

test('saving a separate graph uses its current label rather than its source filename',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings','{"language":"en"}'));
 const left=addPairs(createProject(),[{x:1,y:2},{x:2,y:4}],'Left');
 const right=addPairs(createProject(),[{x:1,y:3},{x:2,y:7}],'Right');
 await page.goto('/');
 const file=page.locator('input[type=file]');
 await file.setInputFiles({name:'other.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(left))});
 await expect(page.getByRole('tab',{name:'other.aph',exact:true})).toBeVisible();
 await file.setInputFiles({name:'legacy.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(right))});
 const tab=page.getByRole('tab',{name:'legacy.aph',exact:true});
 await expect(tab).toHaveAttribute('aria-selected','true');
 await tab.press('F2');
 await page.locator('.tab-rename').fill('Selected graph');
 await page.locator('.tab-rename').press('Enter');
 await expect(page.getByRole('tab',{name:'Selected graph',exact:true})).toBeVisible();
 await page.getByRole('button',{name:'Save options',exact:true}).click();
 const pending=page.waitForEvent('download');
 await page.getByRole('menuitem',{name:'Save current graph separately',exact:true}).click();
 const copy=await pending;
 expect(copy.suggestedFilename()).toBe('Selected graph.aph');
 expect((await downloadedGraph(await readFile((await copy.path())!))).datasets).toEqual(right.datasets);
 await expect(page.getByRole('tab',{name:'Selected graph',exact:true})).toHaveAttribute('title','legacy.aph');
 await expect(page.getByRole('tab')).toHaveCount(2);
});
