import {useState} from 'react';
import {DEFAULT_TERMINAL,TERMINAL_THEMES,TERMINAL_FONTS,validTerminalSettings,type TerminalSettings} from './terminal-settings';
type Props={value:TerminalSettings;pending:boolean;onSave:(value:TerminalSettings)=>Promise<boolean>;onClose:()=>void;tr:(ru:string,en:string)=>string};
export function TerminalPreferences({value,pending,onSave,onClose,tr}:Props){
  const [draft,setDraft]=useState<TerminalSettings>(()=>({...value}));
  function change<K extends keyof TerminalSettings>(key:K,value:TerminalSettings[K]){setDraft(prev=>({...prev,[key]:value}));}
  const palette=TERMINAL_THEMES[draft.scheme];
  return <form className="terminal-preferences transfer-plan" onSubmit={async e=>{e.preventDefault();if(!pending&&validTerminalSettings(draft)&&await onSave(draft))onClose();}}>
    <h3>{tr('Настройки всех SSH-терминалов','All SSH terminal preferences')}</h3>
    <div className="terminal-preference-grid">
      <label>{tr('Цветовая схема','Color scheme')}<select value={draft.scheme} disabled={pending} onChange={e=>change('scheme',e.target.value as TerminalSettings['scheme'])}><option value="dark">{tr('Тёмная NetStudio','NetStudio dark')}</option><option value="light">{tr('Светлая','Light')}</option><option value="classic">{tr('Классическая','Classic')}</option><option value="amber">{tr('Янтарная','Amber')}</option></select></label>
      <label>{tr('Шрифт','Font')}<select value={draft.font} disabled={pending} onChange={e=>change('font',e.target.value as TerminalSettings['font'])}><option value="consolas">Consolas</option><option value="cascadia">Cascadia Mono</option><option value="courier">Courier New</option></select></label>
      <label>{tr('Размер шрифта (10–24)','Font size (10–24)')}<input type="number" min={10} max={24} step={1} required value={Number.isFinite(draft.fontSize)?draft.fontSize:''} disabled={pending} onChange={e=>change('fontSize',e.target.valueAsNumber)}/></label>
      <label>{tr('Курсор','Cursor')}<select value={draft.cursor} disabled={pending} onChange={e=>change('cursor',e.target.value as TerminalSettings['cursor'])}><option value="block">{tr('Блок','Block')}</option><option value="bar">{tr('Вертикальная черта','Bar')}</option><option value="underline">{tr('Подчёркивание','Underline')}</option></select></label>
      <label>{tr('Строки буфера (500–10000)','Scrollback lines (500–10000)')}<input type="number" min={500} max={10000} step={1} required value={Number.isFinite(draft.scrollback)?draft.scrollback:''} disabled={pending} onChange={e=>change('scrollback',e.target.valueAsNumber)}/></label>
      <label>{tr('Правая кнопка мыши','Right mouse button')}<select value={draft.rightClick} disabled={pending} onChange={e=>change('rightClick',e.target.value as TerminalSettings['rightClick'])}><option value="native">{tr('Стандартное поведение','Native behavior')}</option><option value="copy">{tr('Копировать выделение','Copy selection')}</option></select></label>
    </div>
    <label className="check"><input type="checkbox" checked={draft.cursorBlink} disabled={pending} onChange={e=>change('cursorBlink',e.target.checked)}/>{tr('Мигание курсора','Blink cursor')}</label>
    <label className="check"><input type="checkbox" checked={draft.scrollOnInput} disabled={pending} onChange={e=>change('scrollOnInput',e.target.checked)}/>{tr('Прокрутка к вводу','Scroll on input')}</label>
    <label className="check"><input type="checkbox" checked={draft.showKeys} disabled={pending} onChange={e=>change('showKeys',e.target.checked)}/>{tr('Показывать кнопки F1–F10 / Esc','Show F1–F10 / Esc buttons')}</label>
    <pre className="terminal-preview" style={{background:palette.background,color:palette.foreground,fontFamily:TERMINAL_FONTS[draft.font],fontSize:validTerminalSettings(draft)?draft.fontSize:13}}><span style={{color:palette.green}}>user@debian</span>:<span style={{color:palette.blue}}>~</span>$ ls<br/><span style={{color:palette.cyan}}>config</span>  service.log  <span style={{color:palette.yellow}}>backup</span><br/>user@debian:~$ <span style={{color:palette.cursor}}>{draft.cursor==='bar'?'▏':draft.cursor==='underline'?'_':'█'}</span></pre>
    <p className="muted">{tr('Настройки сохраняются локально. При уменьшении буфера старые строки могут быть потеряны. Правая кнопка не вставляет команды; в MC мышь остаётся у удалённого приложения.','Preferences are stored locally. Reducing scrollback can discard older lines. Right click never pastes commands; MC retains remote mouse handling.')}</p>
    <div className="actions"><button className="primary" disabled={pending||!validTerminalSettings(draft)}>{tr('Применить и сохранить','Apply and save')}</button><button type="button" disabled={pending} onClick={()=>setDraft({...DEFAULT_TERMINAL})}>{tr('По умолчанию','Defaults')}</button><button type="button" disabled={pending} onClick={onClose}>{tr('Отмена','Cancel')}</button></div>
  </form>;
}
