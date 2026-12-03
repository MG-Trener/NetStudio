import {describe,it,expect} from 'vitest';
import {cpuPercent,usage,kib,uptime,diskRow,processRow,dockerOverlay} from './monitor-model';
describe('Debian monitor calculations',()=>{
  it('calculates CPU utilization between consecutive samples',()=>{
    expect(cpuPercent({total:100,idle:70},{total:200,idle:130})).toBe(40);
    expect(cpuPercent(null,{total:200,idle:130})).toBeNull();
    expect(cpuPercent({total:200,idle:130},{total:100,idle:70})).toBeNull();
    expect(cpuPercent({total:100,idle:70},{total:200,idle:200})).toBeNull();
  });
  it('handles missing or invalid memory capacity',()=>{
    expect(usage(100,40)).toBe(60);
    expect(usage(0,0)).toBeNull();
    expect(usage(100,120)).toBeNull();
    expect(kib(1048576)).toBe('1.00 GiB');
    expect(uptime(90060)).toBe('1d 1h 1m');
  });
  it('parses disk capacity without losing mount spaces',()=>{
    expect(diskRow('/dev/sda1 1000 600 400 60% /data lab')).toEqual({device:'/dev/sda1',sizeKib:1000,usedKib:600,availableKib:400,percent:60,mount:'/data lab'});
    expect(diskRow('Filesystem 1024-blocks Used Available Capacity Mounted on')).toBeNull();
    expect(diskRow('/dev/sda1 0 0 0 0% /')).toBeNull();
  });
});
it('parses process RSS and last CPU without clamping multi-thread CPU',()=>{
  expect(processRow('42 3 180.5 2.1 4096 postgres')).toEqual({pid:42,lastCpu:3,cpu:180.5,ram:2.1,rssKib:4096,name:'postgres'});
  expect(processRow('42 3 180.5 101 4096 test')).toBeNull();
  expect(dockerOverlay(diskRow('overlay 1000 600 400 60% /var/lib/docker/overlay2/abc/merged')!)).toBe(true);
  expect(dockerOverlay(diskRow('overlay 1000 600 400 60% /')!)).toBe(false);
});
