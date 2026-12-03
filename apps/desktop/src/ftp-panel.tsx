import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {downloadPath,uploadable,fileSize,type LocalEntry,type LocalListing} from './ftp-files';
import {enqueueTransfer,transferMetrics,MAX_FTP_QUEUE,type TransferPlan,type TransferProgress} from './ftp-queue';

type Entry={name:string;kind:'file'|'directory'|'other';size:number|null};
type Reply={state:string;connected:boolean;directory:string|null;entries:Entry[];rawListing:string|null;limited:boolean;transferred:number|null;uniqueName:string|null};
type SecurityMode='plain'|'explicit'|'implicit';
type Mutation={operation:'mkdir';name:string}|{operation:'rename';source:string;destination:string;confirmation:string}|{operation:'delete';name:string;confirmation:string};
type MutationDraft={operation:'mkdir'|'rename'|'delete';source:string;name:string;confirmation:string;directory:string};
type Request={action:'connect';initialRemote?:string|null;mode:SecurityMode;host:string;port:number;username:string;password:string;authorized:boolean;cleartext:boolean}|{action:'list'|'disconnect'}|{action:'cwd';path:string}|{action:'mutate';expectedDirectory:string;mutation:Mutation}|TransferPlan;
type FtpProfile={localDirectory:string;remoteDirectory:string;securityMode:SecurityMode;id:string;name:string;host:string;port:number;username:string;rememberPassword:boolean};
type PasswordMode='keep'|'replace'|'remove';
type SavedRequest={action:'connect_saved';id:string;authorized:boolean;cleartext:boolean;password:string|null};
type Props={visible:boolean;ready:boolean;tr:(ru:string,en:string)=>string};
export function FtpPanel({visible,ready,tr}:Props){
  const [profiles,setProfiles]=useState<FtpProfile[]>([]);
  const [profileId,setProfileId]=useState('');
  const [siteName,setSiteName]=useState('');
  const [initialLocal,setInitialLocal]=useState('');
  const [initialRemote,setInitialRemote]=useState('');
  const [remoteSelected,setRemoteSelected]=useState<Entry|null>(null);
  const [mutation,setMutation]=useState<MutationDraft|null>(null);
  const [remember,setRemember]=useState(false);
  const [passwordMode,setPasswordMode]=useState<PasswordMode>('keep');
  const [deleteConfirmed,setDeleteConfirmed]=useState(false);
  const [sitesPending,setSitesPending]=useState(false);
  const [sitesError,setSitesError]=useState('');
  const sitesGate=useRef(false);
  const [mode,setMode]=useState<SecurityMode>('plain');
  const [host,setHost]=useState('');
  const [port,setPort]=useState('21');
  const [username,setUsername]=useState('');
  const [password,setPassword]=useState('');
  const [consent,setConsent]=useState(false);
  const [connected,setConnected]=useState(false);
  const [listing,setListing]=useState<Reply|null>(null);
  const [path,setPath]=useState('');
  const [destination,setDestination]=useState('');
  const [local,setLocal]=useState<LocalListing|null>(null);
  const [localPath,setLocalPath]=useState('');
  const [localQuery,setLocalQuery]=useState('');
  const [localSelected,setLocalSelected]=useState<LocalEntry|null>(null);
  const [localPending,setLocalPending]=useState(false);
  const [localError,setLocalError]=useState('');
  const localGate=useRef(false);
  const drag=useRef<{side:'local';row:LocalEntry}|{side:'remote';row:Entry}|null>(null);
  const [queue,setQueue]=useState<TransferPlan[]>([]);
  const queueRef=useRef<TransferPlan[]>([]);
  const [batchRunning,setBatchRunning]=useState(false);
  const batchGate=useRef(false);
  const batchStop=useRef(false);
  const [batchStatus,setBatchStatus]=useState('');
  const [transferId,setTransferId]=useState<string|null>(null);
  const [progress,setProgress]=useState<TransferProgress|null>(null);
  const [progressError,setProgressError]=useState('');
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [notice,setNotice]=useState('');
  const [query,setQuery]=useState('');
  const running=useRef(false);
  const cancelRequested=useRef(false);
  const activeOperation=useRef<string|null>(null);
  const cancellingOperation=useRef<string|null>(null);
  const portValid=/^\d+$/.test(port)&&Number(port)>=1&&Number(port)<=65535;
  const blocked=pending||localPending||sitesPending||batchRunning;
  const remoteNavBlocked=blocked||queue.length>0;
  const mutationReady=!!listing?.directory?.startsWith('/')&&!listing.limited&&listing.rawListing==null&&!remoteNavBlocked;
  const fullRemote=(directory:string,name:string)=>directory.replace(/\/+$/,'')+'/'+name;
  const validLeaf=(name:string)=>!!name&&new TextEncoder().encode(name).length<=255&&!/^[ -]| $|[\\/\x00-\x1f\x7f]/.test(name)&&name!=='.'&&name!=='..';
  function prepareMutation(operation:MutationDraft['operation']){
    if(!mutationReady||!listing?.directory||(operation!=='mkdir'&&!remoteSelected))return;
    setMutation({operation,source:remoteSelected?.name??'',name:operation==='mkdir'?'':remoteSelected?.name??'',confirmation:'',directory:listing.directory});
  }
  async function executeMutation(){
    const m=mutation;
    if(!m||!mutationReady||m.directory!==listing?.directory||!validLeaf(m.name))return;
    if(m.operation!=='mkdir'&&m.confirmation!==fullRemote(m.directory,m.name))return;
    if(m.operation==='rename'&&m.source.toLowerCase()===m.name.toLowerCase())return;
    const request:Mutation=m.operation==='mkdir'?{operation:'mkdir',name:m.name}:m.operation==='rename'?{operation:'rename',source:m.source,destination:m.name,confirmation:m.confirmation}:{operation:'delete',name:m.name,confirmation:m.confirmation};
    setMutation(null);await run(()=>({action:'mutate',expectedDirectory:m.directory,mutation:request}));
  }
  const metrics=progress?transferMetrics(progress):null;
  function replaceQueue(value:TransferPlan[]){queueRef.current=value;setQueue(value);}
  function plan(direction:'upload'|'download'):TransferPlan|null{
    const expectedDirectory=listing?.directory;
    if(!expectedDirectory||!connected)return null;
    const transferId=crypto.randomUUID();
    if(direction==='upload'&&uploadable(localSelected))return {action:'upload_local',source:localSelected.path,expectedSize:localSelected.size,expectedModified:localSelected.modified,expectedDirectory,transferId};
    if(direction==='download'&&path&&destination)return {action:'download',path,destination,expectedDirectory,transferId};
    return null;
  }
  function queueSelected(direction:'upload'|'download'){
    if(blocked||batchGate.current)return;
    const item=plan(direction);
    if(!item)return;
    const next=enqueueTransfer(queueRef.current,item);
    if(!next){setBatchStatus(tr('Очередь заполнена, каталог отличается или файл уже добавлен.','Queue is full, directory differs or file is already queued.'));return;}
    replaceQueue(next);setBatchStatus('');
  }
  async function startOne(direction:'upload'|'download'){
    if(blocked||batchGate.current||queueRef.current.length)return;
    const item=plan(direction);
    if(item){const ok=await run(()=>item);if(ok)await refreshAfterTransfer(item.action==='download',item.action==='upload_local');}
  }
  const lastTransferClean=useRef(false);
  async function startQueue(){
    if(blocked||running.current||batchGate.current||!connected||!queueRef.current.length)return;
    batchGate.current=true;batchStop.current=false;setBatchRunning(true);setBatchStatus('');
    const count=queueRef.current.length;
    let completed=0,downloaded=false,uploaded=false;
    try{
      while(queueRef.current.length&&!batchStop.current){
        const item=queueRef.current[0];
        const ok=await run(()=>item,true);
        if(!ok)break;
        completed++;
        downloaded||=item.action==='download';uploaded||=item.action==='upload_local';
        replaceQueue(queueRef.current.slice(1));
        if(!lastTransferClean.current)break;
      }
    }finally{
      const skipped=count-completed;
      // Never auto-retry a failed/uncertain item, or carry plans into another session.
      replaceQueue([]);
      batchGate.current=false;setBatchRunning(false);
      setBatchStatus(tr('Очередь: завершено ','Queue: completed ')+completed+'/'+count+(skipped?' · '+tr('Остальные сняты с очереди; проверьте результат прерванной операции.','Remaining items removed; inspect interrupted operation outcome.'):''));
      if(!batchStop.current&&lastTransferClean.current&&completed===count)await refreshAfterTransfer(downloaded,uploaded);
    }
  }
  useEffect(()=>{
    if(!transferId||!pending)return;
    let disposed=false;
    let timer:number|undefined;
    async function poll(){
      try{const value=await invoke<TransferProgress|null>('ftp_transfer_progress');if(!disposed&&value?.id===transferId){setProgress(value);setProgressError('');}}
      catch(e){if(!disposed)setProgressError(errorText(e));}
      finally{if(!disposed)timer=window.setTimeout(()=>void poll(),350);}
    }
    void poll();
    return()=>{disposed=true;if(timer!==undefined)window.clearTimeout(timer);};
  },[transferId,pending]);
  async function refreshAfterTransfer(downloaded:boolean,uploaded:boolean){
    // A listing failure must not turn an acknowledged transfer into a retry.
    if(downloaded&&local?.path)await listLocal(local.path);
    if(uploaded)await run(()=>({action:'list'}),false,true);
  }
  async function listLocal(target?:string){
    if(!ready||localGate.current||running.current||sitesGate.current||batchGate.current)return;
    localGate.current=true;setLocalPending(true);setLocalError('');
    try{
      const dir=target??await invoke<string>('local_home');
      const value=await invoke<LocalListing>('local_list',{path:dir});
      setLocal(value);setLocalPath(value.path);setLocalSelected(null);setLocalQuery('');setDestination('');
    }catch(e){setLocalError(errorText(e));}
    finally{localGate.current=false;setLocalPending(false);}
  }
  function selectRemote(row:Entry){
    if(blocked||row.kind==='other')return;
    setRemoteSelected(row);setMutation(null);
    if(row.kind==='directory'){setPath('');setDestination('');return;}
    setPath(row.name);
    const target=local?downloadPath(local.path,row.name):null;
    setDestination(target??'');
    if(local&&!target)setNotice(tr('Имя файла несовместимо с Windows. Введите безопасное имя назначения.','Filename is incompatible with Windows. Enter a safe destination name.'));
  }
  function selectLocal(row:LocalEntry){if(!blocked)setLocalSelected(row);}
  function dropTo(side:'local'|'remote'){
    const item=drag.current;drag.current=null;
    if(blocked||!connected||!item||item.side===side)return;
    if(item.side==='local'&&uploadable(item.row)){
      setLocalSelected(item.row);
      setNotice(tr('Файл выбран для загрузки. Нажмите «Загрузить →».','File selected for upload. Click Upload →.'));
    }else if(item.side==='remote'&&item.row.kind==='file'){
      selectRemote(item.row);
      setNotice(tr('Файл выбран для скачивания. Проверьте путь и нажмите «← Скачать».','File selected for download. Check the path and click ← Download.'));
    }
  }
  const profile=profiles.find(p=>p.id===profileId);
  const endpointMatches=!!profile&&profile.host===host.trim()&&profile.port===Number(port)&&profile.username===username&&profile.securityMode===mode;
  const selectedProfile=endpointMatches?profile:undefined;
  async function refreshSites(){
    setProfiles(await invoke<FtpProfile[]>('ftp_profiles_list'));
  }
  useEffect(()=>{
    if(!ready)return;
    let disposed=false;
    invoke<FtpProfile[]>('ftp_profiles_list').then(value=>{if(!disposed)setProfiles(value);}).catch(e=>{if(!disposed)setSitesError(errorText(e));});
    return()=>{disposed=true;};
  },[ready]);
  useEffect(()=>{if(!visible){setPassword('');setConsent(false);}},[visible]);
  function chooseSite(id:string){
    const p=profiles.find(v=>v.id===id);
    setProfileId(p?.id??'');setSiteName(p?.name??'');setInitialLocal(p?.localDirectory??'');setInitialRemote(p?.remoteDirectory??'');setHost(p?.host??'');setMode(p?.securityMode??'plain');setPort(String(p?.port??21));setUsername(p?.username??'');setPassword('');setRemember(p?.rememberPassword??false);setPasswordMode('keep');setConsent(false);setDeleteConfirmed(false);setSitesError('');setNotice('');
  }
  function changedEndpoint(){
    setProfileId('');setRemember(false);setPasswordMode('keep');setPassword('');setConsent(false);setDeleteConfirmed(false);
  }
  async function saveSite(){
    if(!ready||connected||running.current||sitesGate.current||!siteName.trim()||!host.trim()||!portValid||!username)return;
    if(selectedProfile?passwordMode==='replace'&&!password:remember&&!password)return;
    sitesGate.current=true;setSitesPending(true);setSitesError('');setNotice('');
    try{
      const saved=selectedProfile
        ?await invoke<FtpProfile>('ftp_profile_update',{request:{id:selectedProfile.id,name:siteName,localDirectory:initialLocal,remoteDirectory:initialRemote,mode:passwordMode,password:passwordMode==='replace'?password:null}})
        :await invoke<FtpProfile>('ftp_profile_create',{request:{name:siteName,localDirectory:initialLocal,remoteDirectory:initialRemote,host:host.trim(),securityMode:mode,port:Number(port),username,rememberPassword:remember,password:remember?password:null}});
      setProfileId(saved.id);setSiteName(saved.name);setInitialLocal(saved.localDirectory);setInitialRemote(saved.remoteDirectory);setHost(saved.host);setMode(saved.securityMode);setPort(String(saved.port));setUsername(saved.username);setRemember(saved.rememberPassword);setPasswordMode('keep');setDeleteConfirmed(false);
      setNotice(tr('Подключение сохранено.','Site saved.'));
    }catch(e){setSitesError(errorText(e));}
    finally{
      setPassword('');
      try{await refreshSites();}catch(e){setSitesError(errorText(e));}
      sitesGate.current=false;setSitesPending(false);
    }
  }
  async function deleteSite(){
    if(!selectedProfile||!deleteConfirmed||connected||running.current||sitesGate.current)return;
    sitesGate.current=true;setSitesPending(true);setSitesError('');setNotice('');
    try{await invoke('ftp_profile_delete',{id:selectedProfile.id});chooseSite('');setNotice(tr('Профиль и сохранённый пароль удалены.','Site and saved password removed.'));}
    catch(e){setSitesError(errorText(e));}
    finally{try{await refreshSites();}catch(e){setSitesError(errorText(e));}sitesGate.current=false;setSitesPending(false);}
  }
  async function run(make:()=>Request|SavedRequest|Promise<Request|SavedRequest>,inBatch=false,preserveNotice=false):Promise<boolean>{
    if(!ready||running.current||sitesGate.current||localGate.current||(batchGate.current&&!inBatch))return false;
    running.current=true;cancelRequested.current=false;activeOperation.current=null;setPending(true);setError('');if(!preserveNotice)setNotice('');
    let sent=false;
    let activeId:string|null=null;
    lastTransferClean.current=false;
    try{
      const request=await make();
      if(cancelRequested.current){setNotice(tr('Операция отменена до передачи данных.','Operation cancelled before transfer.'));return false;}
      if(request.action==='download'||request.action==='upload_local'){activeId=request.transferId;setTransferId(activeId);setProgress(null);setProgressError('');}
      const operationId=crypto.randomUUID();
      sent=true;activeOperation.current=operationId;
      const result=await (request.action==='connect_saved'?invoke<Reply>('ftp_connect_saved',{request:{operationId,id:request.id,authorized:request.authorized,cleartext:request.cleartext,password:request.password}}):invoke<Reply>('ftp_action',{operationId,request})).finally(()=>{
        if(activeOperation.current===operationId)activeOperation.current=null;
      });
      setConnected(result.connected);
      if(request.action==='connect'||request.action==='connect_saved'||request.action==='list'||request.action==='cwd'||request.action==='mutate'){
        setListing(result);setPath('');setDestination('');setQuery('');setRemoteSelected(null);setMutation(null);
        if(request.action==='mutate')setNotice(tr('Операция подтверждена сервером.','Operation acknowledged by server.'));
        if(request.action==='connect'||request.action==='connect_saved'){
          const start=request.action==='connect_saved'?selectedProfile?.localDirectory:initialLocal;
          setLocal(null);setLocalPath(start??'');setLocalSelected(null);setLocalQuery('');setLocalError('');
          if(start){try{const value=await invoke<LocalListing>('local_list',{path:start});setLocal(value);setLocalPath(value.path);}catch(e){setLocalError(errorText(e));}}
        }
      }else if(request.action==='disconnect'){
        setListing(null);setRemoteSelected(null);setMutation(null);setPath('');setLocalSelected(null);setDestination('');setConsent(false);drag.current=null;replaceQueue([]);
      }else if(request.action==='download'){
        setNotice(tr('Файл сохранён без перезаписи. Байт: ','File saved without replacement. Bytes: ')+(result.transferred??0));
      }else{
        setNotice(tr('Загрузка завершена. Байт: ','Upload completed. Bytes: ')+(result.transferred??0)+' · '+(result.uniqueName??tr('Имя назначено сервером; обновите каталог.','Server assigned the name; refresh directory.')));
        setLocalSelected(null);
      }
      return result.connected;
    }catch(e){
      setError(errorText(e));
      if(sent){setConnected(false);setListing(null);setRemoteSelected(null);setMutation(null);setConsent(false);if(!inBatch)replaceQueue([]);}
      return false;
    }finally{
      if(activeId){try{const value=await invoke<TransferProgress|null>('ftp_transfer_progress');if(value?.id===activeId){setProgress(value);setProgressError('');lastTransferClean.current=value.state==='completed'&&!value.cleanupWarning;}}catch(e){setProgressError(errorText(e));}}
      setPassword('');setPending(false);running.current=false;activeOperation.current=null;
    }
  }
  async function cancelActive(id:string){
    if(cancellingOperation.current===id)return;
    cancellingOperation.current=id;
    try{
      // Cancellation can arrive before Rust has registered the operation.
      // Retry only while this exact request is outstanding; never cancel a successor.
      while(activeOperation.current===id){
        const acknowledged=await invoke<boolean>('ftp_cancel',{id});
        if(acknowledged||activeOperation.current!==id)return;
        await new Promise<void>(resolve=>setTimeout(resolve,250));
      }
    }catch(e){if(activeOperation.current===id)setError(errorText(e));}
    finally{if(cancellingOperation.current===id)cancellingOperation.current=null;}
  }
  function cancel(){
    batchStop.current=true;
    cancelRequested.current=true;
    const id=activeOperation.current;
    if(id)void cancelActive(id);
  }
  const localRows=(local?.rows??[]).filter(e=>e.name.toLowerCase().includes(localQuery.toLowerCase())).sort((a,b)=>Number(b.kind==='directory')-Number(a.kind==='directory')||a.name.localeCompare(b.name));
  const rows=listing?.entries.filter(e=>e.name.toLowerCase().includes(query.toLowerCase())).sort((a,b)=>(a.kind==='directory'?0:1)-(b.kind==='directory'?0:1)||a.name.localeCompare(b.name))??[];
  return <section className="panel">
    <h2>FTP Client</h2>
    {mode==='plain'?<p className="error">{tr('Обычный FTP: пароль, команды и файлы передаются без шифрования. Используйте только в доверенной изолированной сети. Для защищённого соединения используйте SSH/SFTP.','Plain FTP sends passwords, commands and files without encryption. Use only on a trusted isolated network. For encrypted connections use SSH/SFTP.')}</p>:<p className="muted">{tr('FTPS шифрует управляющее соединение и файлы. Сертификат проверяется по доверенным публичным центрам и имени сервера. При ошибке TLS подключение прекращается; перехода на FTP нет.','FTPS encrypts control and data channels. Certificates are checked against trusted public roots and server identity. TLS failure closes the connection; no FTP fallback.')}</p>}
    <h3>{tr('Менеджер сайтов','Site Manager')}</h3>
    <div className="form-row"><label>{tr('Сохранённые подключения','Saved sites')}<select value={profileId} disabled={connected||pending||sitesPending} onChange={e=>chooseSite(e.target.value)}><option value="">{tr('Новое подключение','New site')}</option>{profiles.map(p=><option key={p.id} value={p.id}>{p.name} · {p.securityMode==='plain'?'FTP':p.securityMode==='explicit'?'FTPS explicit':'FTPS implicit'} · {p.username}@{p.host}:{p.port}</option>)}</select></label><button disabled={connected||pending||sitesPending} onClick={()=>chooseSite('')}>+ {tr('Новое','New')}</button></div>
    <form onSubmit={e=>{e.preventDefault();if(connected||pending||sitesPending||!host.trim()||!portValid||!username||!consent)return;void run(()=>selectedProfile?{action:'connect_saved',id:selectedProfile.id,authorized:consent,cleartext:mode==='plain'&&consent,password:password||(!selectedProfile.rememberPassword?'':null)}:{action:'connect',initialRemote:initialRemote||null,mode,host:host.trim(),port:Number(port),username,password,authorized:consent,cleartext:mode==='plain'&&consent});}}>
      <div className="form-row">
        <label>{tr('Протокол','Protocol')}<select value={mode} disabled={blocked||connected} onChange={e=>{const next=e.target.value as SecurityMode;setMode(next);setPort(next==='implicit'?'990':'21');changedEndpoint();}}><option value="plain">FTP</option><option value="explicit">FTPS · Explicit TLS</option><option value="implicit">FTPS · Implicit TLS</option></select></label>
        <label>{tr('IP или имя сервера','Server IP or hostname')}<input value={host} maxLength={253} disabled={pending||connected||sitesPending} onChange={e=>{setHost(e.target.value);changedEndpoint();}} placeholder="192.0.2.10"/></label>
        <label>{tr('Порт','Port')}<input value={port} maxLength={5} inputMode="numeric" disabled={pending||connected||sitesPending} onChange={e=>{setPort(e.target.value);changedEndpoint();}}/></label>
        <label>{tr('Пользователь','Username')}<input value={username} maxLength={256} autoComplete="off" disabled={pending||connected||sitesPending} onChange={e=>{setUsername(e.target.value);changedEndpoint();}}/></label>
        <label>{tr('Пароль','Password')}<input type="password" value={password} maxLength={1024} autoComplete="new-password" placeholder={selectedProfile?.rememberPassword?tr('Сохранённый пароль','Saved password'):''} disabled={pending||connected||sitesPending} onChange={e=>setPassword(e.target.value)}/></label>
      </div>
      <div className="transfer-plan"><label>{tr('Название подключения','Site name')}<input value={siteName} maxLength={128} disabled={connected||pending||sitesPending} onChange={e=>setSiteName(e.target.value)} placeholder={tr('Например: FTP лаборатории','For example: Laboratory FTP')}/></label>
      {selectedProfile?<label>{tr('Сохранённый пароль','Saved password')}<select value={passwordMode} disabled={connected||pending||sitesPending} onChange={e=>setPasswordMode(e.target.value as PasswordMode)}><option value="keep">{tr('Оставить как есть','Keep unchanged')}</option><option value="replace">{tr('Сохранить введённый пароль','Save entered password')}</option><option value="remove">{tr('Удалить сохранённый пароль','Remove saved password')}</option></select></label>:<label className="check"><input type="checkbox" checked={remember} disabled={connected||pending||sitesPending} onChange={e=>setRemember(e.target.checked)}/>{tr('Сохранить пароль в диспетчере учётных данных Windows','Save password in Windows Credential Manager')}</label>}
      <div className="form-row"><label>{tr('Начальный локальный каталог','Initial local directory')}<input title={tr('Абсолютный путь Windows; пусто — выбрать вручную','Absolute Windows path; blank means choose manually')} value={initialLocal} maxLength={4096} disabled={connected||blocked} onChange={e=>setInitialLocal(e.target.value)} placeholder="C:\\Lab"/></label><label>{tr('Начальный каталог FTP','Initial FTP directory')}<input title={tr('Абсолютный путь на сервере; пусто — каталог входа','Absolute server path; blank means login directory')} value={initialRemote} maxLength={2048} disabled={connected||blocked} onChange={e=>setInitialRemote(e.target.value)} placeholder="/incoming"/></label></div>
      <p className="muted">{tr('Для сохранённого сайта используются сохранённые начальные каталоги; сохраните изменения перед входом.','Saved sites use their stored initial directories; save changes before connecting.')}</p>
      <p className="muted">{tr('Настройки сохраняются локально. Сохранение профиля не подключается к серверу. Изменение адреса, порта, протокола или пользователя создаёт новый профиль.','Settings are stored locally. Saving does not connect to the server. Changing host, port, protocol or username creates a new profile.')}</p>
      <div className="actions"><button type="button" disabled={!ready||connected||pending||sitesPending||!siteName.trim()||!host.trim()||!portValid||!username||(selectedProfile?passwordMode==='replace'&&!password:remember&&!password)} onClick={()=>void saveSite()}>{tr('Сохранить подключение','Save site')}</button>{selectedProfile&&<button type="button" disabled={connected||pending||sitesPending||!deleteConfirmed} onClick={()=>void deleteSite()}>{tr('Удалить профиль','Delete site')}</button>}</div>
      {selectedProfile&&<label className="check"><input type="checkbox" checked={deleteConfirmed} disabled={connected||pending||sitesPending} onChange={e=>setDeleteConfirmed(e.target.checked)}/>{tr('Подтверждаю удаление выбранного профиля и его пароля','Confirm deleting selected profile and its password')}</label>}
      {sitesError&&<p className="error" role="alert">{sitesError}</p>}</div>
      <label className="check"><input type="checkbox" checked={consent} disabled={pending||connected||sitesPending} onChange={e=>setConsent(e.target.checked)}/>{mode==='plain'?tr('Сервер разрешён для работы, понимаю риск незашифрованного FTP','I am authorized to access this server and accept unencrypted FTP risk'):tr('Подтверждаю право подключения к указанному серверу FTPS','I am authorized to connect to this FTPS server')}</label>
      <div className="actions">
        <button className="primary" disabled={!ready||pending||sitesPending||connected||!host.trim()||!portValid||!username||!consent}>{tr('Подключиться','Connect')}</button>
        <button type="button" disabled={!connected||blocked} onClick={()=>void run(()=>({action:'disconnect'}))}>{tr('Отключиться','Disconnect')}</button>
        <button type="button" disabled={!pending&&!batchRunning} onClick={cancel}>{tr('Отменить операцию','Cancel operation')}</button>
      </div>
    </form>
    <p role="status">{pending?tr('Операция выполняется…','Working…'):connected?(mode==='plain'?tr('FTP подключён · пассивный режим','FTP connected · passive mode'):tr('FTPS подключён · TLS','FTPS connected · TLS')):tr('Нет подключения','Disconnected')}</p>
    {error&&<p className="error" role="alert">{error} {tr('При ошибке соединение закрывается; проверьте результат передачи перед повтором.','Errors close the session; verify transfer outcome before retrying.')}</p>}
    {notice&&<p role="status">{notice}</p>}
    {batchStatus&&<p role="status">{batchStatus}</p>}
    {progress&&metrics&&<div className="transfer-plan"><h3>{tr('Ход передачи','Transfer progress')} · {progress.state}</h3><progress max={100} value={metrics.percent??undefined}/><p>{fileSize(progress.bytes)} / {progress.total===null?tr('размер неизвестен','size unknown'):fileSize(progress.total)}{metrics.percent!==null?' · '+metrics.percent.toFixed(1)+'%':''} · {tr('Средняя скорость','Average speed')}: {fileSize(Math.round(metrics.speed))}/s · {tr('Осталось (оценка)','ETA (estimate)')}: {metrics.eta===null?'—':metrics.eta+' s'}</p>{progress.state==='running'&&metrics.percent===100&&<p className="muted">{tr('Ожидание подтверждения и публикации файла…','Waiting for confirmation and file publication…')}</p>}{progress.cleanupWarning&&<p className="error">{tr('Очистка временного файла не подтверждена. Проверьте каталог назначения.','Temporary file cleanup not confirmed. Inspect the destination directory.')}</p>}</div>}
    {progressError&&<p className="error" role="alert">{progressError}</p>}
    {connected&&<section className="file-manager">
      <p className="muted">{tr('Выберите файл и каталог назначения. Перетащите файл между панелями для выбора направления или используйте кнопки передачи. Передача начнётся только после нажатия кнопки.','Select a file and destination directory. Drag between panes to choose a direction or use the transfer buttons. Transfer starts only when you click a button.')}</p>
      <div className="file-panes">
        <section className="file-pane" onDragOver={e=>{if(drag.current?.side==='remote'&&!blocked){e.preventDefault();e.dataTransfer.dropEffect='copy';}}} onDrop={e=>{e.preventDefault();dropTo('local');}}>
          <h3>Windows</h3>
          <form className="file-location" onSubmit={e=>{e.preventDefault();void listLocal(localPath);}}>
            <input aria-label={tr('Локальный каталог','Local directory')} value={localPath} maxLength={4096} disabled={blocked} onChange={e=>setLocalPath(e.target.value)}/>
            <button disabled={blocked||!localPath}>{tr('Открыть','Open')}</button>
            <button type="button" disabled={blocked} onClick={()=>void listLocal()}>{tr('Домой','Home')}</button>
          </form>
          <div className="actions"><button disabled={blocked||!local?.parent} onClick={()=>void listLocal(local?.parent??undefined)}>↑ {tr('Вверх','Up')}</button><button disabled={blocked||!local} onClick={()=>void listLocal(local?.path)}>{tr('Обновить','Refresh')}</button></div>
          <p className="muted">{local?local.path+' · '+local.rows.length+(local.truncated?' · '+tr('Достигнут лимит','Limit reached'):'')+(local.skipped?' · '+tr('Пропущено: ','Skipped: ')+local.skipped:''):tr('Откройте локальный каталог или нажмите «Домой».','Open a local directory or click Home.')}</p>
          {localError&&<p className="error" role="alert">{localError}</p>}
          <label>{tr('Поиск в каталоге','Filter directory')}<input value={localQuery} maxLength={128} onChange={e=>setLocalQuery(e.target.value)}/></label>
          <div className="file-table table-scroll"><table><thead><tr><th>{tr('Имя','Name')}</th><th>{tr('Тип','Type')}</th><th>{tr('Размер','Size')}</th></tr></thead><tbody>{localRows.map(row=><tr key={row.path} className={localSelected?.path===row.path?'file-selected':''} draggable={!blocked&&uploadable(row)} onDragStart={e=>{if(blocked||!uploadable(row)){e.preventDefault();return;}drag.current={side:'local',row};e.dataTransfer.effectAllowed='copy';e.dataTransfer.setData('application/x-netstudio-ftp','local');}} onDragEnd={()=>{drag.current=null;}}><td><button className="remote-file" disabled={blocked||!['file','directory'].includes(row.kind)} onClick={()=>row.kind==='directory'?void listLocal(row.path):selectLocal(row)}>{row.kind==='directory'?'▱ ':row.kind==='file'?'· ':'↗ '}{row.name}</button></td><td>{row.kind==='directory'?tr('Папка','Folder'):row.kind==='file'?tr('Файл','File'):row.kind}</td><td>{fileSize(row.size)}</td></tr>)}</tbody></table></div>
        </section>
        <section className="file-pane" onDragOver={e=>{if(drag.current?.side==='local'&&!blocked){e.preventDefault();e.dataTransfer.dropEffect='copy';}}} onDrop={e=>{e.preventDefault();dropTo('remote');}}>
          <h3>{mode==='plain'?'FTP':'FTPS'} · {host}:{port}</h3>
          <p className="mono">{listing?.directory??tr('Путь не определён','Path unavailable')}</p>
          <div className="actions"><button disabled={remoteNavBlocked} onClick={()=>void run(()=>({action:'cwd',path:'..'}))}>↑ {tr('Вверх','Up')}</button><button disabled={blocked} onClick={()=>void run(()=>({action:'list'}))}>{tr('Обновить','Refresh')}</button></div>
          <label>{tr('Поиск в каталоге','Filter directory')}<input value={query} maxLength={128} onChange={e=>setQuery(e.target.value)}/></label>
          {listing?.limited&&<p className="muted">{tr('Список ограничен или содержит неподдерживаемые имена.','Listing is limited or contains unsupported names.')}</p>}
          {listing?.rawListing!=null?<><p className="muted">{tr('Сервер не поддерживает MLSD. Показан исходный LIST; введите путь вручную.','Server does not support MLSD. Raw LIST is shown; enter path manually.')}</p><pre style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere',maxHeight:'24rem',overflow:'auto'}}>{listing.rawListing}</pre></>:<div className="file-table table-scroll"><table><thead><tr><th>{tr('Имя','Name')}</th><th>{tr('Тип','Type')}</th><th>{tr('Размер','Size')}</th></tr></thead><tbody>{rows.map((row,i)=><tr key={i} className={remoteSelected?.name===row.name?'file-selected':''} draggable={!blocked&&row.kind==='file'} onDragStart={e=>{if(blocked||row.kind!=='file'){e.preventDefault();return;}drag.current={side:'remote',row};e.dataTransfer.effectAllowed='copy';e.dataTransfer.setData('application/x-netstudio-ftp','remote');}} onDragEnd={()=>{drag.current=null;}}><td><button className="remote-file" disabled={blocked||row.kind==='other'} title={row.kind==='directory'?tr('Выбрать каталог; двойной щелчок открывает','Select directory; double-click to open'):tr('Выбрать файл','Select file')} onClick={()=>selectRemote(row)} onDoubleClick={()=>{if(row.kind==='directory'&&!remoteNavBlocked)void run(()=>({action:'cwd',path:row.name}));}} onKeyDown={e=>{if(e.key==='Enter'&&row.kind==='directory'&&!remoteNavBlocked){e.preventDefault();void run(()=>({action:'cwd',path:row.name}));}}}>{row.kind==='directory'?'▱ ':'· '}{row.name}</button></td><td>{row.kind==='directory'?tr('Папка','Folder'):row.kind==='file'?tr('Файл','File'):tr('Другое','Other')}</td><td>{fileSize(row.size)}</td></tr>)}</tbody></table></div>}
          {remoteSelected?.kind==='directory'&&<button title={tr('Открыть выбранную папку','Open selected folder')} disabled={remoteNavBlocked} onClick={()=>void run(()=>({action:'cwd',path:remoteSelected.name}))}>{tr('Открыть выбранную папку','Open selected folder')}</button>}
          <div className="actions file-mutation-actions"><button title={tr('Создать один новый каталог в текущей папке','Create one folder in the current directory')} disabled={!mutationReady} onClick={()=>prepareMutation('mkdir')}>{tr('Новая папка','New folder')}</button><button title={tr('Переименовать выбранный файл или каталог','Rename selected file or directory')} disabled={!mutationReady||!remoteSelected} onClick={()=>prepareMutation('rename')}>{tr('Переименовать','Rename')}</button><button title={tr('Удалить один файл или пустой каталог','Delete one file or empty directory')} disabled={!mutationReady||!remoteSelected} onClick={()=>prepareMutation('delete')}>{tr('Удалить','Delete')}</button></div>
          {!mutationReady&&!blocked&&<p className="muted">{tr('Для изменений требуется полный MLSD, абсолютный PWD и пустая очередь.','Mutations require complete MLSD, absolute PWD and an empty queue.')}</p>}
          {mutation&&<div className="transfer-plan"><h4>{mutation.operation==='mkdir'?tr('Новая папка','New folder'):mutation.operation==='rename'?tr('Переименование','Rename'):tr('Удаление','Delete')}</h4><p className="mono">{mutation.directory}</p>{mutation.operation!=='mkdir'&&<p>{mutation.source}</p>}{mutation.operation!=='delete'&&<label>{tr('Новое имя','New name')}<input value={mutation.name} maxLength={255} disabled={blocked} onChange={e=>setMutation({...mutation,name:e.target.value,confirmation:''})}/></label>}{mutation.operation!=='mkdir'&&<><p className="error">{mutation.operation==='rename'?tr('FTP не гарантирует атомарную защиту от перезаписи при переименовании. Если другой клиент создаст такое имя после проверки, сервер может заменить объект.','FTP cannot guarantee atomic no-replace rename. If another client creates the name after the check, the server may replace it.'):tr('Удаление окончательное. Для каталога используется RMD без обхода содержимого.','Deletion is permanent. For a directory, RMD is used without traversing contents.')}</p><label>{tr('Для подтверждения введите точно: ','To confirm, type exactly: ')}{fullRemote(mutation.directory,mutation.name)}<input value={mutation.confirmation} maxLength={2304} disabled={blocked} onChange={e=>setMutation({...mutation,confirmation:e.target.value})}/></label></>}
          <div className="actions"><button className="primary" disabled={!mutationReady||!validLeaf(mutation.name)||(mutation.operation!=='mkdir'&&mutation.confirmation!==fullRemote(mutation.directory,mutation.name))||(mutation.operation==='rename'&&mutation.source.toLowerCase()===mutation.name.toLowerCase())} onClick={()=>void executeMutation()}>{tr('Выполнить','Execute')}</button><button onClick={()=>setMutation(null)} disabled={blocked}>{tr('Отмена','Cancel')}</button></div></div>}
          <div className="form-row"><label>{tr('Удалённый путь','Remote path')}<input value={path} maxLength={2048} disabled={blocked} onChange={e=>{setPath(e.target.value);setDestination('');}}/></label><button disabled={!path||remoteNavBlocked} onClick={()=>void run(()=>({action:'cwd',path}))}>{tr('Открыть каталог','Open directory')}</button></div>
        </section>
      </div>
      <div className="transfer-plan">
        <h3>{tr('Передача файлов','File transfer')}</h3>
        <p className="mono">{tr('Windows — источник','Windows — source')}: {localSelected?.path??'—'}</p>
        <p className="mono">{tr('FTP — источник','FTP — source')}: {path||'—'}</p>
        <label>{tr('Полный локальный путь назначения','Full local destination path')}<input value={destination} maxLength={4096} disabled={blocked} onChange={e=>setDestination(e.target.value)}/></label>
        <p className="muted">{tr('До 1 ГиБ на файл. Скачивание не перезаписывает файлы Windows. Загрузка STOU создаёт уникальное имя на сервере. Ссылки и папки не передаются.','Up to 1 GiB per file. Downloads never replace Windows files. STOU uploads create a unique server name. Links and folders are not transferred.')}</p>
        <div className="actions"><button className="primary" disabled={blocked||queue.length>0||!uploadable(localSelected)||!listing?.directory} onClick={()=>void startOne('upload')}>{tr('Загрузить →','Upload →')}</button><button className="primary" disabled={blocked||queue.length>0||!path||!destination||!listing?.directory} onClick={()=>void startOne('download')}>{tr('← Скачать','← Download')}</button><button disabled={blocked||queue.length>=MAX_FTP_QUEUE||!uploadable(localSelected)||!listing?.directory} onClick={()=>queueSelected('upload')}>{tr('+ Загрузка в очередь','+ Queue upload')}</button><button disabled={blocked||queue.length>=MAX_FTP_QUEUE||!path||!destination||!listing?.directory} onClick={()=>queueSelected('download')}>{tr('+ Скачивание в очередь','+ Queue download')}</button></div>
        {!listing?.directory&&<p className="error">{tr('Сервер не сообщил текущий каталог PWD; передача заблокирована.','Server did not report current PWD; transfers are blocked.')}</p>}
      </div>
      <div className="transfer-plan"><h3>{tr('Очередь передачи','Transfer queue')} · {queue.length}/{MAX_FTP_QUEUE}</h3><p className="muted">{tr('Очередь привязана к текущему каталогу FTP. Запуск явный, по одному файлу. При ошибке или отмене дальнейшие операции не выполняются.','Queue is bound to the current FTP directory. Explicit start, one file at a time. Error or cancellation stops the remaining operations.')}</p>
      <div className="table-scroll"><table><thead><tr><th>{tr('Операция','Operation')}</th><th>{tr('Источник','Source')}</th><th>{tr('Назначение','Destination')}</th><th/></tr></thead><tbody>{queue.map((item,i)=><tr key={item.transferId}><td>{batchRunning&&i===0?tr('В работе','Active'):item.action==='download'?'← RETR':'STOU →'}</td><td>{item.action==='download'?item.path:item.source}</td><td>{item.action==='download'?item.destination:item.expectedDirectory}</td><td><button disabled={blocked} onClick={()=>replaceQueue(queueRef.current.filter(p=>p.transferId!==item.transferId))}>{tr('Убрать','Remove')}</button></td></tr>)}</tbody></table></div>
      <div className="actions"><button className="primary" disabled={blocked||!queue.length} onClick={()=>void startQueue()}>{tr('Запустить очередь','Start queue')}</button><button disabled={blocked||!queue.length} onClick={()=>replaceQueue([])}>{tr('Очистить','Clear')}</button><button disabled={!batchRunning} onClick={cancel}>{tr('Остановить очередь','Stop queue')}</button></div>
      </div>
    </section>}
  </section>;
}
