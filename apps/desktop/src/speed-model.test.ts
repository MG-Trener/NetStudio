import {describe,it,expect} from 'vitest';
import {speedSeries} from './speed-model';
describe('speed samples',()=>{
  it('calculates decimal Mbps using measured intervals',()=>{
    expect(speedSeries([{elapsedMicros:0,bytes:0},{elapsedMicros:200000,bytes:2500000}])).toEqual([{seconds:0.2,mbps:100}]);
  });
  it('omits invalid intervals and handles idle intervals',()=>{
    expect(speedSeries([{elapsedMicros:0,bytes:0},{elapsedMicros:0,bytes:100},{elapsedMicros:200000,bytes:100}])).toEqual([{seconds:0.2,mbps:0}]);
    expect(speedSeries([{elapsedMicros:0,bytes:200},{elapsedMicros:1,bytes:100}])).toEqual([]);
  });
});
