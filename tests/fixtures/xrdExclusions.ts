import {refinedXrdFixture} from './xrdRefinement';
/** Transport/document fixture; all scientific accuracy checks use real Rust. */
export function excludedXrdFixture(){
 const fixture=refinedXrdFixture(),ranges:[number,number][]=[[12,13],[15,16]];
 fixture.parameters.settings.excluded_ranges=ranges;
 fixture.result.engine_version='apio-xrd-3';fixture.result.refinement!.warm_start='masked-pattern-search-v1';
 fixture.result.exclusions={ranges:structuredClone(ranges),included_count:58,excluded_count:22};
 fixture.result.weights=Array.from(fixture.result.x,x=>ranges.some(([a,b])=>x>=a&&x<=b)?0:1/50);
 return fixture;
}
