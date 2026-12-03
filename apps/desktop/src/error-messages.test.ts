import {describe,it,expect} from 'vitest';
import {describeError} from './error-messages';
describe('localized errors',()=>{
  it('translates known validation messages precisely',()=>{
    expect(describeError({code:'validation',message:'Invalid IP address'},'ru')).toBe('Некорректный IP-адрес.');
  });
  it('retains technical detail and code for known categories',()=>{
    const e={code:'host_key_mismatch',message:'Pinned key changed'};
    expect(describeError(e,'ru')).toContain('Не продолжайте без проверки');
    expect(describeError(e,'ru')).toContain('[host_key_mismatch] Pinned key changed');
    expect(describeError(e,'en')).toBe('Pinned key changed');
  });
  it('handles unknown or prototype names and bounds details',()=>{
    expect(describeError(null,'ru')).toContain('IPC');
    expect(describeError('constructor','ru')).toBe('constructor');
    expect(describeError({code:'toString',message:'detail'},'ru')).toBe('detail');
    expect(describeError('x'.repeat(2000),'en')).toHaveLength(1024);
  });
});
