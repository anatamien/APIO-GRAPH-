import {canvasViewBox} from '../../domain/sheetViewport';
import {renderToStaticMarkup} from 'react-dom/server';
import type {ProjectDocument} from '../../domain/model';
import type {RenderOptions} from '../chart/ChartScene';
import {PageScene} from '../chart/PageScene';
export type SvgRenderOptions=RenderOptions&{dimensionsMm?:{width:number;height:number}};
export function renderSvg(p:ProjectDocument,options:SvgRenderOptions):string {
 const dpi=options.dpi??96;
 if(!Number.isFinite(dpi)||dpi<36||dpi>2400)throw new Error('INVALID_DPI');
 const width=options.width*96/dpi,height=options.height*96/dpi;
 return '<?xml version="1.0" encoding="UTF-8"?>\n'+renderToStaticMarkup(<svg xmlns="http://www.w3.org/2000/svg" width={options.dimensionsMm?`${options.dimensionsMm.width}mm`:options.width} height={options.dimensionsMm?`${options.dimensionsMm.height}mm`:options.height} viewBox={canvasViewBox(p,width,height)}><PageScene p={p} {...options} width={width} height={height}/></svg>);
}
