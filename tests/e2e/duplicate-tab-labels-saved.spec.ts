import {test,expect} from '@playwright/test';
import {readFile} from 'node:fs/promises';
import {createProject,addPairs,id} from '../../src/domain/model';
import {writeWorkspace} from '../../src/features/workspace/archive';

test('duplicate graph suffixes stay the same after closing an unrelated graph, saving and reopening',async({page})=>{
 const tabs=['Other graph','Repeated.txt','Repeated.txt'].map((label,i)=>({id:id(),label,project:addPairs(createProject(),[{x:1,y:i+1},{x:2,y:i+4}],label)}));
 const bytes=Buffer.from(await writeWorkspace({id:id(),activeId:tabs[1].id,tabs}));
 await page.setViewportSize({width:520,height:360});
 await page.addInitScript(()=>localStorage.setItem('apio.settings','{"language":"en"}'));
 await page.goto('/');
 const input=page.locator('input[type=file]');
 await input.setInputFiles({name:'Workspace.aph',mimeType:'application/zip',buffer:bytes});
 const repeated=page.getByRole('tab',{name:/Repeated\.txt \(\d+\)/});
 await expect(repeated).toHaveCount(2);
 const initial=await repeated.evaluateAll(nodes=>nodes.map(n=>n.getAttribute('aria-label')));
 // Keyboard focus scrolls the unrelated tab into view despite compact width.
 const other=page.getByRole('tab',{name:'Other graph',exact:true});
 await other.press('Enter');
 await expect(other).toHaveAttribute('aria-selected','true');
 await page.keyboard.press('Control+w');
 await expect(page.getByRole('tab',{name:'Other graph',exact:true})).toHaveCount(0);
 const pending=page.waitForEvent('download');
 await page.locator('header').getByRole('button',{name:'Save',exact:true}).click();
 const saved=await pending;
 const reopened=await page.context().newPage();
 await reopened.setViewportSize({width:520,height:360});
 await reopened.goto('/');
 await reopened.locator('input[type=file]').setInputFiles({name:'Reopened.aph',mimeType:'application/zip',buffer:await readFile((await saved.path())!)});
 const duplicate=reopened.getByRole('tab',{name:/Repeated\.txt \(\d+\)/});
 await expect(duplicate).toHaveCount(2);
 expect(await duplicate.evaluateAll(nodes=>nodes.map(n=>n.getAttribute('aria-label')))).toEqual(initial);
});
