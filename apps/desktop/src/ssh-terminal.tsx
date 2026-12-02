import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {Terminal} from '@xterm/xterm';
import {FitAddon} from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import {errorText} from './ipc';
type Size={cols:number;rows:number};
type Reply={accepted:number;output:number[];state:'running'|'closed'|'failed'};
type Props={connectionId:string;visible:boolean;busy:boolean;tr:(ru:string,en:string)=>string};
const isBusy=(e:unknown)=>typeof e==='object'&&e!==null&&'code' in e&&e.code==='busy';
export function SshTerminal({connectionId,visible,busy,tr}:Props){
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
  const opening=useRef(false);
  const visibleRef=useRef(visible);
  visibleRef.current=visible;
  busyRef.current=busy;
  const [status,setStatus]=useState<'idle'|'opening'|'running'|'closing'|'paused'>('idle');
  const [error,setError]=useState('');
  useEffect(()=>{
    if(!host.current)return;
    alive.current=true;
    const terminal=new Terminal({cursorBlink:true,scrollback:3000,fontFamily:'Consolas, "Cascadia Mono", "Courier New", monospace',fontSize:13,lineHeight:1,letterSpacing:0,scrollOnUserInput:true,allowProposedApi:false,theme:{background:'#080d12',foreground:'#d6e1ed',cursor:'#e2edf8',selectionBackground:'#38516c',black:'#080d12',red:'#dc5959',green:'#4ec75b',yellow:'#d2bc54',blue:'#5089de',magenta:'#c778d9',cyan:'#4dcad4',white:'#d6e1ed',brightBlack:'#788899',brightRed:'#ff7979',brightGreen:'#78e586',brightYellow:'#f9de75',brightBlue:'#79adff',brightMagenta:'#e5a0f4',brightCyan:'#74e4ee',brightWhite:'#ffffff'}});
    const addon=new FitAddon();
    terminal.loadAddon(addon);terminal.open(host.current);term.current=terminal;fit.current=addon;
    // Keep native browser shortcuts from swallowing terminal F-keys/Tab.
    terminal.attachCustomKeyEventHandler(event=>{
      if(event.type==='keydown'&&(/^(F[1-9]|F1[0-2])$/.test(event.key)||event.key==='Tab'))event.preventDefault();
      return true;
    });
    const input=terminal.onData(data=>{
      if(!id.current||closing.current||paused.current)return;
      const bytes=new TextEncoder().encode(data);
      if(queue.current.length+bytes.length>65536){setError('Terminal input queue full; input rejected');return;}
      queue.current.push(...bytes);
    });
    const resized=terminal.onResize(size=>{resize.current={cols:Math.max(2,Math.min(500,size.cols)),rows:Math.max(2,Math.min(200,size.rows))};});
    const refit=()=>{if(host.current?.clientWidth&&host.current?.clientHeight){addon.fit();}};
    const observer=new ResizeObserver(refit);
    const raf=requestAnimationFrame(refit);
    void document.fonts.ready.then(()=>{if(alive.current)refit();});
    observer.observe(host.current);
    let stopped=false;
    let timer:number|undefined;
    async function tick(){
      if(stopped)return;
      const current=id.current;
      try{
        if(current&&closing.current&&!busyRef.current){
          await invoke('ssh_terminal_close',{connectionId,id:current});
          if(!stopped){id.current='';closing.current=false;paused.current=false;queue.current=[];setStatus('idle');terminal.writeln('\r\n[Session closed]');}
        }else if(current&&!paused.current&&!busyRef.current){
          const sent=queue.current.slice(0,4096);
          const requested=resize.current;
          const reply=await invoke<Reply>('ssh_terminal_exchange',{request:{connectionId,id:current,input:sent,size:requested}});
          if(!stopped){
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
          queue.current=[];paused.current=true;closing.current=false;setStatus('paused');setError(errorText(e));
        }
      }finally{if(!stopped)timer=window.setTimeout(()=>void tick(),120);}
    }
    void tick();
    return()=>{stopped=true;alive.current=false;if(timer!==undefined)window.clearTimeout(timer);cancelAnimationFrame(raf);observer.disconnect();input.dispose();resized.dispose();terminal.dispose();term.current=null;fit.current=null;id.current='';queue.current=[];resize.current=null;};
  },[connectionId]);
  useEffect(()=>{if(!visible)return;const frame=requestAnimationFrame(()=>{if(host.current?.clientWidth){fit.current?.fit();term.current?.focus();}});return()=>cancelAnimationFrame(frame);},[visible]);
  async function open(){
    if(!term.current||id.current||opening.current)return;
    opening.current=true;
    setStatus('opening');setError('');paused.current=false;closing.current=false;queue.current=[];
    fit.current?.fit();
    const size={cols:Math.max(2,Math.min(500,term.current.cols)),rows:Math.max(2,Math.min(200,term.current.rows))};
    try{
      const opened=await invoke<string>('ssh_terminal_open',{connectionId,size});
      if(!alive.current){void invoke('ssh_terminal_close',{connectionId,id:opened}).catch(()=>{});return;}
      id.current=opened;resize.current={cols:Math.max(2,Math.min(500,term.current.cols)),rows:Math.max(2,Math.min(200,term.current.rows))};term.current.reset();if(visibleRef.current)term.current.focus();setStatus('running');
    }catch(e){if(alive.current){setError(errorText(e));setStatus('idle');}}finally{opening.current=false;}
  }
  function escapeKey(sequence:string){if(!id.current||closing.current||paused.current)return;const data=new TextEncoder().encode(sequence);if(queue.current.length+data.length<=65536)queue.current.push(...data);term.current?.focus();}
  function close(){closing.current=true;queue.current=[];setStatus('closing');}
  return <section className="ssh-terminal">
    <div className="actions"><button className="primary" disabled={busy||status!=='idle'} onClick={()=>void open()}>{tr('Открыть SSH-терминал','Open SSH terminal')}</button><button disabled={status!=='running'&&status!=='paused'} onClick={close}>{tr('Закрыть терминал','Close terminal')}</button><button disabled={status!=='running'} onClick={()=>{if(queue.current.length<65536)queue.current.push(3);}} >Ctrl+C</button><span className="muted" role="status">{status}</span></div>
    <div className="terminal-keys" aria-label="Terminal function keys">{['\x1bOP','\x1bOQ','\x1bOR','\x1bOS','\x1b[15~','\x1b[17~','\x1b[18~','\x1b[19~','\x1b[20~','\x1b[21~'].map((sequence,i)=><button key={i} disabled={status!=='running'} onClick={()=>escapeKey(sequence)}>F{i+1}</button>)}<button disabled={status!=='running'} onClick={()=>escapeKey('\x1b')}>Esc</button></div>
    <p className="muted">{tr('Интерактивная оболочка удалённого сервера. Команды выполняются только по вашему вводу; вывод не сохраняется в историю.','Interactive remote shell. Commands run only from your input; output is not persisted.')}</p>
    {error&&<p className="error" role="alert">{error}</p>}
    <div className="terminal-host" ref={host}/>
  </section>;
}
