import { describe, expect, it } from 'vitest';
import { parseHosts,parsePorts,scanPreview,subnetPreview } from './validation';
describe('bounded form inputs',()=>{
  it('parses and deduplicates ports',()=>expect(parsePorts('22, 80-82; 22')).toEqual([22,80,81,82]));
  it('rejects invalid ranges',()=>{for(const value of ['','0','1-65536','65536','90-80','2e3']) expect(()=>parsePorts(value)).toThrow();});
  it('allows a larger bounded port range',()=>expect(parsePorts('1-65535')).toHaveLength(65535));
  it('deduplicates hosts',()=>expect(parseHosts('127.0.0.1, ::1 127.0.0.1')).toEqual(['127.0.0.1','::1']));
});
describe('network form previews',()=>{
  it('counts overlapping and disjoint port ranges without expansion',()=>{
    expect(scanPreview('127.0.0.1, ::1','22, 20-25, 25-30, 80')).toEqual({hosts:2,ports:12,total:24,issue:null});
    expect(scanPreview('127.0.0.1','1-65535')).toEqual({hosts:1,ports:65535,total:65535,issue:null});
    expect(scanPreview('127.0.0.1 ::1','1-65535')).toMatchObject({issue:'limit'});
    expect(scanPreview('','22')).toEqual({issue:'hosts'});
    expect(scanPreview('127.0.0.1','99-80')).toEqual({issue:'ports'});
  });
  it('normalizes private IPv4 subnet and excludes network/broadcast',()=>{
    expect(subnetPreview('192.168.50.106/24')).toEqual({network:'192.168.50.0/24',first:'192.168.50.1',last:'192.168.50.254',total:254});
    expect(subnetPreview('10.0.0.255/30')).toEqual({network:'10.0.0.252/30',first:'10.0.0.253',last:'10.0.0.254',total:2});
    for(const input of ['127.0.0.1/24','8.8.8.8/24','172.32.0.1/24','192.168.01.1/24','10.0.0.1/23','10.0.0.1/31','10.0.0.256/24'])expect(subnetPreview(input)).toBeNull();
  });
});
