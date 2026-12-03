import {describe,expect,it} from 'vitest';
import {lanAddress,speedIssues,type SpeedFields} from './speed-model';
const client:SpeedFields={role:'client',target:'192.168.1.10',source:'',peer:'',port:'55201',code:'00112233-4455-6677-8899-aabbccddeeff'};
describe('speed form preflight',()=>{
  it('accepts private and loopback IPv4 without permissive number coercion',()=>{
    for(const ip of ['10.0.0.1','172.16.0.1','172.31.0.1','192.168.1.10'])expect(lanAddress(ip)).toBe('private');
    expect(lanAddress('127.0.0.1')).toBe('loopback');
    for(const ip of ['8.8.8.8','0.0.0.0','172.32.0.1','192.168.1.256','192.168.01.1','192.168.1','192.168.1.1e0','::1'])expect(lanAddress(ip)).toBeNull();
  });
  it('validates client code and address compatibility',()=>{
    expect(speedIssues(client)).toEqual([]);
    expect(speedIssues({...client,code:'',port:'22',source:'127.0.0.1'})).toEqual(['port','source','code']);
  });
  it('validates server without a client code',()=>{
    expect(speedIssues({...client,role:'server',peer:'192.168.1.20',code:''})).toEqual([]);
    expect(speedIssues({...client,role:'server',peer:'127.0.0.1'})).toEqual(['peer']);
  });
});
