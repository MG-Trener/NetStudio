import {describe,it,expect} from 'vitest';
import {validUnit,serviceRows,confirmation} from './service-model';
describe('systemd inventory',()=>{
  it('merges installed and loaded units',()=>{
    const result=serviceRows({installed:['postgresql.service enabled enabled','other.service disabled enabled'],loaded:['postgresql.service loaded active running PostgreSQL database'],truncated:false});
    expect(result.find(r=>r.unit==='postgresql.service')).toMatchObject({active:'active',sub:'running',boot:'enabled'});
    expect(result.find(r=>r.unit==='other.service')).toMatchObject({active:'—',boot:'disabled'});
  });
  it('rejects patterns, option injection, whitespace and templates',()=>{
    for(const unit of ['-x.service','*.service','a b.service','a;id.service','x@.service','x.timer'])expect(validUnit(unit)).toBe(false);
    expect(validUnit('postgresql@15-main.service')).toBe(true);
    expect(confirmation('restart','postgresql.service')).toBe('restart postgresql.service');
  });
});
