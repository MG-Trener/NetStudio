import {describe,it,expect} from 'vitest';
import {sortedRows,tableTsv,type Cell} from './result-table-model';
describe('shared result table',()=>{
  it('sorts numbers and leaves missing cells last in either direction',()=>{
    const rows:Cell[][]=[['a',100],['b',null],['c',2],['d',0],['e',2]];
    expect(sortedRows(rows,{column:1,direction:'asc'}).map(r=>r.index)).toEqual([3,2,4,0,1]);
    expect(sortedRows(rows,{column:1,direction:'desc'}).map(r=>r.index)).toEqual([0,2,4,3,1]);
    expect(rows[0][1]).toBe(100);
  });
  it('keeps original order with no sort',()=>expect(sortedRows([[2],[1]],null).map(r=>r.index)).toEqual([0,1]));
  it('copies tabular data with zero and missing values distinct, neutralizes formulas and embedded delimiters',()=>{
    expect(tableTsv(['A','B'],[[0,null],['=2+2','x\ty\nz'],[-5,' +SUM(1,2)']])).toBe("A\tB\r\n0\t\r\n'=2+2\tx y z\r\n-5\t' +SUM(1,2)");
  });
});
