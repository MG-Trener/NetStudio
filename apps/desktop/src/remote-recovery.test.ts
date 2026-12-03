import {describe,it,expect,vi} from 'vitest';
import {closeAbandonedShell,isDisconnected,searchTracking} from './remote-recovery';
describe('remote recovery',()=>{
  it('uses the current backend search instead of trusting a lost start reply',()=>{
    expect(searchTracking(null)).toEqual({id:'',watch:false});
    expect(searchTracking({id:'backend',state:'running'})).toEqual({id:'backend',watch:true});
    expect(searchTracking({id:'backend',state:'cancelling'})).toEqual({id:'backend',watch:true});
    expect(searchTracking({id:'backend',state:'completed'})).toEqual({id:'',watch:false});
    expect(searchTracking({id:'backend',state:'failed'})).toEqual({id:'',watch:false});
  });
  it('retries only explicit busy for an abandoned shell',async()=>{
    const close=vi.fn().mockRejectedValueOnce({code:'busy'}).mockResolvedValueOnce(undefined);
    const wait=vi.fn().mockResolvedValue(undefined);
    expect(await closeAbandonedShell(close,wait)).toBe(true);
    expect(close).toHaveBeenCalledTimes(2);
    expect(wait).toHaveBeenCalledWith(250);
  });
  it('bounds retries and does not retry uncertain delivery',async()=>{
    const busy=vi.fn().mockRejectedValue({code:'busy'});
    const wait=vi.fn().mockResolvedValue(undefined);
    expect(await closeAbandonedShell(busy,wait)).toBe(false);
    expect(busy).toHaveBeenCalledTimes(10);
    const uncertain=vi.fn().mockRejectedValue(new Error('lost IPC reply'));
    expect(await closeAbandonedShell(uncertain,wait)).toBe(false);
    expect(uncertain).toHaveBeenCalledTimes(1);
    expect(await closeAbandonedShell(vi.fn().mockRejectedValue({code:'disconnected'}),wait)).toBe(true);
    expect(isDisconnected('disconnected')).toBe(false);
  });
});
