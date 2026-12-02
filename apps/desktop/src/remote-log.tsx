import {useEffect,useRef,useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {errorText} from './ipc';
import {appendLog} from './log-model';
type Cursor={offset:number;anchor:string};
type Reply={cursor:Cursor;bytes:number[];size:number;reset:boolean;skippedBytes:number;more:boolean};
type Props={connectionId:string;visible:boolean;busy:boolean;requestedPath:string;tr:(ru:string,en:string)=>string};
const isBusy=(e:unknown)=>typeof e==='object'&&e!==null&&'code' in e&&e.code==='busy';
export function RemoteLog({connectionId,visible,busy,requestedPath,tr}:Props){
  const [path,setPath]=useState(requestedPath);
  const [target,setTarget]=useState('');
  const [running,setRunning]=useState(false);
  const [text,setText]=useState('');
  const [offset,setOffset]=useState(0);
  const [size,setSize]=useState(0);
  const [rotations,setRotations]=useState(0);
  const [skipped,setSkipped]=useState(0);
  const [more,setMore]=useState(false);
  const [error,setError]=useState('');
  const [filter,setFilter]=useState('');
  const [regex,setRegex]=useState(false);
  const [caseSensitive,setCaseSensitive]=useState(false);
  const [filtered,setFiltered]=useState<string|null>(null);
  const [filterError,setFilterError]=useState('');
  const [autoScroll,setAutoScroll]=useState(true);
  const cursor=useRef<Cursor|null>(null);
  const decoder=useRef(new TextDecoder());
  const inflight=useRef(false);
  const screen=useRef<HTMLPreElement>(null);
  useEffect(()=>{if(requestedPath&&!running)setPath(requestedPath);},[requestedPath]); // requested path is a suggestion, not an automatic start
  useEffect(()=>{
    if(!visible||busy||!running||!target)return;
    let disposed=false;
    let timer:number|undefined;
    async function poll(){
      if(!inflight.current){
        inflight.current=true;
        try{
          const reply=await invoke<Reply>('remote_tail_read',{request:{connectionId,path:target,cursor:cursor.current}});
          if(!disposed){
            if(reply.reset){decoder.current=new TextDecoder();setRotations(n=>n+1);}
            const chunk=decoder.current.decode(Uint8Array.from(reply.bytes),{stream:true});
            cursor.current=reply.cursor;
            setText(previous=>appendLog(previous,chunk,reply.reset));
            setOffset(reply.cursor.offset);setSize(reply.size);setMore(reply.more);
            if(reply.skippedBytes)setSkipped(n=>n+reply.skippedBytes);
            setError('');
          }
        }catch(e){if(!disposed&&!isBusy(e))setError(errorText(e));}
        finally{inflight.current=false;}
      }
      if(!disposed)timer=window.setTimeout(()=>void poll(),1200);
    }
    void poll();
    return()=>{disposed=true;if(timer!==undefined)window.clearTimeout(timer);};
  },[connectionId,visible,busy,running,target]);
  useEffect(()=>{
    if(!visible||!filter){setFiltered(null);setFilterError('');return;}
    let disposed=false;
    const lines=text.split('\n');
    const timer=window.setTimeout(()=>{
      invoke<number[]>('remote_log_filter',{request:{lines,query:filter,regex,caseSensitive}}).then(indices=>{
        if(!disposed){setFiltered(indices.map(i=>lines[i]).join('\n'));setFilterError('');}
      }).catch(e=>{if(!disposed){setFiltered('');setFilterError(errorText(e));}});
    },200);
    return()=>{disposed=true;window.clearTimeout(timer);};
  },[visible,text,filter,regex,caseSensitive]);
  useEffect(()=>{if(autoScroll&&screen.current)screen.current.scrollTop=screen.current.scrollHeight;},[text,filtered,autoScroll,visible]);
  function start(){
    const value=path.trim();
    if(!value||inflight.current)return;
    cursor.current=null;decoder.current=new TextDecoder();setText('');setOffset(0);setSize(0);setRotations(0);setSkipped(0);setMore(false);setError('');setTarget(value);setRunning(true);
  }
  return <section className="remote-log">
    <h2>{tr('Просмотр логов Debian','Debian log viewer')}</h2>
    <p className="muted">{tr('Читает последние 64 КиБ, затем новые данные примерно каждые 1,2 секунды. В памяти до 2000 строк / 240 000 символов. При скрытии вкладки чтение приостанавливается; ротация определяется по размеру и отпечатку содержимого, не по inode. Возможны пропуски.','Reads the last 64 KiB, then new data about every 1.2 seconds. Up to 2000 lines / 240,000 characters in memory. Hidden tab pauses reads; rotation detection uses size and content anchor, not inode. Data may be missed.')}</p>
    <div className="file-location"><label>{tr('Путь к логу','Log path')}</label><input value={path} disabled={running||busy} maxLength={4096} onChange={e=>setPath(e.target.value)} placeholder="/icm/trc/example.log"/><button className="primary" disabled={running||busy||!path.trim()} onClick={start}>{tr('Начать / заново','Start / restart')}</button></div>
    <div className="actions"><button disabled={!running} onClick={()=>setRunning(false)}>{tr('Пауза','Pause')}</button><button disabled={running||busy||!target||path.trim()!==target} onClick={()=>setRunning(true)}>{tr('Продолжить','Resume')}</button><label className="check"><input type="checkbox" checked={autoScroll} onChange={e=>setAutoScroll(e.target.checked)}/>{tr('Автопрокрутка','Auto-scroll')}</label></div>
    <div className="job-line"><strong className="mono">{target||'—'}</strong><span>{running?(visible&&!busy?tr('Наблюдение','Following'):tr('Приостановлено','Suspended')):tr('Пауза','Paused')}</span></div>
    <p className="muted">{offset} / {size} B · {tr('Обнаружено сбросов','Detected resets')}: {rotations} · {tr('Пропущено начальных байтов','Initial bytes skipped')}: {skipped}{more?' · '+tr('Есть непрочитанные данные','Unread data remains'):''}</p>
    <div className="editor-search"><input value={filter} maxLength={512} onChange={e=>setFilter(e.target.value)} placeholder={tr('Фильтр по тексту','Text filter')}/><label className="check"><input type="checkbox" checked={regex} onChange={e=>setRegex(e.target.checked)}/>Regex</label><label className="check"><input type="checkbox" checked={caseSensitive} onChange={e=>setCaseSensitive(e.target.checked)}/>{tr('Регистр','Case')}</label></div>
    {filterError&&<p className="error" role="alert">{filterError}</p>}
    <pre className="log-output" ref={screen}>{filter?filtered??'':text}</pre>
    {error&&<p className="error" role="alert">{error}</p>}
  </section>;
}
