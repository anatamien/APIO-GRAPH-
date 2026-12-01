import {describe,it,expect} from 'vitest'
import {virtualRows} from '../../src/features/table/virtualRows'
describe('bounded data-table scrolling',()=>{
 it('reaches and can render the final row beyond browser height limits',()=>{
  for(const count of [0,1,10000,100000,1000000,100000000]) {
   const bottom=virtualRows(count,34,409,Number.MAX_SAFE_INTEGER,34)
   expect(bottom.last).toBe(count)
   expect(bottom.physicalHeight).toBeLessThanOrEqual(8_000_000)
   expect(bottom.last-bottom.first).toBeLessThan(30)
   expect(bottom.before+(bottom.last-bottom.first)*34+bottom.after).toBeCloseTo(bottom.physicalHeight,5)
   expect(bottom.before).toBeGreaterThanOrEqual(0)
  }
 })
 it('keeps visible rows at their real height and within the scroll track throughout a million rows',()=>{
  let previous=0
  for(const top of [0,1,40,120,1000,1_000_000,4_000_000,7_999_625]) {
   const r=virtualRows(1_000_000,34,409,top,34)
   expect(r.first).toBeGreaterThanOrEqual(previous); previous=r.first
   expect(r.before+(r.last-r.first)*34+r.after).toBeCloseTo(r.physicalHeight,5)
   expect(r.logicalTop).toBeGreaterThanOrEqual(r.first*34)
   expect(r.logicalTop).toBeLessThan(r.last*34)
   expect(r.before+r.shift).toBeCloseTo(r.first*34-(r.logicalTop-top),5)
  }
 })
 it('retains ordinary scrolling for small data and maps row jumps to the same viewport',()=>{
  expect(virtualRows(100,34,360,340,34)).toMatchObject({first:6,before:204,logicalTop:340})
  const rows=virtualRows(1_000_000,34,409,0,34)
  const middle=virtualRows(1_000_000,34,409,rows.scrollForRow(500000),34)
  expect(middle.first).toBeLessThanOrEqual(500000)
  expect(middle.last).toBeGreaterThan(500000)
  expect(virtualRows(1_000_000,34,409,rows.scrollForRow(999999),34).last).toBe(1_000_000)
 })
})
