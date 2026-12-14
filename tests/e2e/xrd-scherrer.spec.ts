import {expect,test,type Page} from '@playwright/test';
import {addPairs,createProject} from '../../src/domain/model';
import {installXrdBridge} from '../fixtures/xrdBridge';
import type {ScherrerInput} from '../../src/features/analysis/xrd/scherrer/transport';

async function open(page:Page,text:string){
    await page.goto('/');
    await page.locator('input[type=file]').first().setInputFiles({
        name:'Scherrer.aph',mimeType:'application/json',buffer:Buffer.from(text),
    });
    await installXrdBridge(page);
    await page.evaluate(()=>{
        const api=Reflect.get(window,'__TAURI_INTERNALS__'),original=api.invoke;
        api.invoke=async(command:string,args:{request:ScherrerInput},options?:unknown)=>{
            if(command==='save_data_table'){
                Reflect.set(window,'scherrerCsvTest',new TextDecoder().decode(args as unknown as Uint8Array));
                return 'estimate.csv';
            }
            if(command!=='xrd_scherrer_v1')return original(command,args,options);
            const {reviewed_isolated,single_line,...input}=args.request;
            if(!reviewed_isolated||!single_line)throw new Error('SCHERRER_REVIEW');
            return {...input,method:'scherrer-no-instrument-correction-v1',width_kind:'observed-fwhm-2theta-degrees',
                apparent_size_nm:41.122615209230204,
                limitations:['instrument-broadening-not-removed','microstrain-not-separated','not-particle-size']};
        };
    });
    await page.locator('.app-header').getByRole('button',{name:'Mathematics',exact:true}).click();
    await page.getByLabel('Operation',{exact:true}).selectOption('xrd-broadening');
    const card=page.locator('.xrd-broadening-panel details').filter({has:page.locator('summary').getByText('Scherrer estimate without instrument correction',{exact:true})});
    await card.locator('summary').click();
    return card;
}

test('manual uncorrected Scherrer report keeps the warning through APH reopen',async({page})=>{
    await page.addInitScript(()=>localStorage.setItem('apio.settings',JSON.stringify({language:'en',theme:'light'})));
    const input=addPairs(createProject(),[{x:29,y:1},{x:30,y:2},{x:31,y:1}],'Synthetic scan');
    const card=await open(page,JSON.stringify(input));
    const estimate=card.getByRole('button',{name:'Estimate size'});
    for(const [label,value] of [
        ['Wavelength, Å','1.5405981'],['Position 2θ, °','30'],['Observed FWHM in 2θ, °','0.2'],
        ['Largest step near the crossings, °','0.01'],
    ])await card.getByLabel(label,{exact:true}).fill(value);
    await estimate.click();
    await expect(card.getByRole('alert')).toContainText('Confirm an isolated peak');
    await card.getByRole('checkbox',{name:/Reviewed peak/}).check();
    await card.getByRole('checkbox',{name:/Width is for one spectral line/}).check();
    await estimate.click();
    await expect(card).toContainText('41.123 nm');
    await expect(card).toContainText('Instrument broadening has not been removed');
    await card.getByRole('button',{name:'Add report to project'}).click();
    await expect(card).toContainText('Report from project');
    const header=page.locator('.app-header');
    await header.getByRole('button',{name:'Undo',exact:true}).click();
    await expect(card.getByText('Report from project',{exact:true})).toHaveCount(0);
    await header.getByRole('button',{name:'Redo',exact:true}).click();
    await expect(card).toContainText('Report from project');
    await page.evaluate(()=>{Reflect.get(window,'xrdTest').saved=[];});
    await page.locator('.app-header').getByRole('button',{name:'Save',exact:true}).click();
    await expect.poll(()=>page.evaluate(()=>Reflect.get(window,'xrdTest').saved.length)).toBeGreaterThan(0);
    const text=await page.evaluate(()=>new TextDecoder().decode(Uint8Array.from(Reflect.get(window,'xrdTest').saved)));
    const saved=JSON.parse(text);
    expect(saved.datasets).toEqual(input.datasets);
    expect(saved.calculations).toEqual(input.calculations);
    expect(saved.extensions.apioScherrerManualV1.report.limitations).toContain('instrument-broadening-not-removed');
    const reopened=await open(page,text);
    await expect(reopened).toContainText('Report from project');
    await expect(reopened).toContainText('41.123 nm');
    await expect(reopened).toContainText('This is not particle size');
    await reopened.getByRole('button',{name:'Save CSV report'}).click();
    await expect(reopened.getByRole('status')).toContainText('CSV report saved');
    const csv=await page.evaluate(()=>String(Reflect.get(window,'scherrerCsvTest')));
    expect(csv).toContain('41.122615209230204');
    expect(csv).toContain('Instrument broadening has not been removed');
});