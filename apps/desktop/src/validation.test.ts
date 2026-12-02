import { describe, expect, it } from 'vitest';
import { parseHosts,parsePorts } from './validation';
describe('bounded form inputs',()=>{
  it('parses and deduplicates ports',()=>expect(parsePorts('22, 80-82; 22')).toEqual([22,80,81,82]));
  it('rejects invalid ranges',()=>{for(const value of ['','0','1-8193','65536','90-80','2e3']) expect(()=>parsePorts(value)).toThrow();});
  it('allows a larger bounded port range',()=>expect(parsePorts('1-8192')).toHaveLength(8192));
  it('deduplicates hosts',()=>expect(parseHosts('127.0.0.1, ::1 127.0.0.1')).toEqual(['127.0.0.1','::1']));
});
