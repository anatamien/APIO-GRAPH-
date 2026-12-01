import {describe,it,expect} from 'vitest';
import {createElement} from 'react';
import {renderToStaticMarkup} from 'react-dom/server';
import {createProject,addPairs,makeObject} from '../../src/domain/model';
import {histogram,histogramEdges} from '../../src/domain/math/histogram';
import {setPlotKind,plottedBounds,seriesBins} from '../../src/domain/seriesPlots';
import {fitContent} from '../../src/domain/fitContent';
import {createCoordinates,anchorPixel,snapIndex,pointAnchor,fitView} from '../../src/domain/geometry';
import {serialize,deserialize,validateProject} from '../../src/domain/project';
import {editPoint,History} from '../../src/domain/commands';
import {histogramDocument} from '../../src/features/analysis/histogramDocument';
import {recomputeProject} from '../../src/features/analysis/operations';
import {datasetUnits,removeDataNode} from '../../src/domain/dependencies';
import {ChartScene} from '../../src/features/chart/ChartScene';
import {renderSvg} from '../../src/features/export/svgRenderer';
import {renderProject,previewProject} from '../../src/features/export/previewProject';
import {ownXYOrigin} from '../fixtures/origin';
import {convertOrigin} from '../../src/features/origin/convert';
import {appendOrigin} from '../../src/features/origin/append';
const observations=(values:number[])=>values.map((y,x)=>({x,y}));
describe('histogram numerical contract',()=>{
 it('counts every observation once, retains duplicates and puts boundary maxima in the last bin',()=>{
  const input=observations([0,1,1,2,3,4]),before=structuredClone(input),r=histogram(input,{bins:4});
  expect(r.points).toEqual([{x:.5,y:1},{x:1.5,y:2},{x:2.5,y:1},{x:3.5,y:2}]);expect(r.points.reduce((n,p)=>n+p.y,0)).toBe(6);expect(input).toEqual(before);
 });
 it('normalizes proportions to one and density area to one including unequal representable widths',()=>{
  const input=observations([-3,-2,-2,0,1,2,8]);
  expect(histogram(input,{bins:5,normalization:'probability'}).points.reduce((n,p)=>n+p.y,0)).toBeCloseTo(1,14);
  const r=histogram(input,{bins:5,normalization:'density'}),edges=histogramEdges(-3,8,5);expect(r.points.reduce((n,p,i)=>n+p.y*(edges[i+1]-edges[i]),0)).toBeCloseTo(1,14);
 });
 it('accepts one observation and constant samples, and keeps signed-zero sources unchanged',()=>{
  for(const values of [[5],[2,2,2],[-0,0]]){const input=observations(values),r=histogram(input);expect(r.points).toHaveLength(1);expect(r.points[0].y).toBe(values.length);expect(Object.is(input[0].y,values[0])).toBe(true)}
  expect(histogram(observations([2,2]),{bins:20}).points).toHaveLength(20);
 });
 it('selects X or Y without sorting or discarding repeated positions',()=>{
  const input=[{x:5,y:-1},{x:5,y:0},{x:7,y:1}];expect(histogram(input,{field:'x',bins:2}).points.map(p=>p.y)).toEqual([2,1]);expect(histogram(input,{field:'y',bins:2}).points.map(p=>p.y)).toEqual([1,2]);
 });
 it('bounds resources and rejects nonfinite inputs, invalid options and indistinguishable bin edges',()=>{
  for(const bins of [0,1.5,4097,Infinity])expect(()=>histogram(observations([1,2]),{bins})).toThrow('HISTOGRAM_BINS');
  expect(()=>histogram([])).toThrow('MATH_POINTS');expect(()=>histogram([{x:0,y:NaN}])).toThrow('MATH_NONFINITE_INPUT');expect(()=>histogram(observations([1]),{normalization:'oops'})).toThrow('HISTOGRAM_OPTIONS');
  expect(()=>histogram(observations([1e16,1e16+2]),{bins:20})).toThrow('HISTOGRAM_RESOLUTION');expect(histogram(observations([1e16,1e16+2])).points.length).toBeLessThan(4);
 });
 it('handles large opposite signs and constant extreme values without infinity',()=>{
  for(const values of [[-1e308,0,1e308],[Number.MAX_VALUE,Number.MAX_VALUE],[-Number.MAX_VALUE]]){const r=histogram(observations(values));expect(r.points.every(p=>Number.isFinite(p.x)&&Number.isFinite(p.y))).toBe(true);expect(r.points.reduce((n,p)=>n+p.y,0)).toBe(values.length)}
 });
});
describe('plot integration and scientific state',()=>{
 it.each(['columns','bars','area','stem','step'] as const)('renders %s with unchanged measurements and roundtrips the new schema',kind=>{
  const original=addPairs(createProject(),observations([2,-3,5]),'Source'),p=setPlotKind(original,original.series[0].id,kind),svg=renderSvg(p,{width:800,height:500});
  expect(p.datasets).toBe(original.datasets);expect(p.schemaVersion).toBe('1.4.0');expect(validateProject(p).errors).toEqual([]);expect(deserialize(serialize(p)).project.series[0].plot?.kind).toBe(kind);
  expect(svg).not.toContain('NaN');expect(svg).not.toContain('Infinity');if(kind!=='step')expect(svg).toContain(`data-plot-path="${kind}"`);
 });
 it('includes bar width, sign, baseline and horizontal orientation in F9 bounds',()=>{
  let p=addPairs(createProject(),[{x:1,y:5},{x:2,y:-3}],'Source');p=setPlotKind(p,p.series[0].id,'columns');p.series[0].plot={...p.series[0].plot!,width:2,baseline:1};
  expect(plottedBounds(p,p.datasets[0],p.series[0])).toEqual({minX:0,maxX:3,minY:-3,maxY:5});p=setPlotKind(p,p.series[0].id,'bars');const v=fitContent(p,1200,800);expect(v.xMin).toBeLessThan(-3);expect(v.yMin).toBeLessThan(0);expect(v.yMax).toBeGreaterThan(3);
 });
 it('maps horizontal error bars and point-linked objects to the displayed coordinates, then detaches safely',()=>{
  let p=addPairs(createProject(),[{x:2,y:8,errorX:.5,errorY:1}],'Source');p=fitView(setPlotKind(p,p.series[0].id,'bars'));const c=createCoordinates(p,800,600),hits=snapIndex(p,c)(c.x(8),c.y(2));expect(hits).toHaveLength(1);
  const anchor=pointAnchor(hits[0]);expect(anchor).toMatchObject({seriesId:p.series[0].id,fallbackX:2,fallbackY:8});expect(anchorPixel(p,anchor,c)).toEqual({x:c.x(8),y:c.y(2)});
  p.objects=[makeObject('text',[anchor],'Linked')];const markup=renderToStaticMarkup(createElement(ChartScene,{p,width:800,height:600}));expect(markup).toContain('data-error-bars');expect(validateProject(p).errors).toEqual([]);
  const removed=removeDataNode(p,`series:${p.series[0].id}`,true,c);expect(removed.objects[0].anchors[0].mode).toBe('data');
 });
 it('creates an independent histogram tab with source IDs, unit metadata, dependencies and re-computation intact',()=>{
  const source=addPairs(createProject(),observations([0,1,1,2]),'Exact source');source.axes.x.unit='s';source.axes.y.unit='mW';const params={field:'y',bins:2,normalization:'density'},r=histogram(source.datasets[0].points,params),p=histogramDocument(source,source.series[0].id,params,r,'Distribution',{x:'Signal',y:'Density'});
  expect(source.series[0].visible).toBe(true);expect(p.datasets[0]).toBe(source.datasets[0]);expect(p.series[0].visible).toBe(false);expect(p.series.at(-1)?.plot?.kind).toBe('histogram');expect(p.project.id).not.toBe(source.project.id);expect(datasetUnits(p,p.datasets.at(-1)!.id)).toEqual({x:'mW',y:'1/(mW)'});expect(validateProject(p).errors).toEqual([]);
  const edited=editPoint(p,p.datasets[0].id,p.datasets[0].points[0].id,{x:0,y:1}),updated=recomputeProject(edited);expect(edited.calculations[0].status).toBe('outdated');expect(updated.calculations[0].status).toBe('valid');expect(updated.datasets[0].points[0].y).toBe(1);expect(validateProject(updated).errors).toEqual([]);expect(source.datasets[0].points[0].y).toBe(0);
 });
 it('retains the selected dependency chain without carrying unrelated measurement arrays into a histogram tab',()=>{
  const source=addPairs(addPairs(createProject(),observations([0,1,1,2]),'Selected'),observations([100,200]),'Unrelated'),params={bins:2};
  const p=histogramDocument(source,source.series[0].id,params,histogram(source.datasets[0].points,params),'Distribution',{x:'Value',y:'Count'});
  expect(p.datasets.map(d=>d.name)).toEqual(['Selected','Distribution']);expect(p.series.map(s=>s.name)).toEqual(['Selected','Distribution']);expect(source.datasets).toHaveLength(2);expect(validateProject(p).errors).toEqual([]);
 });
 it('records type changes in visual history, supports undo, and still accepts old projects',()=>{
  const p=addPairs(createProject(),observations([1,2]),'Source'),history=new History(p);history.execute('SetPlotType',q=>setPlotKind(q,q.series[0].id,'columns'));expect(history.canUndo).toBe(true);history.undo();expect(history.current.series[0].plot).toBeUndefined();history.redo();expect(history.current.series[0].plot?.kind).toBe('columns');
  for(const v of ['1.0.0','1.1.0','1.2.0','1.3.0'])expect(validateProject({...p,schemaVersion:v}).errors).toEqual([]);
 });
 it('rejects new plot records in legacy schemas and histogram styles without their calculated result',()=>{
  const p=addPairs(createProject(),observations([1,2]),'Source');p.series[0].plot={kind:'columns'};expect(validateProject(p).errors.length).toBeGreaterThan(0);p.schemaVersion='1.4.0';p.series[0].plot={kind:'histogram'};expect(validateProject(p).errors).toContain(`/series/${p.series[0].id}: HISTOGRAM_RESULT_MISSING`);
 });
 it('retains full histogram edges and bins in export and reduced previews, without unit placeholders',()=>{
  const source=addPairs(createProject(),observations([0,1,1,2]),'Source'),params={field:'y',bins:64,normalization:'density'},p=histogramDocument(source,source.series[0].id,params,histogram(source.datasets[0].points,params),'Distribution',{x:'Value',y:'Density'}),s=p.series.at(-1)!;
  expect(seriesBins(renderProject(p),s)).toHaveLength(65);expect(previewProject(p,8).datasets.at(-1)!.points).toHaveLength(64);expect(datasetUnits(p,p.datasets.at(-1)!.id).y).toBe('');
 });
 it.each([[203,'columns'],[204,'area'],[215,'bars']] as const)('restores Origin type %i and appends it without changing measurement values',async(type,kind)=>{
  const {model,resources}=await ownXYOrigin();model.nodes.find(n=>n.id==='curve0')!.properties.plotType=type;
  const p=convertOrigin(model,resources,{nodeId:'page',encoding:'utf-8'}),base=addPairs(createProject(),observations([3,5]),'Kept'),appended=appendOrigin(base,p.project);
  expect(p.project.series[0].plot?.kind).toBe(kind);expect(p.issues.some(i=>i.code==='ORIGIN_PLOT_STYLE_APPROXIMATION')).toBe(true);expect(appended.schemaVersion).toBe('1.4.0');expect(appended.datasets[0]).toBe(base.datasets[0]);expect(validateProject(appended).errors).toEqual([]);
 });
});
