import {describe,it,expect} from 'vitest';
import {appendLog,MAX_LINES,MAX_CHARS} from './log-model';
describe('bounded log buffer',()=>{
  it('joins partial lines and discards buffer on rotation',()=>{
    expect(appendLog('first\npar','tial\n',false)).toBe('first\npartial\n');
    expect(appendLog('old','new',true)).toBe('new');
  });
  it('bounds chars and lines',()=>{
    expect(appendLog('','x'.repeat(MAX_CHARS+1),false).length).toBe(MAX_CHARS);
    expect(appendLog('','a\n'.repeat(MAX_LINES+20),false).split('\n').length).toBe(MAX_LINES);
  });
});
