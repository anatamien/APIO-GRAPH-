import {test,expect} from '@playwright/test';
import {readFile} from 'node:fs/promises';

test('separately imported graphs download under their own names',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en'})));
 await page.goto('/');
 await page.evaluate(()=>{
  const data=new DataTransfer();
  data.items.add(new File(['X;Y\n1;5\n2;7'],'Scan-A.txt'));
  data.items.add(new File(['X;Y\n1;10\n2;12'],'Scan-B.txt'));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 });
 await page.getByRole('button',{name:'Separate tabs',exact:true}).click();
 const open=page.locator('header').getByRole('button',{name:'Export',exact:true});
 for(const name of ['Scan-A','Scan-B']){
  await page.getByRole('tab',{name,exact:true}).click();
  await open.click();
  const panel=page.locator('.export-panel');
  await panel.getByLabel('Format',{exact:true}).selectOption('svg');
  const substitute=panel.getByRole('checkbox',{name:'Continue with the system monospace font'});
  if(await substitute.count())await substitute.check();
  const [download]=await Promise.all([page.waitForEvent('download'),panel.getByRole('button',{name:'Save image',exact:true}).click()]);
  expect(download.suggestedFilename()).toBe(name+'.svg');
  const file=await readFile((await download.path())!,'utf-8');
  expect(file).toContain('<svg');
  expect(file).toContain(name);
  await panel.getByRole('button',{name:'Close',exact:true}).click();
 }
});
