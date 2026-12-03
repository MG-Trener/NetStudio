import {describe,it,expect} from 'vitest';
import {scanRate,scanEta,formatScanTime} from './scan-metrics';
describe('scan metrics',()=>{
  it('waits for sufficient samples before estimating',()=>{
    expect(scanEta(100,7,10000)).toBeNull();
    expect(scanEta(100,50,4999)).toBeNull();
    expect(scanRate(0,10000)).toBeNull();
  });
  it('uses observed throughput and does not estimate invalid counts',()=>{
    expect(scanRate(50,10000)).toBe(5);
    expect(scanEta(100,50,10000)).toBe(10000);
    expect(scanEta(100,100,10000)).toBe(0);
    expect(scanEta(100,101,10000)).toBeNull();
    expect(scanEta(100,50,NaN)).toBeNull();
    expect(formatScanTime(3661000)).toBe('1:01:01');
  });
});
