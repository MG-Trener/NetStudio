import {describe,it,expect} from 'vitest';
import {changedLines,replaceLiteral,nextMatch} from './editor-model';
describe('editor helpers',()=>{
  it('reports one bounded changed block',()=>expect(changedLines('a\nb\nc','a\nx\ny\nc')).toEqual({start:2,removed:['b'],added:['x','y']}));
  it('reports no changes',()=>expect(changedLines('a\n','a\n')).toEqual({start:3,removed:[],added:[]}));
  it('replaces literal characters, not regex or dollar substitutions',()=>expect(replaceLiteral('x.x.','.','$&')).toBe('x$&x$&'));
  it('wraps search and handles empty query',()=>{expect(nextMatch('one two one','one',4)).toBe(8);expect(nextMatch('one two one','one',11)).toBe(0);expect(nextMatch('abc','',0)).toBe(-1);});
});
