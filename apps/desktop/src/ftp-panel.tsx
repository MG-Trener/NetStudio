import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {downloadPath,uploadable,fileSize,type LocalEntry,type LocalListing} from './ftp-files';

type Entry={name:string;kind:'file'|'directory'|'other';size:number|null};
type Reply={state:string;connected:boolean;directory:string|null;entries:Entry[];rawListing:string|null;limited:boolean;transferred:number|null;uniqueName:string|null};
type Request={action:'connect';host:string;port:number;username:string;password:string;authorized:boolean;cleartext:boolean}|{action:'list'|'disconnect'}|{action:'cwd';path:string}|{action:'download';path:string;destination:string}|{action:'upload_local';source:string;expectedSize:number;expectedModified:number};
type FtpProfile={id:string;name:string;host:string;port:number;username:string;rememberPassword:boolean};
type PasswordMode='keep'|'replace'|'remove';
type SavedRequest={action:'connect_saved';id:string;authorized:boolean;cleartext:boolean;password:string|null};
type Props={visible:boolean;ready:boolean;tr:(ru:string,en:string)=>string};
export function FtpPanel({visible,ready,tr}:Props){
  const [profiles,setProfiles]=useState<FtpProfile[]>([]);
  const [profileId,setProfileId]=useState('');
  const [siteName,setSiteName]=useState('');
  const [remember,setRemember]=useState(false);
  const [passwordMode,setPasswordMode]=useState<PasswordMode>('keep');
  const [deleteConfirmed,setDeleteConfirmed]=useState(false);
  const [sitesPending,setSitesPending]=useState(false);
  const [sitesError,setSitesError]=useState('');
  const sitesGate=useRef(false);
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
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [notice,setNotice]=useState('');
  const [query,setQuery]=useState('');
  const running=useRef(false);
  const cancelRequested=useRef(false);
  const sentToBackend=useRef(false);
  const portValid=/^\d+$/.test(port)&&Number(port)>=1&&Number(port)<=65535;
  const blocked=pending||localPending||sitesPending;
  async function listLocal(target?:string){
    if(!ready||localGate.current||running.current||sitesGate.current)return;
    localGate.current=true;setLocalPending(true);setLocalError('');
    try{
      const dir=target??await invoke<string>('local_home');
      const value=await invoke<LocalListing>('local_list',{path:dir});
      setLocal(value);setLocalPath(value.path);setLocalSelected(null);setLocalQuery('');setDestination('');
    }catch(e){setLocalError(errorText(e));}
    finally{localGate.current=false;setLocalPending(false);}
  }
  function selectRemote(row:Entry){
    if(blocked||row.kind!=='file')return;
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
  const endpointMatches=!!profile&&profile.host===host.trim()&&profile.port===Number(port)&&profile.username===username;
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
    setProfileId(p?.id??'');setSiteName(p?.name??'');setHost(p?.host??'');setPort(String(p?.port??21));setUsername(p?.username??'');setPassword('');setRemember(p?.rememberPassword??false);setPasswordMode('keep');setConsent(false);setDeleteConfirmed(false);setSitesError('');setNotice('');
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
        ?await invoke<FtpProfile>('ftp_profile_update',{id:selectedProfile.id,name:siteName,mode:passwordMode,password:passwordMode==='replace'?password:null})
        :await invoke<FtpProfile>('ftp_profile_create',{request:{name:siteName,host:host.trim(),port:Number(port),username,rememberPassword:remember,password:remember?password:null}});
      setProfileId(saved.id);setSiteName(saved.name);setHost(saved.host);setPort(String(saved.port));setUsername(saved.username);setRemember(saved.rememberPassword);setPasswordMode('keep');setDeleteConfirmed(false);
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
  async function run(make:()=>Request|SavedRequest|Promise<Request|SavedRequest>){
    if(!ready||running.current||sitesGate.current||localGate.current)return;
    running.current=true;cancelRequested.current=false;sentToBackend.current=false;setPending(true);setError('');setNotice('');
    let sent=false;
    try{
      const request=await make();
      if(cancelRequested.current){setNotice(tr('Операция отменена до передачи данных.','Operation cancelled before transfer.'));return;}
      sent=true;sentToBackend.current=true;
      const result=request.action==='connect_saved'?await invoke<Reply>('ftp_connect_saved',{id:request.id,authorized:request.authorized,cleartext:request.cleartext,password:request.password}):await invoke<Reply>('ftp_action',{request});
      setConnected(result.connected);
      if(request.action==='connect'||request.action==='connect_saved'||request.action==='list'||request.action==='cwd'){
        setListing(result);setPath('');setDestination('');setQuery('');
      }else if(request.action==='disconnect'){
        setListing(null);setPath('');setLocalSelected(null);setDestination('');setConsent(false);drag.current=null;
      }else if(request.action==='download'){
        setNotice(tr('Файл сохранён без перезаписи. Байт: ','File saved without replacement. Bytes: ')+(result.transferred??0));
      }else{
        setNotice(tr('Загрузка завершена. Байт: ','Upload completed. Bytes: ')+(result.transferred??0)+' · '+(result.uniqueName??tr('Имя назначено сервером; обновите каталог.','Server assigned the name; refresh directory.')));
        setLocalSelected(null);
      }
    }catch(e){
      setError(errorText(e));
      if(sent){setConnected(false);setListing(null);setConsent(false);}
    }finally{
      setPassword('');setPending(false);running.current=false;sentToBackend.current=false;
    }
  }
  function cancel(){
    cancelRequested.current=true;
    if(sentToBackend.current)void invoke('ftp_cancel').catch(e=>setError(errorText(e)));
  }
  const localRows=(local?.rows??[]).filter(e=>e.name.toLowerCase().includes(localQuery.toLowerCase())).sort((a,b)=>Number(b.kind==='directory')-Number(a.kind==='directory')||a.name.localeCompare(b.name));
  const rows=listing?.entries.filter(e=>e.name.toLowerCase().includes(query.toLowerCase())).sort((a,b)=>(a.kind==='directory'?0:1)-(b.kind==='directory'?0:1)||a.name.localeCompare(b.name))??[];
  return <section className="panel">
    <h2>FTP Client</h2>
    <p className="error">{tr('Обычный FTP: пароль, команды и файлы передаются без шифрования. Используйте только в доверенной изолированной сети. Для защищённого соединения используйте SSH/SFTP.','Plain FTP sends passwords, commands and files without encryption. Use only on a trusted isolated network. For encrypted connections use SSH/SFTP.')}</p>
    <h3>{tr('Менеджер сайтов','Site Manager')}</h3>
    <div className="form-row"><label>{tr('Сохранённые подключения','Saved sites')}<select value={profileId} disabled={connected||pending||sitesPending} onChange={e=>chooseSite(e.target.value)}><option value="">{tr('Новое подключение','New site')}</option>{profiles.map(p=><option key={p.id} value={p.id}>{p.name} · {p.username}@{p.host}:{p.port}</option>)}</select></label><button disabled={connected||pending||sitesPending} onClick={()=>chooseSite('')}>+ {tr('Новое','New')}</button></div>
    <form onSubmit={e=>{e.preventDefault();if(connected||pending||sitesPending||!host.trim()||!portValid||!username||!consent)return;void run(()=>selectedProfile?{action:'connect_saved',id:selectedProfile.id,authorized:consent,cleartext:consent,password:password||(!selectedProfile.rememberPassword?'':null)}:{action:'connect',host:host.trim(),port:Number(port),username,password,authorized:consent,cleartext:consent});}}>
      <div className="form-row">
        <label>{tr('IP сервера','Server IP')}<input value={host} maxLength={64} disabled={pending||connected||sitesPending} onChange={e=>{setHost(e.target.value);changedEndpoint();}} placeholder="192.0.2.10"/></label>
        <label>{tr('Порт','Port')}<input value={port} maxLength={5} inputMode="numeric" disabled={pending||connected||sitesPending} onChange={e=>{setPort(e.target.value);changedEndpoint();}}/></label>
        <label>{tr('Пользователь','Username')}<input value={username} maxLength={256} autoComplete="off" disabled={pending||connected||sitesPending} onChange={e=>{setUsername(e.target.value);changedEndpoint();}}/></label>
        <label>{tr('Пароль','Password')}<input type="password" value={password} maxLength={1024} autoComplete="new-password" placeholder={selectedProfile?.rememberPassword?tr('Сохранённый пароль','Saved password'):''} disabled={pending||connected||sitesPending} onChange={e=>setPassword(e.target.value)}/></label>
      </div>
      <div className="transfer-plan"><label>{tr('Название подключения','Site name')}<input value={siteName} maxLength={128} disabled={connected||pending||sitesPending} onChange={e=>setSiteName(e.target.value)} placeholder={tr('Например: FTP лаборатории','For example: Laboratory FTP')}/></label>
      {selectedProfile?<label>{tr('Сохранённый пароль','Saved password')}<select value={passwordMode} disabled={connected||pending||sitesPending} onChange={e=>setPasswordMode(e.target.value as PasswordMode)}><option value="keep">{tr('Оставить как есть','Keep unchanged')}</option><option value="replace">{tr('Сохранить введённый пароль','Save entered password')}</option><option value="remove">{tr('Удалить сохранённый пароль','Remove saved password')}</option></select></label>:<label className="check"><input type="checkbox" checked={remember} disabled={connected||pending||sitesPending} onChange={e=>setRemember(e.target.checked)}/>{tr('Сохранить пароль в диспетчере учётных данных Windows','Save password in Windows Credential Manager')}</label>}
      <p className="muted">{tr('Настройки сохраняются локально. Сохранение профиля не подключается к серверу. Изменение IP, порта или пользователя создаёт новый профиль.','Settings are stored locally. Saving does not connect to the server. Changing IP, port or username creates a new profile.')}</p>
      <div className="actions"><button type="button" disabled={!ready||connected||pending||sitesPending||!siteName.trim()||!host.trim()||!portValid||!username||(selectedProfile?passwordMode==='replace'&&!password:remember&&!password)} onClick={()=>void saveSite()}>{tr('Сохранить подключение','Save site')}</button>{selectedProfile&&<button type="button" disabled={connected||pending||sitesPending||!deleteConfirmed} onClick={()=>void deleteSite()}>{tr('Удалить профиль','Delete site')}</button>}</div>
      {selectedProfile&&<label className="check"><input type="checkbox" checked={deleteConfirmed} disabled={connected||pending||sitesPending} onChange={e=>setDeleteConfirmed(e.target.checked)}/>{tr('Подтверждаю удаление выбранного профиля и его пароля','Confirm deleting selected profile and its password')}</label>}
      {sitesError&&<p className="error" role="alert">{sitesError}</p>}</div>
      <label className="check"><input type="checkbox" checked={consent} disabled={pending||connected||sitesPending} onChange={e=>setConsent(e.target.checked)}/>{tr('Сервер разрешён для работы, понимаю риск незашифрованного FTP','I am authorized to access this server and accept unencrypted FTP risk')}</label>
      <div className="actions">
        <button className="primary" disabled={!ready||pending||sitesPending||connected||!host.trim()||!portValid||!username||!consent}>{tr('Подключиться','Connect')}</button>
        <button type="button" disabled={!connected||pending} onClick={()=>void run(()=>({action:'disconnect'}))}>{tr('Отключиться','Disconnect')}</button>
        <button type="button" disabled={!pending} onClick={cancel}>{tr('Отменить операцию','Cancel operation')}</button>
      </div>
    </form>
    <p role="status">{pending?tr('Операция выполняется…','Working…'):connected?tr('FTP подключён · пассивный режим','FTP connected · passive mode'):tr('Нет подключения','Disconnected')}</p>
    {error&&<p className="error" role="alert">{error} {tr('При ошибке соединение закрывается; проверьте результат передачи перед повтором.','Errors close the session; verify transfer outcome before retrying.')}</p>}
    {notice&&<p role="status">{notice}</p>}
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
          <h3>FTP · {host}:{port}</h3>
          <p className="mono">{listing?.directory??tr('Путь не определён','Path unavailable')}</p>
          <div className="actions"><button disabled={blocked} onClick={()=>void run(()=>({action:'cwd',path:'..'}))}>↑ {tr('Вверх','Up')}</button><button disabled={blocked} onClick={()=>void run(()=>({action:'list'}))}>{tr('Обновить','Refresh')}</button></div>
          <label>{tr('Поиск в каталоге','Filter directory')}<input value={query} maxLength={128} onChange={e=>setQuery(e.target.value)}/></label>
          {listing?.limited&&<p className="muted">{tr('Список ограничен или содержит неподдерживаемые имена.','Listing is limited or contains unsupported names.')}</p>}
          {listing?.rawListing!=null?<><p className="muted">{tr('Сервер не поддерживает MLSD. Показан исходный LIST; введите путь вручную.','Server does not support MLSD. Raw LIST is shown; enter path manually.')}</p><pre style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere',maxHeight:'24rem',overflow:'auto'}}>{listing.rawListing}</pre></>:<div className="file-table table-scroll"><table><thead><tr><th>{tr('Имя','Name')}</th><th>{tr('Тип','Type')}</th><th>{tr('Размер','Size')}</th></tr></thead><tbody>{rows.map((row,i)=><tr key={i} className={path===row.name?'file-selected':''} draggable={!blocked&&row.kind==='file'} onDragStart={e=>{if(blocked||row.kind!=='file'){e.preventDefault();return;}drag.current={side:'remote',row};e.dataTransfer.effectAllowed='copy';e.dataTransfer.setData('application/x-netstudio-ftp','remote');}} onDragEnd={()=>{drag.current=null;}}><td><button className="remote-file" disabled={blocked||row.kind==='other'} onClick={()=>row.kind==='directory'?void run(()=>({action:'cwd',path:row.name})):selectRemote(row)}>{row.kind==='directory'?'▱ ':'· '}{row.name}</button></td><td>{row.kind==='directory'?tr('Папка','Folder'):row.kind==='file'?tr('Файл','File'):tr('Другое','Other')}</td><td>{fileSize(row.size)}</td></tr>)}</tbody></table></div>}
          <div className="form-row"><label>{tr('Удалённый путь','Remote path')}<input value={path} maxLength={2048} disabled={blocked} onChange={e=>{setPath(e.target.value);setDestination('');}}/></label><button disabled={!path||blocked} onClick={()=>void run(()=>({action:'cwd',path}))}>{tr('Открыть каталог','Open directory')}</button></div>
        </section>
      </div>
      <div className="transfer-plan">
        <h3>{tr('Передача файлов','File transfer')}</h3>
        <p className="mono">{tr('Windows — источник','Windows — source')}: {localSelected?.path??'—'}</p>
        <p className="mono">{tr('FTP — источник','FTP — source')}: {path||'—'}</p>
        <label>{tr('Полный локальный путь назначения','Full local destination path')}<input value={destination} maxLength={4096} disabled={blocked} onChange={e=>setDestination(e.target.value)}/></label>
        <p className="muted">{tr('До 8 МиБ на файл. Скачивание не перезаписывает файлы Windows. Загрузка STOU создаёт уникальное имя на сервере. Ссылки и папки не передаются.','Up to 8 MiB per file. Downloads never replace Windows files. STOU uploads create a unique server name. Links and folders are not transferred.')}</p>
        <div className="actions"><button className="primary" disabled={blocked||!uploadable(localSelected)||!listing} onClick={()=>{if(uploadable(localSelected))void run(()=>({action:'upload_local',source:localSelected.path,expectedSize:localSelected.size,expectedModified:localSelected.modified}));}}>{tr('Загрузить →','Upload →')}</button><button className="primary" disabled={blocked||!path||!destination} onClick={()=>void run(()=>({action:'download',path,destination}))}>{tr('← Скачать','← Download')}</button></div>
      </div>
    </section>}
  </section>;
}
