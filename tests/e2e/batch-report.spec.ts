import {test,expect,type Page} from '@playwright/test';

async function files(page:Page, rows:string[]){
 await page.evaluate(rowTexts=>{
  const data=new DataTransfer();
  rowTexts.forEach((text,i)=>data.items.add(new File([text],'scan-'+(i+1)+'.txt')));
  document.querySelector('.app')!.dispatchEvent(new DragEvent('drop',{dataTransfer:data,bubbles:true,cancelable:true}));
 },rows);
 await page.getByRole('button',{name:'One graph',exact:true}).click();
}
test.beforeEach(async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings','{"language":"en"}'));
 await page.goto('/');
});
test('all rejected files produce no success message and preserve the original graph',async({page})=>{
 await files(page,['X;Y\n1;2\n2;4','X;Y\n1;3\n2;5']);
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','4');
 await expect(page.locator('.toast')).toHaveText('Imported files: 2');
 const tabCount=await page.getByRole('tab').count();
 await files(page,['not XY','also not XY']);
 const report=page.getByRole('dialog',{name:/No files were imported/});
 await expect(report).toContainText('scan-1.txt',{timeout:3000});
 await expect(report).toContainText('scan-2.txt');
 await expect(page.locator('.toast')).toHaveCount(0);
 await report.getByRole('button',{name:'Close',exact:true}).click();
 await expect(page.getByRole('tab')).toHaveCount(tabCount);
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','4');
});
test('partial import reports the success count alongside failed files',async({page})=>{
 await files(page,['X;Y\n1;2\n2;4','not XY']);
 const report=page.getByRole('dialog',{name:/Imported files: 1/});
 await expect(report).toContainText('scan-2.txt',{timeout:3000});
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','2');
});
