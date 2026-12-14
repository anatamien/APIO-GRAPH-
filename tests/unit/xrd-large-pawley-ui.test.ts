import {createElement} from 'react';
import {renderToStaticMarkup} from 'react-dom/server';
import {describe,expect,it,vi} from 'vitest';
import {translate} from '../../src/app/i18n';
import {DecompositionControls} from '../../src/features/analysis/xrd/DecompositionControls';
import {changeXrdMethod,setLargeDecomposition} from '../../src/features/analysis/xrd/decompositionMode';
import type {XrdDecompositionReport,XrdDecompositionSettings} from '../../src/features/analysis/xrd/types';
import {XrdReport} from '../../src/features/analysis/xrd/XrdReport';
import {xrdFixture} from '../fixtures/xrd';

const dense:XrdDecompositionSettings={method:'pawley',refine_cell:true,refine_zero:true,refine_width:true,gaussian_fwhm_deg:.14,lorentzian_fwhm_deg:.09};
function controls(decomposition:XrdDecompositionSettings,language:'ru'|'en'='en'){
 const onChange=vi.fn();
 const html=renderToStaticMarkup(createElement(DecompositionControls,{settings:{...xrdFixture().parameters.settings,decomposition},onChange,disabled:false,t:translate(language)}));
 expect(onChange).not.toHaveBeenCalled();
 return html;
}

describe('opt-in large fixed Pawley and Le Bail',()=>{
 it('switches all three refinements off together and restores the legacy shape when disabled',()=>{
  const before=structuredClone(dense),large=setLargeDecomposition(dense,true);
  expect(large).toEqual({...dense,solver:'large-fixed-v1',refine_cell:false,refine_width:false,refine_zero:false});
  expect(dense).toEqual(before);
  const legacy=setLargeDecomposition(large,false);
  expect(legacy).not.toHaveProperty('solver');
  expect(legacy.refine_cell||legacy.refine_width||legacy.refine_zero).toBe(false);
  const sharing=setLargeDecomposition({...dense,method:'le-bail'},true);
  expect(sharing).toEqual({...large,method:'le-bail',solver:'large-fixed-le-bail-v1'});
  expect(setLargeDecomposition(sharing,false)).not.toHaveProperty('solver');
 });
 it('never restores a solver implicitly from another method or a cached decomposition',()=>{
  const p=changeXrdMethod(xrdFixture().parameters,'pawley');
  const large=setLargeDecomposition(p.settings.decomposition!,true);
  p.settings.decomposition=large;
  const leBail=changeXrdMethod(p,'le-bail'),structural=changeXrdMethod(p,'structural');
  expect(leBail.settings.decomposition).not.toHaveProperty('solver');
  expect(changeXrdMethod(leBail,'pawley').settings.decomposition).not.toHaveProperty('solver');
  expect(changeXrdMethod(structural,'pawley',undefined,large).settings.decomposition).not.toHaveProperty('solver');
  expect(p.settings.decomposition.solver).toBe('large-fixed-v1');
  leBail.settings.decomposition=setLargeDecomposition(leBail.settings.decomposition!,true);
  expect(changeXrdMethod(leBail,'pawley').settings.decomposition).not.toHaveProperty('solver');
  expect(changeXrdMethod(structural,'le-bail',undefined,leBail.settings.decomposition).settings.decomposition).not.toHaveProperty('solver');
 });
 it('labels each opt-in by method and keeps fixed widths editable',()=>{
  const label='Large Pawley (fixed geometry)';
  const sharing={...dense,method:'le-bail'} as const;
  expect(controls(sharing)).not.toContain(label);
  expect(controls(sharing)).toContain('Large Le Bail (fixed geometry)');
  expect(controls(setLargeDecomposition(sharing,true))).not.toMatch(/Refine (global widths|zero shift|unit cell)/);
  expect(controls(dense)).toContain(label);
  const fixed=controls(setLargeDecomposition(dense,true));
  expect(fixed).toContain(label);
  expect(fixed).toContain('Gaussian FWHM G');
  expect(fixed).not.toMatch(/Refine (global widths|zero shift|unit cell)/);
  expect(controls(setLargeDecomposition(dense,true),'ru')).toContain('фиксированная геометрия');
 });
 for(const language of ['ru','en'] as const)for(const method of ['pawley','le-bail'] as const)it(`distinguishes unassessed ${method} diagnostics from convergence or absent overlap (${language})`,()=>{
  const t=translate(language),{result}=xrdFixture();
  const decomposition:XrdDecompositionReport={
   method,intensity_constraint:'nonnegative',stop:method==='pawley'?'converged':'iteration-limit',iterations:method==='pawley'?32:5000,evaluations:1,
   phases:[{id:'p',name:'Phase',space_group:'P 1',cell:{a:4,b:5,c:6,alpha:90,beta:90,gamma:90},diagnostics:[]}],
   groups:[{id:'p/1',phase_id:'p',hkls:[[1,0,0]],two_theta_deg:26.3,integrated_intensity:21.5,sigma:null,inseparable:false}],
   intensity_rank:null,intensity_condition:null,correlations:null,gaussian_fwhm_deg:.14,lorentzian_fwhm_deg:.09,notes:[],
  };
  const data={...result,version:1 as const,wpd:null,phases:[],engine_version:method==='pawley'?'apio-xrd-9':'apio-xrd-10',decomposition};
  const html=renderToStaticMarkup(createElement(XrdReport,{data,t}));
  const unavailable=language==='ru'?'Не оценивалось':'Not evaluated';
  expect(html.split(unavailable).length-1).toBeGreaterThanOrEqual(4);
  if(method==='le-bail'){
   expect(html).toContain('Le Bail');
   expect(html).toContain(t('decomposition.notConverged'));
   expect(html).toContain(t('decomposition.stop.iteration-limit'));
  }else{
   expect(html).toContain('Pawley');
   expect(html).not.toContain(t('decomposition.notConverged'));
  }
  expect(html).toContain(t('decomposition.correlations'));
  expect(html).toContain('21.5');
  expect(html).not.toContain(t('decomposition.overlapHint'));
  expect(html).not.toContain(t('decomposition.inseparable'));
  expect(html).not.toMatch(/0 \/ 1|decomposition\./);
 });
});
