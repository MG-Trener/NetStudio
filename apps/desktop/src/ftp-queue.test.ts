import {describe,it,expect} from 'vitest';
import {enqueueTransfer,transferMetrics,MAX_FTP_QUEUE,type TransferPlan,type TransferProgress} from './ftp-queue';
const item=(id:string,destination:string,expectedDirectory='/lab'):TransferPlan=>({action:'download',transferId:id,path:'sample.bin',destination,expectedDirectory});
describe('FTP queue and metrics',()=>{
  it('rejects duplicate Windows destinations, other directories and overflow',()=>{
    const first=item('1','C:\\Lab\\A.bin');
    expect(enqueueTransfer([first],item('2','c:/lab/a.bin'))).toBeNull();
    expect(enqueueTransfer([first],item('3','C:\\Lab\\B.bin','/other'))).toBeNull();
    const full=Array.from({length:MAX_FTP_QUEUE},(_,i)=>item(String(i),'C:\\Lab\\'+i+'.bin'));
    expect(enqueueTransfer(full,item('last','C:\\Lab\\last.bin'))).toBeNull();
    expect(enqueueTransfer([first],item('4','C:\\Lab\\B.bin'))).toHaveLength(2);
  });
  it('uses actual bytes and elapsed time without inventing unknown totals',()=>{
    const p:TransferProgress={id:'1',state:'running',bytes:512,total:1024,elapsedMs:1000,cleanupWarning:false};
    expect(transferMetrics(p)).toEqual({speed:512,percent:50,eta:1});
    expect(transferMetrics({...p,total:null})).toEqual({speed:512,percent:null,eta:null});
    expect(transferMetrics({...p,bytes:0,total:0,state:'completed'}).percent).toBe(100);
    expect(transferMetrics({...p,state:'completed'}).eta).toBeNull();
  });
});
