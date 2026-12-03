import {useEffect,useState,useRef,type DragEvent} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {makeMutation,enqueue,MAX_QUEUE,type FileOperation,type Mutation,type TransferPlan} from './file-actions';
type Entry={name:string;kind:string;size:number|null;modified?:number|null;permissions?:string|null;path?:string};
type Listing={path:string;parent?:string|null;rows:Entry[];truncated:boolean;skipped:number};
type Snapshot={id:string;state:string;bytes:number;total:number|null;elapsedMs:number;message:string|null;cleanupWarning:boolean;filesDone?:number|null;filesTotal?:number|null;partialDirectory?:boolean;partialName?:string|null;resumedBytes?:number|null;phase?:string};
type Direction=TransferPlan['direction'];
type Plan=TransferPlan;
type MutationReply={state:'completed'|'uncertain';message:string};
type Props={connectionId:string;visible:boolean;busy:boolean;onBusy:(busy:boolean)=>void;openEditor:(path:string)=>void;openPreview:(path:string)=>void;openLog:(path:string)=>void;tr:(ru:string,en:string)=>string};
const active=(s:Snapshot|null)=>!!s&&['running','cancelling'].includes(s.state);
const sort=(rows:Entry[],q:string)=>rows.filter(row=>row.name.toLocaleLowerCase().includes(q.toLocaleLowerCase())).sort((a,b)=>Number(b.kind==='directory')-Number(a.kind==='directory')||a.name.localeCompare(b.name));
const posixJoin=(base:string,name:string)=>base.replace(/\/+$/,'')+'/'+name;
const windowsJoin=(base:string,name:string)=>base.replace(/[\\/]+$/,'')+'\\'+name;
const bytes=(n:number|null)=>n===null?'—':n<1024?n+' B':n<1048576?(n/1024).toFixed(1)+' KiB':(n/1048576).toFixed(2)+' MiB';

