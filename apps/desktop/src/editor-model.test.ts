import {describe,it,expect} from 'vitest';
import {changedLines,replaceLiteral,nextMatch,detectLanguage,linePosition} from './editor-model';
describe('editor helpers',()=>{
  it('reports one bounded changed block',()=>expect(changedLines('a\nb\nc','a\nx\ny\nc')).toEqual({start:2,removed:['b'],added:['x','y']}));
  it('reports no changes',()=>expect(changedLines('a\n','a\n')).toEqual({start:3,removed:[],added:[]}));
  it('replaces literal characters, not regex or dollar substitutions',()=>expect(replaceLiteral('x.x.','.','$&')).toBe('x$&x$&'));
  it('wraps search and handles empty query',()=>{expect(nextMatch('one two one','one',4)).toBe(8);expect(nextMatch('one two one','one',11)).toBe(0);expect(nextMatch('abc','',0)).toBe(-1);});
});

describe('syntax and navigation',()=>{
  it('detects PostgreSQL, config, HL7 and standard source formats',()=>{
    expect(detectLanguage('/tmp/query.SQL','')).toBe('sql');
    expect(detectLanguage('/etc/systemd/system/example.service','')).toBe('ini');
    expect(detectLanguage('/etc/ssh/sshd_config','')).toBe('ini');
    expect(detectLanguage('/tmp/message.txt','MSH|^~\\&|SYNTHETIC')).toBe('hl7');
    expect(detectLanguage('/tmp/script','#!/bin/bash\n')).toBe('shell');
    expect(detectLanguage('/tmp/config.yaml','')).toBe('yaml');
    expect(detectLanguage('/tmp/data.json','')).toBe('json');
    expect(detectLanguage('/tmp/data.xml','')).toBe('xml');
    expect(detectLanguage('/tmp/unknown','')).toBe('text');
  });
  it('finds exact line start including empty and trailing lines',()=>{
    expect(linePosition('a\n\nб\n',1)).toBe(0);
    expect(linePosition('a\n\nб\n',3)).toBe(3);
    expect(linePosition('a\n\nб\n',4)).toBe(5);
    expect(linePosition('a\n\nб\n',5)).toBeNull();
    expect(linePosition('abc',0)).toBeNull();
    expect(linePosition('abc',1.5)).toBeNull();
  });
});
