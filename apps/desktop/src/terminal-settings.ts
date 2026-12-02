import type {ITheme} from '@xterm/xterm';
export type TerminalSettings={
  scheme:'dark'|'light'|'classic'|'amber';
  font:'consolas'|'cascadia'|'courier';
  fontSize:number;
  cursor:'block'|'bar'|'underline';
  cursorBlink:boolean;
  scrollback:number;
  scrollOnInput:boolean;
  showKeys:boolean;
  rightClick:'native'|'copy';
};
export const DEFAULT_TERMINAL:TerminalSettings={scheme:'dark',font:'consolas',fontSize:13,cursor:'block',cursorBlink:true,scrollback:3000,scrollOnInput:true,showKeys:true,rightClick:'native'};
export const TERMINAL_FONTS:Record<TerminalSettings['font'],string>={
  consolas:'Consolas, "Cascadia Mono", "Courier New", monospace',
  cascadia:'"Cascadia Mono", Consolas, "Courier New", monospace',
  courier:'"Courier New", Consolas, monospace'
};
const dark:ITheme={background:'#080d12',foreground:'#d6e1ed',cursor:'#e2edf8',selectionBackground:'#38516c',black:'#080d12',red:'#dc5959',green:'#4ec75b',yellow:'#d2bc54',blue:'#5089de',magenta:'#c778d9',cyan:'#4dcad4',white:'#d6e1ed',brightBlack:'#788899',brightRed:'#ff7979',brightGreen:'#78e586',brightYellow:'#f9de75',brightBlue:'#79adff',brightMagenta:'#e5a0f4',brightCyan:'#74e4ee',brightWhite:'#ffffff'};
export const TERMINAL_THEMES:Record<TerminalSettings['scheme'],ITheme>={
  dark,
  light:{background:'#f5f7fa',foreground:'#162b3b',cursor:'#162b3b',selectionBackground:'#bdd9ef',black:'#182631',red:'#ad2525',green:'#176b2d',yellow:'#8a5b00',blue:'#174b9d',magenta:'#86228a',cyan:'#08747d',white:'#e3e9ef',brightBlack:'#526579',brightRed:'#cb3030',brightGreen:'#16833a',brightYellow:'#9a6600',brightBlue:'#245fbd',brightMagenta:'#9a36a6',brightCyan:'#087e88',brightWhite:'#ffffff'},
  classic:{...dark,background:'#000000',foreground:'#d0d0d0',cursor:'#ffffff',selectionBackground:'#37475b'},
  amber:{...dark,background:'#100c06',foreground:'#ffc36c',cursor:'#ffd490',selectionBackground:'#62471f'}
};
export function validTerminalSettings(s:TerminalSettings):boolean{
  return ['dark','light','classic','amber'].includes(s.scheme)
    && ['consolas','cascadia','courier'].includes(s.font)
    && Number.isInteger(s.fontSize)&&s.fontSize>=10&&s.fontSize<=24
    && ['block','bar','underline'].includes(s.cursor)
    && Number.isInteger(s.scrollback)&&s.scrollback>=500&&s.scrollback<=10000
    && [s.cursorBlink,s.scrollOnInput,s.showKeys].every(v=>typeof v==='boolean')
    && ['native','copy'].includes(s.rightClick);
}