export function FileManager({connectionId,visible,busy,onBusy,openEditor,openPreview,openLog,tr}:Props){
  const [localPath,setLocalPath]=useState('');
  const [remotePath,setRemotePath]=useState('/');
  const [local,setLocal]=useState<Listing|null>(null);
  const [remote,setRemote]=useState<Listing|null>(null);
  const [localQuery,setLocalQuery]=useState('');
  const [remoteQuery,setRemoteQuery]=useState('');
  const [localSelected,setLocalSelected]=useState<Entry|null>(null);
  const [remoteSelected,setRemoteSelected]=useState<Entry|null>(null);
  const [plan,setPlan]=useState<Plan|null>(null);
  const drag=useRef<{side:'local'|'remote';root:string;row:Entry;token:string}|null>(null);
  const [dropSide,setDropSide]=useState<'local'|'remote'|null>(null);
  const [mutation,setMutation]=useState<Mutation|null>(null);
  const [mutationSide,setMutationSide]=useState<'local'|'remote'>('remote');
  const [mutationReply,setMutationReply]=useState<MutationReply|null>(null);
  const [queue,setQueue]=useState<Plan[]>([]);
  const [queueRunning,setQueueRunning]=useState(false);
  const [queueDone,setQueueDone]=useState(0);
  const [queueTotal,setQueueTotal]=useState(0);
  const batch=useRef<{plans:Plan[];index:number;stop:boolean}|null>(null);
  const [newFolder,setNewFolder]=useState<{side:'local'|'remote';root:string;name:string}|null>(null);
  const opened=useRef(false);
  const [snapshot,setSnapshot]=useState<Snapshot|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const currentId=useRef('');
  const requestBusy=useRef(false);
  const alive=useRef(true);
  const lastState=useRef('');
  const [pollEpoch,setPollEpoch]=useState(0);
  const paths=useRef({local:local?.path??'',remote:remote?.path??''});
  paths.current={local:local?.path??'',remote:remote?.path??''};
  const lastPlan=useRef<{id:string;plan:Plan}|null>(null);
  const cancelOnStart=useRef(false);
  const blocked=busy||pending||active(snapshot)||queueRunning;
  const blockedRef=useRef(false);
  blockedRef.current=blocked;
  const isBusy=useRef(onBusy);
  isBusy.current=onBusy;
  useEffect(()=>{
    alive.current=true;
    return()=>{alive.current=false;};
  },[connectionId]);
  useEffect(()=>{
    let disposed=false;
    let timer:number|undefined;
    async function poll(){
      if(disposed||!currentId.current)return;
      try{
        if(currentId.current){
          const value=await invoke<Snapshot|null>('sftp_transfer_get',{connectionId});
          if(!disposed&&value&&value.id===currentId.current){
            setSnapshot(value);
            const previous=lastState.current;
            lastState.current=value.state;
            if(!active(value)&&['running','cancelling','starting'].includes(previous)){
              const work=batch.current;
              if(work&&value.state==='completed'&&!value.cleanupWarning){
                work.index++;
                setQueueDone(work.index);
                setQueue(work.plans.slice(work.index));
                if(!work.stop&&work.index<work.plans.length){
                  // No automatic retries on failed or uncertain responses.
                  try{
                    const next=await invoke<string>('sftp_transfer_start',{request:{connectionId,...work.plans[work.index],confirmed:true}});
                    if(!disposed){lastPlan.current={id:next,plan:{...work.plans[work.index]}};currentId.current=next;lastState.current='starting';setSnapshot({id:next,state:'running',bytes:0,total:null,elapsedMs:0,message:null,cleanupWarning:false});if(work.stop){try{await invoke('sftp_transfer_cancel',{connectionId,id:next});}catch(e){setError(errorText(e));}}}
                    return;
                  }catch(e){if(!disposed)setError(errorText(e));}
                }
              }
              batch.current=null;setQueueRunning(false);
              currentId.current='';
              setPlan(null);
              // Keep the parent busy until both visible directory snapshots
              // have been refreshed. Refresh failure is not transfer failure.
              const here=paths.current;
              setLocalSelected(null);setRemoteSelected(null);
              try{
                if(here.local){try{const result=await invoke<Listing>('local_list',{path:here.local});if(!disposed){setLocal(result);setLocalPath(result.path);}}catch(e){if(!disposed){setLocal(null);setError(errorText(e));}}}
                if(here.remote&&!disposed){try{const result=await invoke<Listing>('sftp_list',{connectionId,path:here.remote});if(!disposed){setRemote(result);setRemotePath(result.path);}}catch(e){if(!disposed){setRemote(null);setError(errorText(e));}}}
              }finally{if(!disposed)isBusy.current(false);}
            }
          }
        }
      }catch(e){if(!disposed)setError(errorText(e));}
      finally{if(!disposed&&currentId.current)timer=window.setTimeout(()=>void poll(),400);}
    }
    void poll();
    return()=>{disposed=true;if(timer!==undefined)window.clearTimeout(timer);};
  },[connectionId,pollEpoch]);
  async function operation(fn:()=>Promise<void>){
    if(blockedRef.current||requestBusy.current)return;
    requestBusy.current=true;setPending(true);setError('');isBusy.current(true);
    try{await fn();}catch(e){if(alive.current)setError(errorText(e));}finally{requestBusy.current=false;if(alive.current){setPending(false);isBusy.current(false);}}
  }
  function invalidate(){setPlan(null);setMutation(null);setNewFolder(null);}
  async function listLocal(path=localPath){
    await operation(async()=>{
      const value=await invoke<Listing>('local_list',{path});
      setLocal(value);setLocalPath(value.path);setLocalSelected(null);invalidate();
    });
  }
  async function listRemote(path=remotePath){
    await operation(async()=>{
      const value=await invoke<Listing>('sftp_list',{connectionId,path});
      setRemote(value);setRemotePath(value.path);setRemoteSelected(null);invalidate();
    });
  }
  useEffect(()=>{
    if(!visible||blocked||opened.current)return;
    opened.current=true;
    void operation(async()=>{
      isBusy.current(true);
      try{
        try{
          const home=localPath||await invoke<string>('local_home');
          if(!alive.current)return;
          setLocalPath(home);
          const here=await invoke<Listing>('local_list',{path:home});
          if(alive.current){setLocal(here);setLocalPath(here.path);}
        }catch(e){if(alive.current)setError(errorText(e));}
        if(alive.current){
          try{
            const there=await invoke<Listing>('sftp_list',{connectionId,path:'/'});
            if(alive.current){setRemote(there);setRemotePath(there.path);}
          }catch(e){if(alive.current)setError(errorText(e));}
        }
      }finally{if(alive.current)isBusy.current(false);}
    });
  },[visible,localPath,blocked,connectionId]);
  function remoteParent(){const parts=(remote?.path??remotePath).split('/').filter(Boolean);parts.pop();return '/'+parts.join('/');}
  function prepare(direction:Direction){
    if(!remote)return;
    if(direction==='remote_copy'&&remoteSelected&&['file','directory'].includes(remoteSelected.kind)){
      const source=posixJoin(remote.path,remoteSelected.name);
      setPlan({direction,localPath:'',remoteSource:source,remotePath:source+'.copy',recursive:remoteSelected.kind==='directory'});
    }else if(!local)return;
    else if(direction==='upload'&&localSelected&&['file','directory'].includes(localSelected.kind)&&localSelected.path){
      setPlan({direction,localPath:localSelected.path,remotePath:posixJoin(remote.path,localSelected.name),recursive:localSelected.kind==='directory'});
    }else if(direction==='download'&&remoteSelected&&['file','directory'].includes(remoteSelected.kind)){
      setPlan({direction,localPath:windowsJoin(local.path,remoteSelected.name),remotePath:posixJoin(remote.path,remoteSelected.name),recursive:remoteSelected.kind==='directory'});
    }
    setMutation(null);setNewFolder(null);setError('');
  }
  function prepareMutation(operation:FileOperation,side:'local'|'remote'){
    const listing=side==='local'?local:remote;
    if(!listing)return;
    if(operation==='mkdir'){
      setPlan(null);setMutation(null);setMutationReply(null);setError('');
      setNewFolder({side,root:listing.path,name:tr('Новая папка','New folder')});return;
    }
    setNewFolder(null);
    const next=makeMutation(operation,listing.path,side==='local'?localSelected:remoteSelected,side);
    setMutationSide(side);
    if(!next){setError(tr('Обновите каталог и выберите обычный файл или каталог с доступными метаданными.','Refresh directory and select a regular file or directory with metadata.'));return;}
    setPlan(null);setMutation(next);setMutationReply(null);setError('');
  }
  async function mutate(request=mutation,side=mutationSide){
    if(!request||requestBusy.current||blockedRef.current||(request.operation==='delete'&&request.deleteConfirmation!==request.source))return;
    await operation(async()=>{
      isBusy.current(true);
      try{
        const localOperation=side==='local';
        const verified={...request,confirmed:true};
        const reply=await invoke<MutationReply>(localOperation?'local_mutate':'sftp_mutate',{request:localOperation?verified:{connectionId,...verified}});
        setMutationReply(reply);setMutation(null);setNewFolder(null);
        if(localOperation){
          setLocalSelected(null);
          if(local){try{const value=await invoke<Listing>('local_list',{path:local.path});setLocal(value);setLocalPath(value.path);}catch(e){setLocal(null);setError(errorText(e));}}
        }else{
          setRemoteSelected(null);
          if(remote){try{const value=await invoke<Listing>('sftp_list',{connectionId,path:remote.path});setRemote(value);setRemotePath(value.path);}catch(e){setRemote(null);setError(errorText(e));}}
        }
      }finally{isBusy.current(false);}
    });
  }
  function createFolder(){
    if(!newFolder||blockedRef.current)return;
    const {side,root,name}=newFolder;
    const trimmed=name.trim();
    if(!trimmed||trimmed==='.'||trimmed==='..'||(trimmed.includes('/')||trimmed.includes('\\')||[...trimmed].some(c=>c.charCodeAt(0)<32||c.charCodeAt(0)===127))||trimmed.length>255){setError(tr('Введите только имя новой папки без разделителей пути.','Enter a folder name without path separators.'));return;}
    if((side==='local'?local:remote)?.path!==root){setNewFolder(null);return;}
    const base=makeMutation('mkdir',root,null,side);
    if(base)void mutate({...base,destination:(side==='local'?windowsJoin:posixJoin)(root,trimmed)},side);
  }
  function addToQueue(){
    if(!plan||blockedRef.current||plan.resumable)return;
    const next=enqueue(queue,plan);
    if(!next){setError(tr('Очередь заполнена или такой файл уже добавлен.','Queue full or duplicate transfer.'));return;}
    setQueue(next);setPlan(null);setError('');
  }
  async function startQueue(){
    if(!queue.length||requestBusy.current||blockedRef.current)return;
    const plans=queue.map(p=>({...p}));
    requestBusy.current=true;setPending(true);setError('');setQueueRunning(true);setQueueTotal(plans.length);setQueueDone(0);isBusy.current(true);
    batch.current={plans,index:0,stop:false};cancelOnStart.current=false;
    try{
      const id=await invoke<string>('sftp_transfer_start',{request:{connectionId,...plans[0],confirmed:true}});
      lastPlan.current={id,plan:{...plans[0]}};currentId.current=id;lastState.current='starting';setSnapshot({id,state:'running',bytes:0,total:null,elapsedMs:0,message:null,cleanupWarning:false});setPollEpoch(v=>v+1);
      if(cancelOnStart.current||batch.current?.stop){try{await invoke('sftp_transfer_cancel',{connectionId,id});}catch(e){setError(errorText(e));}}
    }catch(e){batch.current=null;setQueueRunning(false);isBusy.current(false);setError(errorText(e));}
    finally{requestBusy.current=false;setPending(false);}
  }
  async function start(chosen=plan){
    if(!chosen||requestBusy.current||blockedRef.current||!visible)return;
    requestBusy.current=true;setPending(true);setError('');isBusy.current(true);cancelOnStart.current=false;
    try{
      const id=await invoke<string>('sftp_transfer_start',{request:{connectionId,...chosen,confirmed:true}});
      lastPlan.current={id,plan:{...chosen}};currentId.current=id;lastState.current='starting';
      setSnapshot({id,state:'running',bytes:0,total:null,elapsedMs:0,message:null,cleanupWarning:false});setPollEpoch(v=>v+1);
      if(cancelOnStart.current){try{await invoke('sftp_transfer_cancel',{connectionId,id});}catch(e){setError(errorText(e));}}
    }catch(e){isBusy.current(false);setError(errorText(e));}
    finally{requestBusy.current=false;setPending(false);}
  }
  async function cancel(){
    cancelOnStart.current=true;
    if(batch.current)batch.current.stop=true;
    const id=currentId.current;
    if(!id)return;
    try{await invoke('sftp_transfer_cancel',{connectionId,id});}catch(e){setError(errorText(e));}
  }
  function dragStart(event:DragEvent,side:'local'|'remote',root:string,row:Entry){
    if(blockedRef.current||!visible||!['file','directory'].includes(row.kind)||(side==='local'&&!row.path)){event.preventDefault();return;}
    const token=crypto.randomUUID();
    drag.current={side,root,row,token};
    event.dataTransfer.effectAllowed='copy';
    event.dataTransfer.setData('application/x-netstudio-copy',token);
    (side==='local'?setLocalSelected:setRemoteSelected)(row);
  }
  function endDrag(){drag.current=null;setDropSide(null);}
  function allowDrop(event:DragEvent,side:'local'|'remote'){
    if(blockedRef.current||!visible||!drag.current||drag.current.side===side||!local||!remote||!event.dataTransfer.types.includes('application/x-netstudio-copy'))return;
    event.preventDefault();event.dataTransfer.dropEffect='copy';setDropSide(side);
  }
  function drop(event:DragEvent,side:'local'|'remote'){
    event.preventDefault();const source=drag.current;endDrag();
    if(!source||source.side===side||!visible||blockedRef.current||requestBusy.current||!local||!remote||event.dataTransfer.getData('application/x-netstudio-copy')!==source.token)return;
    const listing=source.side==='local'?local:remote;
    if(listing.path!==source.root||!listing.rows.includes(source.row))return;
    const row=source.row;
    if(row.name==='.'||row.name==='..'||row.name.includes('/')||row.name.includes('\\')||!['file','directory'].includes(row.kind))return;
    const chosen:Plan=source.side==='local'?{direction:'upload',localPath:row.path??'',remotePath:posixJoin(remote.path,row.name),recursive:row.kind==='directory'}:{direction:'download',localPath:windowsJoin(local.path,row.name),remotePath:posixJoin(remote.path,row.name),recursive:row.kind==='directory'};
    if(!chosen.localPath)return;
    setMutation(null);setNewFolder(null);setPlan(chosen);void start(chosen);
  }
  function pane(side:'local'|'remote'){
    const isLocal=side==='local', listing=isLocal?local:remote, path=isLocal?localPath:remotePath, query=isLocal?localQuery:remoteQuery;
    const selection=isLocal?localSelected:remoteSelected;
    const setSelection=isLocal?setLocalSelected:setRemoteSelected;
    const list=isLocal?listLocal:listRemote;
    return <section className={'file-pane'+(dropSide===side?' drop-target':'')} onDragOver={e=>allowDrop(e,side)} onDragLeave={e=>{if(!(e.relatedTarget instanceof Node)||!e.currentTarget.contains(e.relatedTarget))setDropSide(null);}} onDrop={e=>drop(e,side)}><h3>{isLocal?'Windows':tr('Сервер Debian','Debian server')}</h3>
      <form className="file-location" onSubmit={e=>{e.preventDefault();void list();}}>
        <button type="button" title={tr('Перейти в родительский каталог','Go to parent directory')} disabled={blocked||!listing||(isLocal&&!listing.parent)} onClick={()=>void list(isLocal?listing?.parent??path:remoteParent())}>↑</button>
        <input aria-label={tr('Каталог','Directory')} value={path} disabled={blocked} maxLength={4096} onChange={e=>{(isLocal?setLocalPath:setRemotePath)(e.target.value);invalidate();}} required/>
        <button disabled={blocked||!path}>{tr('Открыть','Open')}</button>
      </form>
      {listing&&<div className="file-breadcrumbs" aria-label={tr('Путь каталога','Directory path')}>{(isLocal?listing.path.split('\\').filter(Boolean):['/',...listing.path.split('/').filter(Boolean)]).map((part,index,parts)=>{const target=isLocal?parts.slice(0,index+1).join('\\')+(index===0?'\\':''):'/'+parts.slice(1,index+1).join('/');return <button key={index} type="button" title={target} disabled={blocked||index===parts.length-1} onClick={()=>void list(target)}>{part}{index<parts.length-1?' ›':''}</button>;})}</div>}
      <input aria-label={tr('Фильтр','Filter')} value={query} onChange={e=>(isLocal?setLocalQuery:setRemoteQuery)(e.target.value)} placeholder={tr('Фильтр по имени','Filter by name')}/>
      <p className="muted">{listing?listing.path+' · '+listing.rows.length+(listing.truncated?' · '+tr('Достигнут лимит','Limit reached'):'')+(listing.skipped?' · '+tr('Пропущено: ','Skipped: ')+listing.skipped:''):tr('Откройте каталог','Open a directory')}</p>
      <div className="file-table table-scroll"><table><thead><tr><th>{tr('Имя','Name')}</th><th>{tr('Тип','Type')}</th><th>{tr('Размер','Size')}</th>{!isLocal&&<th>{tr('Права','Mode')}</th>}</tr></thead><tbody>{listing&&(isLocal?!!listing.parent:listing.path!=='/')&&<tr><td colSpan={isLocal?3:4}><button className="remote-file" disabled={blocked} title={tr('На уровень выше','Parent directory')} onClick={()=>void list(isLocal?listing.parent??path:remoteParent())}>↑ ..</button></td></tr>}
      {newFolder?.side===side&&listing?.path===newFolder.root&&<tr className="file-selected"><td colSpan={isLocal?3:4}><form className="inline-folder" onSubmit={e=>{e.preventDefault();createFolder();}}><span>▱</span><input autoFocus onFocus={e=>e.target.select()} aria-label={tr('Имя новой папки','New folder name')} value={newFolder.name} maxLength={255} disabled={blocked} onChange={e=>setNewFolder({...newFolder,name:e.target.value})} onKeyDown={e=>{if(e.key==='Escape')setNewFolder(null);}}/><button className="primary" disabled={blocked}>{tr('Создать','Create')}</button><button type="button" onClick={()=>setNewFolder(null)} disabled={blocked}>×</button></form></td></tr>}
      {sort(listing?.rows??[],query).map(row=><tr key={row.name} draggable={!blocked&&!!listing&&['file','directory'].includes(row.kind)&&(!isLocal||!!row.path)} onDragStart={e=>{if(listing)dragStart(e,side,listing.path,row);else e.preventDefault();}} onDragEnd={endDrag} className={selection?.name===row.name?'file-selected':''} onClick={()=>{if(!blocked){setSelection(row);invalidate();}}} onDoubleClick={()=>{if(blocked)return;if(row.kind==='directory')void list(isLocal?row.path??windowsJoin(listing?.path??path,row.name):posixJoin(listing?.path??path,row.name));else if(!isLocal&&row.kind==='file')openPreview(posixJoin(listing?.path??path,row.name));}}>
        <td><button className="remote-file" title={row.kind==='directory'?tr('Двойной щелчок — открыть ','Double-click to open ')+row.name:row.name} disabled={blocked} onKeyDown={e=>{if(e.key==='Enter'&&row.kind==='directory'){e.preventDefault();void list(isLocal?row.path??windowsJoin(listing?.path??path,row.name):posixJoin(listing?.path??path,row.name));}}}>{row.kind==='directory'?'▱':row.kind==='symlink'?'↗':'·'} {row.name}</button></td>
        <td>{row.kind==='directory'?tr('Каталог','Directory'):row.kind==='file'?tr('Файл','File'):row.kind==='symlink'?tr('Ссылка','Link'):row.kind}</td><td>{bytes(row.size)}</td>{!isLocal&&<td className="mono">{row.permissions??'—'}</td>}
      </tr>)}</tbody></table></div>
      {!isLocal&&selection?.kind==='file'&&listing&&<button disabled={blocked} title={tr('Просмотреть и скопировать текст без редактирования','View and copy text without editing')} onClick={()=>openPreview(posixJoin(listing.path,selection.name))}>{tr('Просмотреть','Preview')}</button>}
      {!isLocal&&selection?.kind==='file'&&listing&&<button disabled={blocked} onClick={()=>openEditor(posixJoin(listing.path,selection.name))}>{tr('Открыть в редакторе','Open in editor')}</button>}
      {!isLocal&&selection?.kind==='file'&&listing&&<button disabled={blocked} onClick={()=>openLog(posixJoin(listing.path,selection.name))}>{tr('Наблюдать лог','Follow log')}</button>}
      {listing&&<div className="actions file-mutation-actions"><button disabled={blocked} title={tr('Создать папку в текущем каталоге','Create a folder in this directory')} onClick={()=>prepareMutation('mkdir',side)}>{tr('Новая папка','New folder')}</button><button disabled={blocked||!selection||!['file','directory'].includes(selection.kind)} onClick={()=>prepareMutation('move',side)}>{tr('Переименовать / переместить','Rename / move')}</button><button disabled={blocked||!selection||!['file','directory'].includes(selection.kind)} onClick={()=>prepareMutation('delete',side)}>{tr('Удалить','Delete')}</button></div>}
      {!isLocal&&selection&&['file','directory'].includes(selection.kind)&&listing&&<button disabled={blocked} onClick={()=>prepare('remote_copy')}>{tr('Копировать внутри Debian','Copy within Debian')}</button>}
      {selection?.kind==='directory'&&<button disabled={blocked} onClick={()=>void list(isLocal?selection.path??path:posixJoin(listing?.path??path,selection.name))}>{tr('Открыть выбранный каталог','Open selected directory')}</button>}
    </section>;
  }
  const measuring=snapshot?.state==='running'&&snapshot.phase==='transferring';
  const speed=measuring&&snapshot.elapsedMs>0?Math.max(0,snapshot.bytes-(snapshot.resumedBytes??0))/(snapshot.elapsedMs/1000):0;
  const eta=measuring&&snapshot.total!==null&&speed>0?Math.max(0,Math.ceil((snapshot.total-snapshot.bytes)/speed)):null;
  return <section className="file-manager">
    <p className="muted">{tr('Перетащите файл или папку на противоположную панель для копирования в открытый каталог. Двойной щелчок открывает каталог. Передача не перезаписывает существующие файлы; ссылки не открываются автоматически.','Drag a file or folder to the opposite pane to copy into its open directory. Double-click opens a directory. Transfers never intentionally overwrite existing files; links are not opened automatically.')}</p>
    <div className="file-panes">{pane('local')}{pane('remote')}</div>
    <div className="actions file-actions"><button className="primary" disabled={blocked||!local||!remote||!localSelected||!['file','directory'].includes(localSelected.kind)} onClick={()=>prepare('upload')}>{tr('Загрузить на сервер →','Upload to server →')}</button><button className="primary" disabled={blocked||!local||!remote||!remoteSelected||!['file','directory'].includes(remoteSelected.kind)} onClick={()=>prepare('download')}>{tr('← Скачать на Windows','← Download to Windows')}</button><button disabled={blocked||!localPath} onClick={()=>void listLocal(local?.path??localPath)}>{tr('Обновить Windows','Refresh Windows')}</button><button disabled={blocked||!remotePath} onClick={()=>void listRemote(remote?.path??remotePath)}>{tr('Обновить Debian','Refresh Debian')}</button></div>
    {mutation&&<div className="transfer-plan"><h3>{mutationSide==='local'?'Windows':'Debian'} · {mutation.operation==='mkdir'?tr('Создать каталог','Create directory'):mutation.operation==='move'?tr('Переименовать / переместить','Rename / move'):tr('Удалить','Delete')}</h3>
      {mutation.source&&<p className="mono">{mutation.source}</p>}
      {mutation.operation!=='delete'&&<label>{tr('Абсолютный путь назначения','Absolute destination path')}<input value={mutation.destination??''} disabled={blocked} maxLength={4096} onChange={e=>setMutation({...mutation,destination:e.target.value,confirmed:false})}/></label>}
      {mutation.operation==='delete'&&<><p className="error">{tr('Удаление окончательное. Удаляется только выбранный обычный файл или пустой каталог, без рекурсии.','Permanent deletion. Only the selected regular file or empty directory is removed, without recursion.')}</p><label>{tr('Введите полный путь удаляемого объекта','Type the full path to delete')}<input value={mutation.deleteConfirmation??''} disabled={blocked} maxLength={4096} onChange={e=>setMutation({...mutation,deleteConfirmation:e.target.value,confirmed:false})}/></label></>}
      <div className="actions"><button className="primary" disabled={blocked||(mutation.operation==='delete'?mutation.deleteConfirmation!==mutation.source:!mutation.destination||mutation.destination===mutation.source)} onClick={()=>void mutate()}>{tr('Выполнить','Execute')}</button><button disabled={blocked} onClick={()=>setMutation(null)}>{tr('Отмена','Cancel')}</button></div>
    </div>}
    {mutationReply&&<div role="status" className="transfer-plan"><strong>{mutationReply.state==='completed'?tr('Операция подтверждена','Operation acknowledged'):tr('Результат не подтверждён. Проверьте каталог.','Outcome uncertain. Inspect directory.')}</strong><p>{mutationReply.message}</p><button onClick={()=>setMutationReply(null)}>{tr('Закрыть','Dismiss')}</button></div>}
    {plan&&<div className="transfer-plan"><h3>{plan.direction==='remote_copy'?tr('Копирование внутри Debian','Copy within Debian'):plan.direction==='upload'?tr('Загрузка','Upload'):tr('Скачивание','Download')}</h3>
      {plan.recursive&&<p className="muted">{tr('Копирование папки со вложениями: до 1000 объектов, 1 ГиБ и 16 уровней. Назначение должно отсутствовать. При отмене или ошибке уже скопированные файлы остаются; ссылки не поддерживаются.','Recursive folder copy: up to 1000 entries, 1 GiB and 16 levels. Destination must not exist. Completed files remain on cancellation or error; links are unsupported.')}</p>}
       {plan.direction==='remote_copy'?<><label>{tr('Debian — источник','Debian — source')}<input value={plan.remoteSource??''} readOnly/></label><p className="muted">{tr('Данные передаются через память клиента, без записи на диск Windows. SHA-256 проверяется перед публикацией; после 100% может идти проверка.','Data streams through client memory without Windows disk staging. SHA-256 is verified before publication; verification may continue after 100%.')}</p></>:<label>{tr('Windows — полный путь','Windows — full path')}<input value={plan.localPath} disabled={blocked||plan.direction==='upload'} onChange={e=>{setPlan({...plan,localPath:e.target.value});}} maxLength={4096}/></label>}
      <label>{tr('Debian — путь назначения / источника','Debian — destination / source path')}<input value={plan.remotePath} disabled={blocked||plan.direction==='download'} onChange={e=>{setPlan({...plan,remotePath:e.target.value});}} maxLength={4096}/></label>
      {plan.direction==='download'&&!plan.recursive&&<><label className="check"><input type="checkbox" checked={!!plan.resumable} disabled={blocked} onChange={e=>{setPlan({...plan,resumable:e.target.checked,resumeFrom:undefined});}}/>{tr('Сохранять частичный файл для докачки','Keep partial file for resume')}</label>{plan.resumable&&<><label>{tr('Имя ранее сохранённого .part (пусто — новое скачивание)','Retained .part file name (empty — new download)')}<input value={plan.resumeFrom??''} maxLength={160} disabled={blocked} onChange={e=>{setPlan({...plan,resumeFrom:e.target.value.trim()||undefined});}} placeholder=".netstudio-resume-… .part"/></label><p className="muted">{tr('Укажите только имя из того же каталога Windows. Используйте те же сервер, логин и точные пути. Ранее скачанные байты проверяются по серверу; старый .part не изменяется и не удаляется. Докачка выполняется только вручную, вне очереди.','Enter only the file name from the same Windows directory. Use the same server, username and exact paths. Previously downloaded bytes are checked against the server; the old .part is not modified or deleted. Resume is manual and outside the queue.')}</p></>}</>}
      <div className="actions"><button className="primary" disabled={blocked} onClick={()=>void start()}>{plan.resumeFrom?tr('Проверить и продолжить','Verify and resume'):tr('Начать передачу','Start transfer')}</button><button disabled={blocked||!!plan.resumable||queue.length>=MAX_QUEUE} onClick={addToQueue}>{tr('Добавить в очередь','Add to queue')}</button><button disabled={blocked} onClick={invalidate}>{tr('Закрыть','Close')}</button></div>
    </div>}
    {(queue.length>0||queueRunning)&&<div className="transfer-plan"><div className="job-line"><h3>{tr('Очередь передачи','Transfer queue')} · {queue.length}/{MAX_QUEUE}</h3>{queueRunning&&<span>{queueDone}/{queueTotal}</span>}</div>
      <div className="table-scroll"><table><thead><tr><th>{tr('Направление','Direction')}</th><th>{tr('Источник','Source')}</th><th>{tr('Назначение','Destination')}</th><th/></tr></thead><tbody>{queue.map((item,i)=><tr key={i}><td>{item.direction==='remote_copy'?'Debian → Debian':item.direction==='upload'?'Windows → Debian':'Debian → Windows'}{item.recursive?' · '+tr('Папка','Folder'):''}</td><td className="mono">{item.direction==='remote_copy'?item.remoteSource:item.direction==='upload'?item.localPath:item.remotePath}</td><td className="mono">{item.direction==='download'?item.localPath:item.remotePath}</td><td><button disabled={blocked} onClick={()=>{setQueue(q=>q.filter((_,j)=>j!==i));}}>×</button></td></tr>)}</tbody></table></div>
      <p className="muted">{tr('Файлы передаются по очереди. При ошибке, отмене или предупреждении об очистке очередь останавливается. Повтор только вручную после проверки.','Transfers run sequentially. Errors, cancellation or cleanup warnings stop the queue. Retry manually after inspection.')}</p>
      <div className="actions"><button className="primary" disabled={blocked||!queue.length} onClick={()=>void startQueue()}>{tr('Запустить очередь','Start queue')}</button><button disabled={blocked} onClick={()=>{setQueue([]);}}>{tr('Очистить','Clear')}</button><button disabled={!queueRunning} onClick={()=>void cancel()}>{tr('Остановить очередь','Stop queue')}</button></div>
    </div>}
    {snapshot&&<div className="transfer-plan"><div className="job-line"><strong>{({running:tr('Передача','Transferring'),cancelling:tr('Отмена','Cancelling'),completed:tr('Завершено','Completed'),failed:tr('Ошибка','Failed'),cancelled:tr('Отменено','Cancelled')} as Record<string,string>)[snapshot.state]??snapshot.state}</strong><span>{bytes(snapshot.bytes)} / {bytes(snapshot.total)}</span></div>
      {snapshot.total===null?<progress/>:<progress max={Math.max(1,snapshot.total)} value={snapshot.total===0&&snapshot.state==='completed'?1:snapshot.bytes}/>}
      <p className="muted">{measuring?bytes(speed)+'/s':'—'} · {tr('Осталось примерно','Estimated remaining')}: {eta===null?'—':eta+' s'}</p>
      {active(snapshot)&&<p role="status" className="muted">{({preparing:tr('Подготовка','Preparing'),verifying_prefix:tr('Проверка сохранённой части по серверу','Verifying retained prefix against server'),transferring:tr('Передача данных','Transferring data'),verifying:tr('Проверка и публикация файла','Verifying and publishing file')} as Record<string,string>)[snapshot.phase??'preparing']??snapshot.phase}</p>}
      {snapshot.resumedBytes!=null&&<p role="status">{tr('Повторно использовано после проверки','Reused after verification')}: {bytes(snapshot.resumedBytes)}</p>}
      {snapshot.partialName&&!active(snapshot)&&snapshot.state!=='completed'&&lastPlan.current?.id===snapshot.id&&lastPlan.current.plan.direction==='download'&&lastPlan.current.plan.resumable&&<button disabled={blocked} onClick={()=>{const previous=lastPlan.current;if(previous?.id===snapshot.id&&snapshot.partialName){setMutation(null);setNewFolder(null);setPlan({...previous.plan,resumeFrom:snapshot.partialName});}}}>{tr('Подготовить докачку этого файла','Prepare resume of this file')}</button>}
      {snapshot.partialName&&<p role="status">{tr('Локальный временный файл в каталоге назначения','Local temporary file in destination directory')}: <code>{snapshot.partialName}</code>{!active(snapshot)&&' · '+tr('Сохраните имя для ручной докачки; файл может потребовать проверки или удаления.','Keep this name for manual resume; inspect or remove the file if needed.')}</p>}
      {snapshot.filesTotal!=null&&<p role="status">{tr('Файлы','Files')}: {snapshot.filesDone??0}/{snapshot.filesTotal}</p>}
       {snapshot.partialDirectory&&!active(snapshot)&&<p className="error" role="alert">{tr('Возможно, осталась частично скопированная папка. Проверьте назначение вручную; автоматического удаления или продолжения нет.','A partial destination folder may remain. Inspect it manually; no automatic deletion or resume.')}</p>}
       {snapshot.message&&<p role="alert">{snapshot.message}</p>}{snapshot.cleanupWarning&&<p className="error">{tr('Временный файл .netstudio-*.part мог остаться, либо публикация не подтверждена. Проверьте каталог вручную.','Temporary .netstudio-*.part may remain, or publication was not confirmed. Inspect the directory manually.')}</p>}
      <button disabled={snapshot.state!=='running'} onClick={()=>void cancel()}>{tr('Отменить передачу','Cancel transfer')}</button>
    </div>}
    {error&&<p className="error" role="alert">{error}</p>}
  </section>;
}
