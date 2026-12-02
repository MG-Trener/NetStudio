import {describe,it,expect} from 'vitest';
import {scopeFor,candidate,observed,ipOrder,type DiscoveryRow} from './discovery-model';
const unresolved:DiscoveryRow={ip:'192.168.50.10',mac:null,state:'not_confirmed',osCode:31,ping:{status:'timeout',rttMs:null}};
describe('local discovery evidence',()=>{
  it('suggests a bounded subnet inside the selected address prefix',()=>{
    expect(scopeFor({ip:'192.168.50.106',prefix:24})).toBe('192.168.50.0/24');
    expect(scopeFor({ip:'192.168.50.106',prefix:28})).toBe('192.168.50.96/28');
    expect(scopeFor({ip:'10.12.34.56',prefix:8})).toBe('10.12.34.0/24');
    expect(scopeFor({ip:'8.8.8.8',prefix:24})).toBe('');
    expect(scopeFor({ip:'192.168.50.1',prefix:31})).toBe('');
    expect(scopeFor({ip:'192.168.500.1',prefix:24})).toBe('');
  });
  it('never treats replies, errors, missing probes or known addresses as candidates',()=>{
    expect(candidate(unresolved)).toBe(true);
    for(const status of ['reply','error','unreachable'] as const)expect(candidate({...unresolved,ping:{status,rttMs:null}})).toBe(false);
    expect(candidate({...unresolved,ping:null})).toBe(false);
    expect(candidate({...unresolved,osCode:null})).toBe(false);
    expect(candidate({...unresolved,mac:'00:11:22:33:44:55'})).toBe(false);
    for(const state of ['reserved_known','cached_neighbor','local_address','mac_observed','ping_reply']){
      expect(candidate({...unresolved,state})).toBe(false);
      expect(observed({...unresolved,state})).toBe(true);
    }
    expect(observed(unresolved)).toBe(false);
  });
  it('sorts addresses numerically',()=>expect(['192.168.1.100','192.168.1.2','192.168.1.10'].sort(ipOrder)).toEqual(['192.168.1.2','192.168.1.10','192.168.1.100']));
});
