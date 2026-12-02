import {describe,it,expect} from 'vitest';
import {pingStats,packetLoss,type PingSample,type PingSnapshot} from './ping-model';
const s=(sequence:number,rttMs:number|null,status:PingSample['result']['status']='reply'):PingSample=>({sequence,result:{status,rttMs}});
describe('ping statistics',()=>{
  it('keeps zero RTT and ignores missing data',()=>expect(pingStats([s(1,0),s(2,10),s(3,null,'no_reply'),s(4,30)])).toEqual({min:0,max:30,avg:40/3,jitter:10}));
  it('does not bridge a sequence gap',()=>expect(pingStats([s(1,1),s(3,9)]).jitter).toBeNull());
  it('does not invent measurements',()=>expect(pingStats([s(1,null,'timeout')])).toEqual({min:null,max:null,avg:null,jitter:null}));
  it('excludes adapter errors from loss',()=>{
    const job:PingSnapshot={id:'x',target:'127.0.0.1',state:'failed',count:4,completed:4,replies:2,errors:1,samples:[]};
    expect(packetLoss(job)).toBeCloseTo(100/3);
    expect(packetLoss({...job,completed:1,replies:0,errors:1})).toBeNull();
  });
});
