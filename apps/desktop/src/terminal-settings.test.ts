import {describe,it,expect} from 'vitest';
import {DEFAULT_TERMINAL,validTerminalSettings,TERMINAL_THEMES,TERMINAL_FONTS} from './terminal-settings';
describe('terminal preferences',()=>{
  it('accepts defaults and bounded settings',()=>{
    expect(validTerminalSettings(DEFAULT_TERMINAL)).toBe(true);
    expect(validTerminalSettings({...DEFAULT_TERMINAL,fontSize:24,scrollback:10000,rightClick:'copy'})).toBe(true);
    expect(validTerminalSettings({...DEFAULT_TERMINAL,fontSize:10,scrollback:500})).toBe(true);
  });
  it('rejects fractional and out-of-range options',()=>{
    for(const fontSize of [9,25,13.5,NaN])expect(validTerminalSettings({...DEFAULT_TERMINAL,fontSize})).toBe(false);
    for(const scrollback of [499,10001,500.5])expect(validTerminalSettings({...DEFAULT_TERMINAL,scrollback})).toBe(false);
  });
  it('provides four local palettes and three font choices',()=>{
    expect(Object.keys(TERMINAL_THEMES)).toHaveLength(4);
    expect(Object.keys(TERMINAL_FONTS)).toHaveLength(3);
    for(const theme of Object.values(TERMINAL_THEMES))expect(theme.background).toBeTruthy();
  });
});
