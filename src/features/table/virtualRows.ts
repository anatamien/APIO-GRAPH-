// Keep physical scroll height below browser layout limits; rows retain their
// normal height around the viewport while the scrollbar covers the full data.
const MAX_SCROLL_BODY = 8_000_000
export function virtualRows(count:number, rowHeight:number, viewport:number, scrollTop:number, header=0) {
 const logicalHeight=count*rowHeight, physicalHeight=Math.min(logicalHeight,MAX_SCROLL_BODY)
 const logicalMax=Math.max(0,logicalHeight+header-viewport), physicalMax=Math.max(0,physicalHeight+header-viewport)
 const physicalTop=Math.max(0,Math.min(physicalMax,scrollTop))
 const logicalTop=physicalMax?physicalTop*logicalMax/physicalMax:0
 const first=Math.max(0,Math.min(Math.max(0,count-1),Math.floor(logicalTop/rowHeight)-4))
 const last=Math.min(count,first+Math.ceil(viewport/rowHeight)+9)
 const before=Math.max(0,first*rowHeight-(logicalTop-physicalTop))
 const after=Math.max(0,physicalHeight-before-(last-first)*rowHeight)
 const shift=Math.min(0,first*rowHeight-(logicalTop-physicalTop))
 return {first,last,before,after,shift,physicalHeight,logicalTop,
  scrollForRow:(index:number)=>logicalMax?Math.max(0,Math.min(logicalMax,index*rowHeight))*physicalMax/logicalMax:0}
}
