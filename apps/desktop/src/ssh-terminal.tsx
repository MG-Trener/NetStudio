import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {Terminal} from '@xterm/xterm';
import {FitAddon} from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import {errorText} from './ipc';
import {closeAbandonedShell,isDisconnected} from './remote-recovery';
import {TERMINAL_FONTS,TERMINAL_THEMES,type TerminalSettings} from './terminal-settings';
type Size={cols:number;rows:number};
type Reply={accepted:number;output:number[];state:'running'|'closed'|'failed'};
type Props={connectionId:string;visible:boolean;busy:boolean;settings:TerminalSettings;tr:(ru:string,en:string)=>string};
function fitBounded(host:HTMLDivElement|null,terminal:Terminal|null,addon:FitAddon|null){
  if(!host?.clientWidth||!host.clientHeight||!terminal||!addon)return;
  const size=addon.proposeDimensions();
  if(!size||!Number.isFinite(size.cols)||!Number.isFinite(size.rows))return;
  const cols=Math.max(2,Math.min(500,size.cols)),rows=Math.max(2,Math.min(200,size.rows));
  if(terminal.cols!==cols||terminal.rows!==rows)terminal.resize(cols,rows);
}
const isBusy=(e:unknown)=>typeof e==='object'&&e!==null&&'code' in e&&e.code==='busy';
export function SshTerminal({connectionId,visible,busy,settings,tr}:Props){
  const host=useRef<HTMLDivElement>(null);
  const term=useRef<Terminal|null>(null);
  const fit=useRef<FitAddon|null>(null);
  const id=useRef('');
  const queue=useRef<number[]>([]);
  const resize=useRef<Size|null>(null);
  const closing=useRef(false);
  const paused=useRef(false);
  const alive=useRef(false);
  const busyRef=useRef(busy);
  const opening=useRef<Terminal|null>(null);
  const wake=useRef<()=>void>(()=>{});
  const visibleRef=useRef(visible);
  const settingsRef=useRef(settings);
  settingsRef.current=settings;
  const [expanded,setExpanded]=useState(false);
  const [keysOpen,setKeysOpen]=useState(false);
  const [helpOpen,setHelpOpen]=useState(false);
  const [copyMenu,setCopyMenu]=useState<{x:number;y:number}|null>(null);
  const clipboardActions=useRef<{copy:()=>void;paste:()=>void}|null>(null);
  visibleRef.current=visible;
  busyRef.current=busy;
  const [status,setStatus]=useState<'idle'|'opening'|'running'|'closing'|'paused'>('idle');
  const [error,setError]=useState('');
  useEffect(()=>{
    if(!host.current)return;
    alive.current=true;
    closing.current=false;paused.current=false;setStatus('idle');setError('');
    const p=settingsRef.current;
    const terminal=new Terminal({cursorBlink:p.cursorBlink,cursorStyle:p.cursor,scrollback:p.scrollback,fontFamily:TERMINAL_FONTS[p.font],fontSize:p.fontSize,lineHeight:1,letterSpacing:0,scrollOnUserInput:p.scrollOnInput,allowProposedApi:false,theme:TERMINAL_THEMES[p.scheme]});
    const addon=new FitAddon();
    terminal.loadAddon(addon);terminal.open(host.current);term.current=terminal;fit.current=addon;
    const enqueue=(bytes:Uint8Array)=>{
      if(!id.current||closing.current||paused.current||!visibleRef.current||busyRef.current)return;
      if(queue.current.length+bytes.length>65536){setError('Terminal input queue full; input rejected');return;}
      for(const byte of bytes)queue.current.push(byte);
      wake.current();
    };
    async function copySelection(){
      if(!visibleRef.current||!terminal.hasSelection())return;
      try{await navigator.clipboard.writeText(terminal.getSelection());}
      catch{if(alive.current)setError('Clipboard copy unavailable; try the system copy shortcut');}
    }
    async function pasteClipboard(){
      const session=id.current;
      if(!session||closing.current||paused.current||!visibleRef.current)return;
      try{
        const value=await navigator.clipboard.readText();
        // A pending clipboard permission must never paste into a different or hidden session.
        if(!alive.current||term.current!==terminal||id.current!==session||!visibleRef.current||closing.current||paused.current)return;
        terminal.paste(value);
        terminal.focus();
      }catch{if(alive.current)setError('Clipboard paste unavailable; try the system paste shortcut');}
    }
    clipboardActions.current={copy:()=>void copySelection(),paste:()=>void pasteClipboard()};
    const surface=host.current;
    const rightClick=(event:MouseEvent)=>{
      // Preserve remote mouse protocols (including MC), unless Shift requests local selection.
      if(!visibleRef.current||!terminal.hasSelection())return;
      event.preventDefault();
      event.stopPropagation();
      if(settingsRef.current.rightClick==='copy')void copySelection();
      else setCopyMenu({x:Math.max(0,Math.min(event.clientX,window.innerWidth-160)),y:Math.max(0,Math.min(event.clientY,window.innerHeight-85))});
    };
    const keepSelection=(event:MouseEvent)=>{if(event.button===2&&terminal.hasSelection()&&visibleRef.current){event.preventDefault();event.stopPropagation();}};
    surface.addEventListener('mousedown',keepSelection,true);
    surface.addEventListener('contextmenu',rightClick,true);
    // Preserve Ctrl+C and Ctrl+V for remote applications; use Ctrl+Shift+C/V for clipboard.
    terminal.attachCustomKeyEventHandler(event=>{
      const key=event.key.toLowerCase();
      if(event.ctrlKey&&!event.shiftKey&&!event.altKey&&!event.metaKey&&key==='c'&&terminal.hasSelection()){
        event.preventDefault();
        if(event.type==='keydown'&&!event.repeat)void copySelection();
        return false;
      }
      if(event.ctrlKey&&event.shiftKey&&!event.altKey&&!event.metaKey&&(key==='c'||key==='v')){
        event.preventDefault();
        if(event.type==='keydown'&&!event.repeat){if(key==='c')void copySelection();else void pasteClipboard();}
        return false;
      }
      if(event.type==='keydown'&&(/^(F[1-9]|F1[0-2])$/.test(event.key)||event.key==='Tab'))event.preventDefault();
      return true;
    });
    const encoder=new TextEncoder();
    const input=terminal.onData(data=>enqueue(encoder.encode(data)));
    // xterm's legacy mouse reports contain raw bytes, not UTF-8 text.
    const binary=terminal.onBinary(data=>enqueue(Uint8Array.from(data,char=>char.charCodeAt(0)&255)));
    const resized=terminal.onResize(size=>{if(id.current){resize.current={cols:Math.max(2,Math.min(500,size.cols)),rows:Math.max(2,Math.min(200,size.rows))};wake.current();}});
    const refit=()=>fitBounded(host.current,terminal,addon);
    const observer=new ResizeObserver(refit);
    const raf=requestAnimationFrame(refit);
    void document.fonts.ready.then(()=>{if(alive.current)refit();});
    observer.observe(host.current);
    let stopped=false;
    let timer:number|undefined;
    let inFlight=false;
    const schedule=(delay:number)=>{
      if(stopped||inFlight||!id.current||(paused.current&&!closing.current))return;
      if(timer!==undefined)window.clearTimeout(timer);
      timer=window.setTimeout(()=>{timer=undefined;void tick();},delay);
    };
    wake.current=()=>schedule(0);
    async function tick(){
      if(stopped||inFlight||!id.current)return;
      inFlight=true;
      const current=id.current;
      let active=false;
      try{
        if(current&&closing.current&&!busyRef.current){
          await invoke('ssh_terminal_close',{connectionId,id:current});
          if(!stopped){id.current='';closing.current=false;paused.current=false;queue.current=[];setStatus('idle');terminal.writeln('\r\n[Session closed]');}
        }else if(current&&!paused.current&&!busyRef.current){
          const sent=queue.current.slice(0,4096);
          const requested=resize.current;
          const reply=await invoke<Reply>('ssh_terminal_exchange',{request:{connectionId,id:current,input:sent,size:requested}});
          if(!stopped){
            active=reply.accepted>0||reply.output.length>0||requested!==null;
            queue.current.splice(0,reply.accepted);
            if(resize.current===requested)resize.current=null;
            if(reply.output.length)await new Promise<void>(resolve=>terminal.write(Uint8Array.from(reply.output),resolve));
            if(!stopped&&reply.state!=='running'){
              id.current='';queue.current=[];closing.current=false;setStatus('idle');
              terminal.writeln(reply.state==='closed'?'\r\n[Remote shell closed]':'\r\n[Terminal I/O failed]');
              if(reply.state==='failed')setError('Terminal I/O failed');
            }
          }
        }
      }catch(e){
        if(!stopped&&!isBusy(e)){
          // Do not replay input after an unknown delivery failure.
          queue.current=[];resize.current=null;closing.current=false;setError(errorText(e));
          if(isDisconnected(e)){
            id.current='';paused.current=false;setStatus('idle');
            terminal.writeln('\r\n[Remote terminal unavailable]');
          }else{
            paused.current=true;setStatus('paused');
          }
        }
      }finally{
        inFlight=false;
        if(!stopped&&id.current&&(!paused.current||closing.current)){
          const delay=busyRef.current?500:closing.current?100:visibleRef.current?(active||queue.current.length||resize.current?25:100):250;
          schedule(delay);
        }
      }
    }
    return()=>{
      stopped=true;alive.current=false;wake.current=()=>{};
      const abandoned=id.current;
      if(timer!==undefined)window.clearTimeout(timer);
      cancelAnimationFrame(raf);observer.disconnect();surface.removeEventListener('mousedown',keepSelection,true);surface.removeEventListener('contextmenu',rightClick,true);clipboardActions.current=null;input.dispose();binary.dispose();resized.dispose();terminal.dispose();term.current=null;fit.current=null;id.current='';queue.current=[];resize.current=null;
      // A disconnected parent has already dropped both transports. Otherwise
      // attempt close of this exact shell, never the containing connection.
      if(abandoned)void closeAbandonedShell(()=>invoke('ssh_terminal_close',{connectionId,id:abandoned}));
    };
  },[connectionId]);
  useEffect(()=>{
    const terminal=term.current;
    if(!terminal)return;
    terminal.options.theme=TERMINAL_THEMES[settings.scheme];
    terminal.options.fontFamily=TERMINAL_FONTS[settings.font];
    terminal.options.fontSize=settings.fontSize;
    terminal.options.cursorStyle=settings.cursor;
    terminal.options.cursorBlink=settings.cursorBlink;
    terminal.options.scrollback=settings.scrollback;
    terminal.options.scrollOnUserInput=settings.scrollOnInput;
    const frame=requestAnimationFrame(()=>fitBounded(host.current,term.current,fit.current));
    return()=>cancelAnimationFrame(frame);
  },[settings]);
  useEffect(()=>{if(!visible){setExpanded(false);setCopyMenu(null);}wake.current();},[visible,busy]);
  useEffect(()=>{if(!copyMenu)return;const dismiss=(event:PointerEvent)=>{if(!(event.target instanceof Element)||!event.target.closest('.terminal-copy-menu'))setCopyMenu(null);};window.addEventListener('pointerdown',dismiss);return()=>window.removeEventListener('pointerdown',dismiss);},[copyMenu]);
  useEffect(()=>{if(!visible)return;const frame=requestAnimationFrame(()=>{if(host.current?.clientWidth){fitBounded(host.current,term.current,fit.current);term.current?.focus();}});return()=>cancelAnimationFrame(frame);},[visible,expanded]);
  async function open(){
    const terminal=term.current;
    if(!terminal||id.current||opening.current===terminal||busy)return;
    opening.current=terminal;
    setStatus('opening');setError('');paused.current=false;closing.current=false;queue.current=[];
    fitBounded(host.current,term.current,fit.current);
    const size={cols:Math.max(2,Math.min(500,terminal.cols)),rows:Math.max(2,Math.min(200,terminal.rows))};
    try{
      const opened=await invoke<string>('ssh_terminal_open',{connectionId,size});
      if(!alive.current||term.current!==terminal){void closeAbandonedShell(()=>invoke('ssh_terminal_close',{connectionId,id:opened}));return;}
      id.current=opened;resize.current={cols:Math.max(2,Math.min(500,terminal.cols)),rows:Math.max(2,Math.min(200,terminal.rows))};terminal.reset();if(visibleRef.current)terminal.focus();setStatus('running');wake.current();
    }catch(e){if(alive.current&&term.current===terminal){setError(errorText(e));setStatus('idle');}}finally{if(opening.current===terminal)opening.current=null;}
  }
  function escapeKey(sequence:string){if(!id.current||closing.current||paused.current)return;const data=new TextEncoder().encode(sequence);if(queue.current.length+data.length<=65536){queue.current.push(...data);wake.current();}term.current?.focus();}
  function close(){if(!id.current)return;closing.current=true;queue.current=[];setStatus('closing');wake.current();}
  return <section className={'ssh-terminal'+(expanded&&visible?' terminal-expanded':'')}>
    <div className="actions"><button className="primary" disabled={busy||status!=='idle'} onClick={()=>void open()}>{tr('Открыть SSH-терминал','Open SSH terminal')}</button><button disabled={status!=='running'&&status!=='paused'} onClick={close}>{tr('Закрыть терминал','Close terminal')}</button><button disabled={status!=='running'} onClick={()=>{if(queue.current.length<65536){queue.current.push(3);wake.current();}}}  title={tr('Отправить сигнал прерывания на сервер','Send interrupt to server')}>Ctrl+C (SIGINT)</button><button onClick={()=>clipboardActions.current?.copy()}>{tr('Копировать','Copy')} (Ctrl+Shift+C)</button><button disabled={status!=='running'} onClick={()=>clipboardActions.current?.paste()}>{tr('Вставить','Paste')} (Ctrl+Shift+V)</button><button disabled={!visible} onClick={()=>setExpanded(v=>!v)}>{expanded?tr('Свернуть','Restore'):tr('Развернуть','Maximize')}</button>{settings.showKeys&&<button aria-pressed={keysOpen} onClick={()=>setKeysOpen(v=>!v)} title={tr('Функциональные клавиши F1–F10 и Esc','Function keys F1–F10 and Esc')}>F1–F10</button>}<button type="button" aria-expanded={helpOpen} onClick={()=>setHelpOpen(v=>!v)} title={tr('MC: Shift + выделение мышью, Ctrl+C или Ctrl+Shift+C копирует. Без выделения Ctrl+C отправляется на сервер. Многострочная вставка может выполнить команды.','MC: Shift + mouse selection, Ctrl+C or Ctrl+Shift+C copies. Without selection Ctrl+C is sent to server. Multiline paste may execute commands.')} aria-label={tr('Справка по клавишам терминала','Terminal key help')}>?</button><span className="muted" role="status">{status}</span></div>
    {helpOpen&&visible&&<div className="terminal-help-popover" role="note"><button onClick={()=>setHelpOpen(false)} aria-label={tr('Закрыть справку','Close help')}>×</button>{tr('MC: удерживайте Shift при выделении мышью. Ctrl+Shift+C копирует, Ctrl+Shift+V вставляет. Ctrl+C без выделения прерывает команду. Многострочная вставка может выполнить команды.','MC: hold Shift for mouse selection. Ctrl+Shift+C copies, Ctrl+Shift+V pastes. Ctrl+C without selection interrupts the command. Multiline paste may execute commands.')}</div>}
    {settings.showKeys&&keysOpen&&<div className="terminal-keys" aria-label="Terminal function keys">{['\x1bOP','\x1bOQ','\x1bOR','\x1bOS','\x1b[15~','\x1b[17~','\x1b[18~','\x1b[19~','\x1b[20~','\x1b[21~'].map((sequence,i)=><button key={i} disabled={status!=='running'} onClick={()=>escapeKey(sequence)}>F{i+1}</button>)}<button disabled={status!=='running'} onClick={()=>escapeKey('\x1b')}>Esc</button></div>}
    {error&&<p className="error" role="alert">{error}</p>}
    {copyMenu&&visible&&<div className="terminal-copy-menu" style={{left:copyMenu.x,top:copyMenu.y}}><button onClick={()=>{clipboardActions.current?.copy();setCopyMenu(null);term.current?.focus();}}>{tr('Копировать','Copy')}</button><button onClick={()=>{setCopyMenu(null);term.current?.focus();}}>{tr('Закрыть','Close')}</button></div>}
    <div className="terminal-host" style={{background:TERMINAL_THEMES[settings.scheme].background}} ref={host}/>
  </section>;
}
