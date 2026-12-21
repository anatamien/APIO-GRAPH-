import {test,expect} from '@playwright/test';
import {addPairs,createProject} from '../../src/domain/model';

test('panel resizing and UI density persist locally without changing the scientific document',async({page})=>{
 await page.addInitScript(()=>{if(!localStorage.getItem('apio.settings'))localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'}))});
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2},{x:2,y:4}],'Measured data with a long descriptive scientific name');
 await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Compact UI.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 const header=(name:string)=>page.locator('.app-header').getByRole('button',{name,exact:true});
 await header('Settings').click();
 const panel=page.getByRole('region',{name:'Settings',exact:true});
 const resize=panel.getByRole('separator',{name:'Panel width',exact:true});
 await expect(resize).toBeVisible();const initial=Number(await resize.getAttribute('aria-valuenow'));
 await resize.focus();await page.keyboard.press('ArrowLeft');await expect(resize).toHaveAttribute('aria-valuenow',String(initial+10));
 await expect(page.locator('.dirty-dot')).toHaveCount(0);
 const theme=panel.getByLabel('Theme',{exact:true});expect((await theme.boundingBox())!.height).toBeLessThanOrEqual(32);
 await panel.getByRole('radio',{name:'Standard',exact:true}).click();expect((await theme.boundingBox())!.height).toBeGreaterThanOrEqual(34);
 await panel.getByRole('button',{name:'Close',exact:true}).click();await header('Settings').click();await expect(panel.getByRole('separator',{name:'Panel width',exact:true})).toHaveAttribute('aria-valuenow',String(initial+10));
 await expect(panel.getByRole('radio',{name:'Standard',exact:true})).toHaveAttribute('aria-checked','true');await expect(page.locator('.dirty-dot')).toHaveCount(0);
 await page.setViewportSize({width:760,height:560});expect(await panel.evaluate(e=>e.scrollWidth-e.clientWidth)).toBeLessThanOrEqual(1);
 await panel.getByRole('button',{name:'Collapse panel',exact:true}).click();await expect(panel.getByLabel('Theme',{exact:true})).not.toBeVisible();
 await panel.getByRole('button',{name:'Expand panel',exact:true}).click();await expect(panel.getByLabel('Theme',{exact:true})).toBeVisible();
});

test('histogram keeps its action visible, uses X/Y segments and preserves preview before creating a graph',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'ru',theme:'light'})));
 const p=addPairs(createProject(),Array.from({length:161},(_,x)=>({x,y:Math.sin(x/10)+2})),'Измеренный сигнал');
 await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Histogram.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('.app-header').getByRole('button',{name:'Математика',exact:true}).click();await page.getByLabel('Операция',{exact:true}).selectOption('histogram');
 const panel=page.locator('.histogram-panel'),footer=panel.locator('.panel-footer');await expect(footer).toBeVisible();
 await panel.getByRole('radio',{name:'X',exact:true}).click();await expect(panel.getByRole('radio',{name:'X',exact:true})).toHaveAttribute('aria-checked','true');await panel.getByRole('radio',{name:'Y',exact:true}).click();
 await page.setViewportSize({width:850,height:650});await panel.locator('.panel-body').evaluate(e=>e.scrollTop=e.scrollHeight);
 await expect(footer.getByRole('button',{name:'Построить гистограмму',exact:true})).toBeInViewport();await footer.getByRole('button',{name:'Построить гистограмму',exact:true}).click();
 await expect(panel.getByRole('img',{name:'Предпросмотр гистограммы',exact:true})).toBeVisible();await expect(page.getByRole('tab')).toHaveCount(1);
 await footer.getByRole('button',{name:'Открыть в новой вкладке',exact:true}).click();await expect(page.getByRole('tab')).toHaveCount(2);
 await page.getByRole('tab',{name:'Histogram.aph',exact:true}).click();await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','161');
});

test('scientific panel actions expose a searchable operation chooser and keyboard help',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'dark'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2},{x:2,y:4}],'Signal');await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Search.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();const panel=page.locator('.analysis-panel');
 await panel.getByRole('button',{name:'Panel actions',exact:true}).click();await panel.getByRole('searchbox',{name:'Find an operation',exact:true}).fill('deriv');await panel.getByRole('menuitem',{name:'Derivative',exact:true}).click();
 await expect(panel.getByLabel('Operation',{exact:true})).toHaveValue('derivative');const help=panel.locator('.context-help').first();await help.locator('summary').focus();await page.keyboard.press('Enter');await expect(help).toHaveAttribute('open','');await page.keyboard.press('Escape');await expect(help).not.toHaveAttribute('open','');await expect(help.locator('summary')).toBeFocused();
 await expect(page.locator('.dirty-dot')).toHaveCount(0);
});

