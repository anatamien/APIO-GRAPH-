import {describe,expect,it} from 'vitest';
import {assertRadiationLines,validRadiationLines} from '../../src/features/analysis/xrd/spectrum';
import {changeXrdMethod} from '../../src/features/analysis/xrd/decompositionMode';
import {initialXrdSettings,type XrdParameters} from '../../src/features/analysis/xrd/types';

const lines=[1.57,1.53,1.54,1.55,1.56].map((wavelength_a,i)=>({wavelength_a,relative_intensity:i+1}));
function parameters():XrdParameters{
 const s=changeXrdMethod({phases:[],weightMode:'counting',settings:initialXrdSettings()},'pawley');
 s.settings={...s.settings,radiation_lines:structuredClone(lines),wavelength:lines[0].wavelength_a,wavelength2:null,ratio:0};return s;
}

describe('explicit XRD radiation lines',()=>{
 it('validates, preserves order on a Pawley to Le Bail switch, and never truncates to structural',()=>{
  const p=parameters();expect(()=>assertRadiationLines(p.settings)).not.toThrow();
  expect(changeXrdMethod(p,'le-bail').settings.radiation_lines).toEqual(lines);
  expect(changeXrdMethod(p,'structural').settings).toMatchObject({wavelength:0,wavelength2:null,ratio:0});
  expect(changeXrdMethod(p,'structural').settings).not.toHaveProperty('radiation_lines');
 });
 it('rejects empty, duplicate, nonfinite, over-limit, or unrepresentable weights',()=>{
  expect(validRadiationLines([])).toBe(false);
  expect(validRadiationLines([...lines,...lines])).toBe(false);
  expect(validRadiationLines([lines[0],lines[0]])).toBe(false);
  expect(validRadiationLines([{...lines[0],relative_intensity:NaN}])).toBe(false);
  expect(validRadiationLines([{...lines[0],relative_intensity:5e-324},{...lines[1],relative_intensity:1e308}])).toBe(false);
 });
 it('rejects explicit lists on unsupported modes and conflicting legacy scalar fields',()=>{
  const p=parameters();
  expect(()=>assertRadiationLines({...p.settings,decomposition:undefined})).toThrow('XRD_RADIATION_LINES_MODE');
  expect(()=>assertRadiationLines({...p.settings,wpd:true})).toThrow('XRD_RADIATION_LINES_MODE');
  expect(()=>assertRadiationLines({...p.settings,wavelength2:1.55})).toThrow('XRD_RADIATION_LINES');
  expect(()=>assertRadiationLines({...p.settings,ratio:.5})).toThrow('XRD_RADIATION_LINES');
  expect(()=>assertRadiationLines({...p.settings,wavelength:1.55})).toThrow('XRD_RADIATION_LINES');
 });
});
