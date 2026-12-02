import {describe,it,expect} from 'vitest';
import {filterRows,tableRows,type DiagnosticRows} from './diagnostics-model';
const sockets:DiagnosticRows={kind:'connections',rows:[
  {protocol:'TCP',local:'127.0.0.1:5432',remote:null,state:'Listen',owner:'42 / postgres'},
  {protocol:'TCP',local:'127.0.0.1:8080',remote:'127.0.0.1:8000',state:'ESTAB',owner:null},
  {protocol:'UDP',local:'*:5353',remote:null,state:'UNCONN',owner:null},
]};
describe('diagnostics table',()=>{
  it('filters listeners without labeling UDP as listening',()=>expect(filterRows(sockets,'',true)).toEqual([['TCP','127.0.0.1:5432',null,'Listen','42 / postgres']]));
  it('matches owner without case sensitivity',()=>expect(filterRows(sockets,'POSTGRES',false)).toHaveLength(1));
  it('keeps unknown values unknown',()=>expect(tableRows(sockets)[1][4]).toBeNull());
  it('preserves zero metrics',()=>expect(tableRows({kind:'routes',rows:[{destination:'default',gateway:null,interface:'eth0',metric:0}]})[0][3]).toBe(0));
});