test('numeric validation changes language immediately and keeps the previous valid preference',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));const p=addPairs(createProject(),[{x:0,y:1}],'Signal');await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Validation.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});await page.locator('.app-header').getByRole('button',{name:'Settings',exact:true}).click();
 const panel=page.getByRole('region',{name:'Settings',exact:true}),radius=panel.getByLabel('Snap radius, px',{exact:true});await radius.fill('999');await radius.press('Tab');await expect(radius).toHaveAttribute('aria-invalid','true');await expect(panel.getByRole('status')).toContainText('Enter a finite number');
 await panel.getByLabel('Language',{exact:true}).selectOption('ru');await expect(page.getByRole('region',{name:'Настройки',exact:true}).getByRole('status')).toContainText('Введите конечное число');expect(await page.evaluate(()=>JSON.parse(localStorage.getItem('apio.settings')!).snapRadius)).toBe(10);await expect(page.locator('.dirty-dot')).toHaveCount(0);
});

test('axis parameters reveal manual controls and insert symbols into the intended field',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:3}],'Signal');await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Axes.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});await page.locator('[data-axis-label="x"]').dblclick();await page.keyboard.press('Escape');
 const panel=page.locator('.inspector');await expect(panel.getByLabel('Minimum',{exact:true})).not.toBeVisible();await panel.getByRole('radiogroup',{name:'Range',exact:true}).getByRole('radio',{name:'Manual',exact:true}).click();await expect(panel.getByLabel('Minimum',{exact:true})).toBeVisible();
 const unit=panel.getByLabel('Unit',{exact:true});await unit.fill('mW');await unit.press('Home');await panel.getByRole('button',{name:'Symbols: Unit',exact:true}).click();const symbols=page.getByRole('dialog',{name:'Symbols',exact:true});await symbols.getByLabel('Find symbol',{exact:true}).fill('mu');await symbols.getByRole('button',{name:'μ · mu',exact:true}).click();await expect(unit).toHaveValue('μmW');await expect(unit).toBeFocused();
 await expect(page.getByTestId('chart')).toHaveAttribute('data-raw-point-count','2');
});

test('a rejected axis bound returns to the saved value after leaving the field',async({page})=>{
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:3}],'Signal');await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Bounds.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});await page.locator('[data-axis-label="x"]').dblclick();await page.keyboard.press('Escape');
 const panel=page.locator('.inspector');await panel.getByRole('radiogroup',{name:'Range',exact:true}).getByRole('radio',{name:'Manual',exact:true}).click();const minimum=panel.getByLabel('Minimum',{exact:true}),saved=await minimum.inputValue();await minimum.fill('9999');await minimum.press('Tab');await expect(panel.getByRole('alert')).toBeVisible();await expect(minimum).toHaveValue(saved);
});

test('file errors focus their recovery action and Escape closes the dialog',async({page})=>{
 await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Broken.aph',mimeType:'application/json',buffer:Buffer.from('{invalid')});const dialog=page.getByRole('alertdialog');await expect(dialog).toBeVisible();await expect(dialog.getByRole('button',{name:'Закрыть',exact:true})).toBeFocused();await page.keyboard.press('Escape');await expect(dialog).toHaveCount(0);
});

test('operation search opens its only result on Enter without choosing an ambiguous match',async({page},info)=>{
 await page.setViewportSize({width:520,height:420});
 await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'dark'})));
 const p=addPairs(createProject(),[{x:0,y:1},{x:1,y:2},{x:2,y:4}],'Signal');
 await page.goto('/');await page.locator('input[type=file]').setInputFiles({name:'Keyboard.aph',mimeType:'application/json',buffer:Buffer.from(JSON.stringify(p))});
 await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();
 const panel=page.locator('.analysis-panel');
 await panel.getByRole('button',{name:'Panel actions',exact:true}).click();
 const search=panel.getByRole('searchbox',{name:'Find an operation'});
 await expect(search).toBeFocused();
 await search.fill('smooth');await expect(panel.locator('.operation-matches button')).toHaveCount(2);
 await search.press('Enter');await expect(search).toBeFocused();
 await search.fill('not-an-operation');await search.press('Enter');
 await expect(panel.getByText('No operations found')).toBeVisible();
 await search.fill('deriv');await expect(panel.locator('.operation-matches button')).toHaveCount(1);
 await page.screenshot({path:info.outputPath('operation-search.png')});
 await search.press('Enter');
 await expect(panel.getByLabel('Operation',{exact:true})).toHaveValue('derivative',{timeout:2500});
 await expect(search).not.toBeVisible();
 await expect(page.locator('.dirty-dot')).toHaveCount(0);
});
