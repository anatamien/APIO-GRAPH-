import {createElement} from 'react';
import {renderToStaticMarkup} from 'react-dom/server';
import {describe,expect,it} from 'vitest';
import {translate} from '../../src/app/i18n';
import {XrdReport} from '../../src/features/analysis/xrd/XrdReport';
import {captureStructuralMode,changeXrdMethod} from '../../src/features/analysis/xrd/decompositionMode';
import type {XrdDecompositionReport} from '../../src/features/analysis/xrd/types';
import {xrdFixture} from '../fixtures/xrd';

const report:XrdDecompositionReport={method:'pawley',intensity_constraint:'nonnegative',stop:'iteration-limit',iterations:40,evaluations:41,
 phases:[{id:'reference',name:'Synthetic cubic reference',space_group:'P m -3 m',cell:{a:5,b:5,c:5,alpha:90,beta:90,gamma:90},diagnostics:['Explicit cubic symmetry.']}],
 groups:[{id:'reference/1',phase_id:'reference',hkls:[[1,0,0],[0,1,0]],two_theta_deg:17.72,integrated_intensity:12,sigma:null,inseparable:true}],
 intensity_rank:1,intensity_condition:1,correlations:[],gaussian_fwhm_deg:.15,lorentzian_fwhm_deg:.1,notes:['Fixed independent background.']};

describe('decomposition results have their own scientific report',()=>{
 for(const language of ['en','ru'] as const)it(`shows ${language} intensity and convergence diagnostics without structural claims`,()=>{
  const {result}=xrdFixture(),data=Object.assign({...result,version:1 as const,wpd:null,phases:[],engine_version:'apio-xrd-7'}, {decomposition:report});
  const html=renderToStaticMarkup(createElement(XrdReport,{data,t:translate(language)}));
  expect(html).toContain('Pawley');
  expect(html).toContain(language==='en'?'Iteration limit':'Предел итераций');
  expect(html).toContain(language==='en'?'Inseparable':'Неразделимы');
  expect(html).toContain('17.72');
  expect(html).toContain(language==='en'?'No quantitative phase fractions':'Количественные доли фаз');
  expect(html).not.toContain(language==='en'?'Model fraction':'Модельная доля');
  expect(html).not.toContain(language==='en'?'Fractions are normalized':'Доли нормированы');
  expect(html).not.toContain('D, Å');
 });
});

describe('changing diffraction methods preserves shared edits and clears incompatible assumptions',()=>{
 it('does not silently reinterpret FCJ dimensions or a linked Gaussian calibration',()=>{
  const {parameters}=xrdFixture();parameters.settings.profile_model='fcj-voigt';parameters.settings.fcj_geometry={model:'parallel-rectangular',radius_mm:200,sample_height_mm:2,detector_height_mm:3};parameters.settings.instrument=[0,.01,.04];parameters.settings.layered=true;parameters.calibrationId='calibration';parameters.calibrationConditionsConfirmed=true;parameters.refinement={version:1,algorithm:'bounded-lm-v1',overrides:[],links:[]};
  const before=structuredClone(parameters),snapshot=captureStructuralMode(parameters),next=changeXrdMethod(parameters,'pawley',snapshot);
  expect(next.settings).toMatchObject({profile_model:'voigt',instrument:null,layered:false,wpd:false,decomposition:{method:'pawley'}});
  expect(next.settings.fcj_geometry).toBeUndefined();expect(next.calibrationId).toBeUndefined();expect(next.calibrationConditionsConfirmed).toBeUndefined();expect(next.refinement).toBeUndefined();expect(parameters).toEqual(before);
  next.settings.wavelength=1.2;next.settings.excluded_ranges=[[12,13]];
  const restored=changeXrdMethod(next,'structural',snapshot);
  expect(restored.settings).toMatchObject({profile_model:'fcj-voigt',instrument:[0,.01,.04],layered:true,wpd:true,wavelength:1.2,excluded_ranges:[[12,13]],fcj_geometry:before.settings.fcj_geometry});
  expect(restored.calibrationId).toBe('calibration');expect(restored.refinement).toEqual(before.refinement);expect(restored.settings.decomposition).toBeUndefined();
 });
 it('retains explicit decomposition widths across methods and enables a structural masked recipe on return',()=>{
  const {parameters}=xrdFixture(),next=changeXrdMethod(parameters,'pawley');next.settings.instrument=[0,0,.01];next.settings.decomposition!.gaussian_fwhm_deg=.3;next.settings.excluded_ranges=[[12,13]];
  const other=changeXrdMethod(next,'le-bail');expect(other.settings.decomposition).toMatchObject({method:'le-bail',gaussian_fwhm_deg:.3});expect(other.settings.instrument).toEqual([0,0,.01]);expect(other.refinement).toBeUndefined();
  const restored=changeXrdMethod(other,'structural');expect(restored.refinement).toEqual({version:1,algorithm:'bounded-lm-v1',overrides:[],links:[]});expect(restored.settings.profile_model).toBeUndefined();expect(restored.settings.instrument).toBeNull();
 });
});
