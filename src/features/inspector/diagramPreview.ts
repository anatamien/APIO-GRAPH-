import type {DiagramTable} from '../../domain/diagramTable';
import {tableDisplayText} from '../../domain/tableNumberFormat';

/** This is the editor grid, not the document geometry. Work is bounded to 1000 cells. */
export function diagramPreview(table:DiagramTable,fontPx:number){
 const texts=table.cells.map(cell=>tableDisplayText(cell.text,cell.numberFormat).map(part=>part.text).join(''));
 const widths=table.columns.map((_,column)=>{
  let longest=0;
  for(let row=0;row<table.rows.length;row++)for(const line of texts[row*table.columns.length+column].split('\n'))longest=Math.max(longest,[...line].length);
  return Math.max(90,Math.min(320,Math.ceil(longest*fontPx*.62+12)));
 });
 const offsets=[0];for(const width of widths)offsets.push(offsets.at(-1)!+width);
 return {texts,widths,offsets,width:offsets.at(-1)!};
}
