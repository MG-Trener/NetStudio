import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {isDisconnected,searchTracking} from './remote-recovery';
type Hit={path:string;line:number|null;snippet:string|null};
type Snapshot={id:string;state:string;entries:number;files:number;bytes:number;skipped:number;depthLimited:boolean;hits:Hit[];message:string|null};
type Props={connectionId:string;visible:boolean;busy:boolean;onBusy:(v:boolean)=>void;openEditor:(path:string)=>void;tr:(ru:string,en:string)=>string};
const active=(s:Snapshot|null)=>!!s&&['running','cancelling'].includes(s.state);
export function RemoteSearch({connectionId,visible,busy,onBusy,openEditor,tr}:Props){
  const [root,setRoot]=useState('/var/log');
  const [query,setQuery]=useState('');
  const [mode,setMode]=useState<'name'|'content'>('name');
  const [regex,setRegex]=useState(false);
  const [caseSensitive,setCaseSensitive]=useState(false);
  const [maxDepth,setMaxDepth]=useState(3);
  const [confirmed,setConfirmed]=useState(false);
  const [pending,setPending]=useState(false);
  const [snapshot,setSnapshot]=useState<Snapshot|null>(null);
  const [error,setError]=useState('');
  const id=useRef('');
  const gate=useRef(false);
  const watching=useRef(false);
  const [recovering,setRecovering]=useState(false);
  const [pollEpoch,setPollEpoch]=useState(0);
  const shown=useRef(visible);
  shown.current=visible;
  const locked=busy||pending||recovering||active(snapshot);
  useEffect(()=>{
    let stopped=false;
    let timer:number|undefined;
    async function poll(){
      if(stopped||!watching.current)return;
      if(gate.current){timer=window.setTimeout(()=>void poll(),100);return;}
      let delay=shown.current?500:1500;
      try{
        const value=await invoke<Snapshot|null>('remote_search_get',{connectionId});
        if(stopped)return;
        // Rust owns the single search slot for this exact SSH connection.
        // A failed start reply is not evidence that no job was registered.
        const next=searchTracking(value);
        id.current=next.id;
        watching.current=next.watch;
        setSnapshot(value);
        setRecovering(false);
        onBusy(next.watch);
      }catch(e){
        if(!stopped){
          setError(errorText(e));
          if(isDisconnected(e)){
            id.current='';watching.current=false;setSnapshot(null);setRecovering(false);onBusy(false);
          }else{
            setRecovering(true);delay=2000;
          }
        }
      }finally{if(!stopped&&watching.current)timer=window.setTimeout(()=>void poll(),delay);}
    }
    void poll();
    return()=>{stopped=true;if(timer!==undefined)window.clearTimeout(timer);};
  },[connectionId,onBusy,pollEpoch]);
  async function start(){
    if(gate.current||watching.current||locked||!confirmed)return;
    gate.current=true;watching.current=true;id.current='';
    setPending(true);setError('');setConfirmed(false);onBusy(true);
    try{
      const value=await invoke<string>('remote_search_start',{request:{connectionId,root:root.trim(),query,mode,regex,caseSensitive,maxDepth,confirmed}});
      id.current=value;
      setSnapshot({id:value,state:'running',entries:0,files:0,bytes:0,skipped:0,depthLimited:false,hits:[],message:null});
    }catch(e){setRecovering(true);setError(errorText(e));}
    finally{gate.current=false;setPending(false);setPollEpoch(v=>v+1);}
  }
  async function cancel(){const current=id.current;if(!current)return;try{await invoke('remote_search_cancel',{connectionId,id:current});}catch(e){if(id.current===current)setError(errorText(e));}}
  const states:Record<string,string>={running:tr('Поиск','Searching'),cancelling:tr('Отмена','Cancelling'),completed:tr('Завершено','Completed'),limited:tr('Достигнут лимит','Limit reached'),cancelled:tr('Отменено','Cancelled'),failed:tr('Ошибка','Failed')};
  const limits:Record<string,string>={time_limit:tr('Лимит времени','Time limit'),entry_limit:tr('Лимит записей','Entry limit'),result_limit:tr('Лимит совпадений','Result limit'),content_limit:tr('Лимит чтения содержимого','Content read limit')};
  return <section className="remote-search">
    <h2>{tr('Поиск файлов Debian','Debian file search')}</h2>
    <p className="muted">{tr('Рекурсивный поиск через SFTP без выполнения команд. До 5000 записей, 500 совпадений, 60 секунд; для содержимого — UTF-8, до 256 файлов, 512 КиБ каждый и 16 МиБ всего. Пропущенные файлы и ограниченная глубина отмечаются.','Recursive SFTP search without commands. Up to 5000 entries, 500 hits, 60 seconds; content: UTF-8, 256 files, 512 KiB each and 16 MiB total. Skips and depth limits are reported.')}</p>
    <form className="scan-form" onSubmit={e=>{e.preventDefault();void start();}}>
      <label>{tr('Корневой каталог','Root directory')}<input value={root} disabled={locked} maxLength={4096} required onChange={e=>{setRoot(e.target.value);setConfirmed(false);}}/></label>
      <div className="remote-fields"><label>{tr('Что искать','Search for')}<input value={query} disabled={locked} maxLength={512} required onChange={e=>{setQuery(e.target.value);setConfirmed(false);}}/></label><label>{tr('Глубина','Depth')}<input type="number" min={0} max={12} value={maxDepth} disabled={locked} onChange={e=>{setMaxDepth(Number(e.target.value));setConfirmed(false);}}/></label><label>{tr('Режим','Mode')}<select value={mode} disabled={locked} onChange={e=>{setMode(e.target.value as 'name'|'content');setConfirmed(false);}}><option value="name">{tr('Имя файла / каталога','File / directory name')}</option><option value="content">{tr('Содержимое файла','File content')}</option></select></label></div>
      <label className="check"><input type="checkbox" checked={regex} disabled={locked} onChange={e=>{setRegex(e.target.checked);setConfirmed(false);}}/>{tr('Регулярное выражение (Rust regex)','Regular expression (Rust regex)')}</label>
      <label className="check"><input type="checkbox" checked={caseSensitive} disabled={locked} onChange={e=>{setCaseSensitive(e.target.checked);setConfirmed(false);}}/>{tr('Учитывать регистр','Case sensitive')}</label>
      <label className="check"><input type="checkbox" checked={confirmed} disabled={locked} onChange={e=>setConfirmed(e.target.checked)}/>{tr('Разрешаю чтение указанного каталога и вложенных файлов.','Authorize reading this directory and nested files.')}</label>
      <div className="actions"><button className="primary" disabled={locked||!confirmed||!query||!root.trim()}>{tr('Начать поиск','Search')}</button><button type="button" disabled={snapshot?.state!=='running'} onClick={()=>void cancel()}>{tr('Остановить','Stop')}</button></div>
    </form>
    {snapshot&&<><div className="job-line"><strong>{states[snapshot.state]??snapshot.state}</strong><span>{tr('Совпадения','Matches')}: {snapshot.hits.length}</span></div>
      <p className="muted">{tr('Записей','Entries')}: {snapshot.entries} · {tr('Файлов','Files')}: {snapshot.files} · {tr('Прочитано','Read')}: {(snapshot.bytes/1024).toFixed(1)} KiB · {tr('Пропущено','Skipped')}: {snapshot.skipped}</p>
      {snapshot.depthLimited&&<p className="muted">{tr('Часть вложенных каталогов не проверена из-за лимита глубины.','Some nested directories were not searched due to the depth limit.')}</p>}
      {snapshot.message&&<p role="alert">{limits[snapshot.message]??snapshot.message}</p>}
      <div className="table-scroll search-results"><table><thead><tr><th>{tr('Путь','Path')}</th><th>{tr('Строка','Line')}</th><th>{tr('Фрагмент','Snippet')}</th></tr></thead><tbody>{snapshot.hits.map((hit,i)=><tr key={i}><td className="mono">{hit.line!==null?<button className="remote-file" disabled={locked} onClick={()=>openEditor(hit.path)}>{hit.path}</button>:hit.path}</td><td>{hit.line??'—'}</td><td>{hit.snippet??'—'}</td></tr>)}</tbody></table></div>
    </>}
    {recovering&&<p className="muted" role="status">{tr('Проверяется состояние поиска на сервере. Повторный запуск заблокирован до получения ответа.','Recovering search state. A new search is blocked until the backend responds.')}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
  </section>;
}
