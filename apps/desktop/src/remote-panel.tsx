import {useState,useEffect,useRef} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {profileApi,type SshProfile} from './ssh-profiles';
import {knownKey,observedKey,validEndpoint,sshError,type HostKey} from './ssh-connect-model';
import {SshTerminal} from './ssh-terminal';
import {RemoteMonitor} from './remote-monitor';
import {RemoteServices} from './remote-services';
import type {TerminalSettings} from './terminal-settings';
import {FileManager} from './file-manager';
import {RemoteEditor} from './remote-editor';
import {RemoteSearch} from './remote-search';
import {RemoteLog} from './remote-log';
export type Info={id:string;host:string;port:number;username:string;fingerprint:string};
type Entry={name:string;kind:string;size:number|null;modified:number|null;permissions:string|null};
type Listing={path:string;rows:Entry[];truncated:boolean;skipped:number};
type Preview={text:string;encoding:string;truncated:boolean};
type Props={visible:boolean;ready:boolean;tr:(ru:string,en:string)=>string;profiles:SshProfile[];profileId:string;chooseProfile:(id:string)=>void;manageProfiles:()=>void;refreshProfiles:()=>Promise<void>;closeTab:()=>void;onConnectionChange:(info:Info|null)=>void;terminalSettings:TerminalSettings};
export function RemotePanel({visible,ready,tr,profiles,profileId,chooseProfile,manageProfiles,refreshProfiles,closeTab,onConnectionChange,terminalSettings}:Props){
  const [host,setHost]=useState('');
  const [port,setPort]=useState(22);
  const [username,setUsername]=useState('');
  const [password,setPassword]=useState('');
  const [authMethod,setAuthMethod]=useState<'password'|'key'>('password');
  const [keyFile,setKeyFile]=useState<File|null>(null);
  const [passphrase,setPassphrase]=useState('');
  const keyInput=useRef<HTMLInputElement>(null);
  const credentialGeneration=useRef(0);
  const [observed,setObserved]=useState<HostKey|null>(null);
  const [saveProfile,setSaveProfile]=useState(false);
  const [profileName,setProfileName]=useState('');
  const [remember,setRemember]=useState(false);
  const [notice,setNotice]=useState('');
  const gate=useRef(false);
  const visibleRef=useRef(visible);
  visibleRef.current=visible;
  const [info,setInfo]=useState<Info|null>(null);
  const [mode,setMode]=useState<'files'|'terminal'|'preview'|'editor'|'search'|'logs'|'monitor'|'services'>('files');
  const [terminalVisited,setTerminalVisited]=useState(false);
  const [transferBusy,setTransferBusy]=useState(false);
  const [editorBusy,setEditorBusy]=useState(false);
  const [editorDirty,setEditorDirty]=useState(false);
  const [editorPath,setEditorPath]=useState('');
  const [searchBusy,setSearchBusy]=useState(false);
  const [monitorBusy,setMonitorBusy]=useState(false);
  const [servicesBusy,setServicesBusy]=useState(false);
  const [logPath,setLogPath]=useState('');
  const [path,setPath]=useState('/');
  const [listing,setListing]=useState<Listing|null>(null);
  const [query,setQuery]=useState('');
  const [preview,setPreview]=useState<{path:string;data:Preview}|null>(null);
  const previewArea=useRef<HTMLTextAreaElement>(null);
  const [previewMenu,setPreviewMenu]=useState<{x:number;y:number}|null>(null);
  useEffect(()=>{setPreviewMenu(null);},[visible,mode,preview]);
  useEffect(()=>{if(!previewMenu)return;const close=(event:PointerEvent)=>{if(!(event.target instanceof Element)||!event.target.closest('.preview-copy-menu'))setPreviewMenu(null);};window.addEventListener('pointerdown',close);return()=>window.removeEventListener('pointerdown',close);},[previewMenu]);
  const [search,setSearch]=useState('');
  const [pending,setPending]=useState(false);
  const [disconnecting,setDisconnecting]=useState(false);
  const [error,setError]=useState('');
  const selectedProfile=profiles.find(p=>p.id===profileId);
  const [useSaved,setUseSaved]=useState(true);
  useEffect(()=>{credentialGeneration.current++;setPassword('');setPassphrase('');setKeyFile(null);if(keyInput.current)keyInput.current.value='';setAuthMethod(selectedProfile?.authMethod??'password');setObserved(null);setUseSaved(true);setError('');},[profileId,selectedProfile?.authMethod,selectedProfile?.rememberPassword]);
  useEffect(()=>{if(!visible){credentialGeneration.current++;setPassword('');setPassphrase('');setKeyFile(null);if(keyInput.current)keyInput.current.value='';setObserved(null);}},[visible]);
  const keyMode=authMethod==='key';
  const credentialReady=keyMode?!!keyFile&&keyFile.size>0&&keyFile.size<=65536:!!(selectedProfile?.rememberPassword&&useSaved)||!!password;
  function clearKey(){credentialGeneration.current++;setPassphrase('');setKeyFile(null);if(keyInput.current)keyInput.current.value='';}
  function changeAuth(method:'password'|'key'){setAuthMethod(method);setPassword('');clearKey();setObserved(null);setRemember(false);setError('');}
  const endpoint={host:host.trim(),port,authorized:true};
  const pin=observedKey(observed,host,port);
  const changeEndpoint=()=>{setObserved(null);setError('');};
  async function operation(fn:()=>Promise<void>){
    if(gate.current)return;
    gate.current=true;setPending(true);setError('');
    try{await fn();}catch(e){setError(sshError(e,tr,errorText));}finally{gate.current=false;setPending(false);}
  }
  async function connect(confirmedKey=false){
    setNotice('');
    await operation(async()=>{
      if(keyMode){
        if(!keyFile||!credentialReady)return;
        const target=selectedProfile?{host:selectedProfile.host,port:selectedProfile.port,authorized:true}:endpoint;
        const user=selectedProfile?.username??username.trim();
        if(!validEndpoint(target.host,target.port)||!user)return;
        const expected=selectedProfile?.fingerprint??knownKey(profiles,host,port)??(confirmedKey?pin:null);
        if(!expected){
          const fingerprint=await invoke<string>('ssh_fingerprint',{endpoint:target});
          if(visibleRef.current)setObserved({host:target.host,port:target.port,fingerprint});
          return;
        }
        const generation=credentialGeneration.current;
        try{
          const data=await keyFile.text();
          if(!visibleRef.current||credentialGeneration.current!==generation)return;
          const connected=await invoke<Info>('ssh_connect',{request:{endpoint:target,username:user,privateKey:{data,passphrase:passphrase||null},fingerprint:expected,verified:true}});
          connectedSession(connected);
          if(!selectedProfile&&saveProfile){
            try{
              const saved=await profileApi.create({name:profileName.trim()||user+'@'+target.host+':'+target.port,host:connected.host,port:connected.port,username:connected.username,fingerprint:connected.fingerprint,verified:true,rememberPassword:false,authMethod:'key',password:null});
              await refreshProfiles();chooseProfile(saved.id);
              setNotice(tr('Профиль сохранён без ключа и парольной фразы.','Profile saved without the key or passphrase.'));
            }catch(e){setNotice(tr('SSH подключён, но сохранение профиля не подтверждено.','SSH connected, but profile save was not confirmed.')+' '+sshError(e,tr,errorText));}
          }
        }finally{clearKey();setObserved(null);}
        return;
      }
      if(selectedProfile){
        try{
          const connected=await invoke<Info>('ssh_connect_saved',{id:selectedProfile.id,authorized:true,password:selectedProfile.rememberPassword&&useSaved?null:password});
          connectedSession(connected);
        }finally{setPassword('');}
        return;
      }
      if(!validEndpoint(host,port)||!username.trim()||!password)return;
      if(saveProfile&&remember&&(password.length>512||new TextEncoder().encode(password).length>1024)){
        setError(tr('Пароль слишком длинный для сохранения в Windows.','Password is too long to save in Windows.'));return;
      }
      const savedPin=knownKey(profiles,host,port);
      const expected=savedPin??(confirmedKey?pin:null);
      if(!expected){
        const fingerprint=await invoke<string>('ssh_fingerprint',{endpoint});
        if(visibleRef.current)setObserved({host:endpoint.host,port:endpoint.port,fingerprint});
        return; // No password transmitted before explicit first-key approval.
      }
      try{
        const connected=await invoke<Info>('ssh_connect',{request:{endpoint,username:username.trim(),password,fingerprint:expected,verified:true}});
        connectedSession(connected);
        if(saveProfile){
          try{
            const saved=await profileApi.create({name:profileName.trim()||username.trim()+'@'+host.trim()+':'+port,host:connected.host,port:connected.port,username:connected.username,fingerprint:connected.fingerprint,verified:true,rememberPassword:remember,password:remember?password:null});
            await refreshProfiles();chooseProfile(saved.id);
            setNotice(tr('Подключение сохранено в настройках.','Connection saved in settings.'));
          }catch(e){
            setNotice(tr('SSH подключён, но сохранение профиля не подтверждено. Проверьте настройки.','SSH connected, but profile save was not confirmed. Check settings.')+' '+sshError(e,tr,errorText));
            try{await refreshProfiles();}catch{/* preserve successful SSH session */}
          }
        }
      }finally{setPassword('');setObserved(null);}
    });
  }
  function connectedSession(connected:Info){
    setInfo(connected);onConnectionChange(connected);setTransferBusy(false);setEditorBusy(false);setEditorDirty(false);setEditorPath('');setSearchBusy(false);setMonitorBusy(false);setServicesBusy(false);setLogPath('');setMode('files');setTerminalVisited(false);setListing(null);setPreview(null);
  }
  async function disconnect(){
    if(!info||transferBusy||editorBusy||editorDirty||searchBusy||monitorBusy||servicesBusy)return;
    setDisconnecting(true);
    try{await operation(async()=>{await invoke('ssh_disconnect',{connectionId:info.id});setInfo(null);onConnectionChange(null);setTerminalVisited(false);setPassword('');setObserved(null);setListing(null);setPreview(null);});}finally{setDisconnecting(false);}
  }
  function openEditor(target:string){
    if(!editorDirty)setEditorPath(target);
    setMode('editor');
    if(editorDirty)setError(tr('Сначала сохраните или отмените открытый черновик.','Save or discard the open draft first.'));
  }
  async function list(next=path){
    if(!info)return;
    await operation(async()=>{const result=await invoke<Listing>('sftp_list',{connectionId:info.id,path:next});setListing(result);setPath(result.path);setPreview(null);});
  }
  function child(name:string){return (listing?.path==='/'?'':listing?.path??path)+'/'+name;}
  function parent(){const parts=(listing?.path??path).split('/').filter(Boolean);parts.pop();return '/'+parts.join('/');}
  async function openPreview(target:string){
    if(!info||transferBusy||editorBusy||searchBusy||monitorBusy||servicesBusy)return;
    await operation(async()=>{const data=await invoke<Preview>('sftp_preview',{connectionId:info.id,path:target});setPreview({path:target,data});setSearch('');setMode('preview');});
  }
  async function read(name:string){
    if(!info)return;
    const target=child(name);
    await operation(async()=>{setPreview({path:target,data:await invoke<Preview>('sftp_preview',{connectionId:info.id,path:target})});setSearch('');});
  }
  const rows=(listing?.rows??[]).filter(row=>row.name.toLocaleLowerCase().includes(query.toLocaleLowerCase())).sort((a,b)=>Number(b.kind==='directory')-Number(a.kind==='directory')||a.name.localeCompare(b.name));
  const matches=search&&preview?preview.data.text.toLocaleLowerCase().split(search.toLocaleLowerCase()).length-1:0;
  const kind:Record<string,string>={directory:tr('Каталог','Directory'),file:tr('Файл','File'),symlink:tr('Ссылка','Symlink'),other:tr('Другой','Other')};
  return <section className="panel remote-panel">
    <h2>SSH / SFTP</h2><p className="muted">{tr('Прямое подключение к разрешённому Debian-серверу. Просмотр файлов, передача и интерактивный терминал.','Direct connection to an authorized Debian host. File browsing, transfer and interactive terminal.')}</p>
    {!info?<div className="scan-form remote-connect">
      <div className="actions"><button disabled={pending} onClick={closeTab}>{tr('Закрыть вкладку','Close tab')}</button></div>
      <div className="form-row"><label>{tr('Сохранённое подключение','Saved session')}<select value={selectedProfile?.id??''} disabled={pending} onChange={e=>chooseProfile(e.target.value)}><option value="">{tr('Новое / вручную','New / manual')}</option>{profiles.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></label><button disabled={pending} onClick={()=>{setPassword('');clearKey();manageProfiles();}}>{tr('Настройки подключений','Connection settings')}</button></div>
      <form className="remote-login" onSubmit={e=>{e.preventDefault();void connect();}}>
      <div className="remote-fields"><label>{tr('IP сервера','Server IP')}<input value={selectedProfile?.host??host} required disabled={pending||!!selectedProfile} maxLength={64} onChange={e=>{setHost(e.target.value);changeEndpoint();}} placeholder="192.168.50.3"/></label><label>{tr('Порт','Port')}<input type="number" min={1} max={65535} required value={selectedProfile?.port??port} disabled={pending||!!selectedProfile} onChange={e=>{setPort(Number(e.target.value));changeEndpoint();}}/></label><label>{tr('Логин','Username')}<input value={selectedProfile?.username??username} required disabled={pending||!!selectedProfile} maxLength={128} onChange={e=>{setUsername(e.target.value);setObserved(null);}}/></label></div>
      <label>{tr('Способ аутентификации','Authentication method')}<select value={authMethod} disabled={pending} onChange={e=>changeAuth(e.target.value==='key'?'key':'password')}><option value="password">{tr('Пароль','Password')}</option><option value="key">{tr('Приватный SSH-ключ','Private SSH key')}</option></select></label>
      {keyMode?<><label>{tr('Файл приватного ключа (OpenSSH / PEM)','Private key file (OpenSSH / PEM)')}<input ref={keyInput} type="file" disabled={pending} onChange={e=>{const file=e.target.files?.[0]??null;credentialGeneration.current++;setObserved(null);setPassphrase('');if(file&&(file.size===0||file.size>65536)){setError(tr('Размер файла ключа должен быть от 1 до 65536 байт.','Key file must contain 1 to 65536 bytes.'));setKeyFile(null);e.target.value='';}else{setError('');setKeyFile(file);}}}/></label>
      <label>{tr('Парольная фраза ключа (если задана)','Key passphrase (if set)')}<input type="password" value={passphrase} maxLength={1024} autoComplete="off" disabled={pending} onChange={e=>setPassphrase(e.target.value)}/></label>
      <p className="muted">{tr('Ключ и парольная фраза не сохраняются. Выберите приватный ключ, не .pub или .ppk. При следующем входе файл потребуется выбрать снова.','Key and passphrase are not saved. Choose a private key, not .pub or .ppk. Select it again on the next login.')}</p></>:<>
      {selectedProfile?.rememberPassword&&<label className="check"><input type="checkbox" checked={useSaved} disabled={pending} onChange={e=>{setUseSaved(e.target.checked);setPassword('');}}/>{tr('Использовать сохранённый пароль Windows','Use saved Windows password')}</label>}
      {!(selectedProfile?.rememberPassword&&useSaved)&&<label>{tr('Пароль','Password')}<input type="password" required maxLength={1024} value={password} autoComplete="off" disabled={pending} onChange={e=>setPassword(e.target.value)}/></label>}</>}
      {!selectedProfile&&<><label className="check"><input type="checkbox" checked={saveProfile} disabled={pending} onChange={e=>{setSaveProfile(e.target.checked);if(!e.target.checked)setRemember(false);}}/>{tr('Сохранить подключение после успешного входа','Save connection after successful login')}</label>
      {saveProfile&&<><label>{tr('Название подключения (необязательно)','Connection name (optional)')}<input maxLength={128} value={profileName} disabled={pending} onChange={e=>setProfileName(e.target.value)} placeholder={tr('Например: Debian в офисе','For example: Office Debian')}/></label>{!keyMode&&<label className="check"><input type="checkbox" checked={remember} disabled={pending} onChange={e=>setRemember(e.target.checked)}/>{tr('Запомнить пароль в диспетчере учётных данных Windows','Remember password in Windows Credential Manager')}</label>}</>}
      </>}
      <p className="muted">{tr('Нажимая «Подключиться», подтверждаете право доступа к указанному серверу. Открываются два защищённых SSH-соединения: для терминала и файлов. При первом входе потребуется подтвердить ключ сервера.','By clicking Connect you confirm authorization for the selected server. Two secure SSH connections are opened, for terminal and files. First connection requires host key confirmation.')}</p>
      <button className="primary" disabled={!ready||pending||!!pin||!credentialReady||(!selectedProfile&&(!validEndpoint(host,port)||!username.trim()))}>{pending?tr('Подключение…','Connecting…'):tr('Подключиться','Connect')}</button>
      {pin&&!selectedProfile&&<div className="remote-pin" role="alert"><strong>{tr('Первое подключение: подтвердите ключ сервера','First connection: confirm server key')}</strong><p>{host.trim()}:{port}</p><code>{pin}</code><p>{tr('Сверьте отпечаток с доверенным источником (администратор или консоль сервера). Аутентификация ещё не выполнялась.','Compare the fingerprint with a trusted source (administrator or server console). Authentication has not started.')}</p><div className="actions"><button type="button" className="primary" disabled={pending||!credentialReady} onClick={()=>void connect(true)}>{tr('Ключ проверен — подключиться','Key verified — connect')}</button><button type="button" disabled={pending} onClick={()=>{setObserved(null);setPassword('');clearKey();}}>{tr('Отмена','Cancel')}</button></div></div>}
      </form>
    </div>:<>
      <div className="remote-session"><div><strong>{info.username}@{info.host}:{info.port}</strong><small>{info.fingerprint}</small></div><button disabled={pending||transferBusy||editorBusy||editorDirty||searchBusy||monitorBusy||servicesBusy} onClick={()=>void disconnect()}>{tr('Отключиться','Disconnect')}</button></div>
      <div className="diag-tabs"><button className={mode==='files'?'selected':''} disabled={editorBusy||searchBusy} onClick={()=>setMode('files')}>{tr('Файлы SFTP','SFTP files')}</button><button className={mode==='preview'?'selected':''} disabled={transferBusy||editorBusy||searchBusy||monitorBusy||servicesBusy} onClick={()=>setMode('preview')}>{tr('Просмотр файлов','File preview')}</button><button className={mode==='terminal'?'selected':''} disabled={disconnecting} onClick={()=>{setTerminalVisited(true);setMode('terminal');}}>{tr('Терминал SSH','SSH terminal')}</button><button className={mode==='editor'?'selected':''} disabled={transferBusy||searchBusy} onClick={()=>setMode('editor')}>{tr('Редактор файлов','File editor')}{editorDirty?' *':''}</button><button className={mode==='search'?'selected':''} disabled={transferBusy||editorBusy} onClick={()=>setMode('search')}>{tr('Поиск файлов','File search')}</button><button className={mode==='logs'?'selected':''} disabled={transferBusy||editorBusy||searchBusy} onClick={()=>setMode('logs')}>{tr('Логи','Logs')}</button><button className={mode==='monitor'?'selected':''} disabled={disconnecting} onClick={()=>setMode('monitor')}>{tr('Мониторинг','Monitor')}</button><button className={mode==='services'?'selected':''} disabled={disconnecting} onClick={()=>setMode('services')}>{tr('Сервисы','Services')}</button></div>
      {(transferBusy||editorBusy||searchBusy)&&mode==='terminal'&&<p className="muted" role="status">{tr('Файловая операция выполняется независимо от терминала.','A file operation is running independently of the terminal.')}</p>}
      {editorDirty&&<p className="muted">{tr('Перед отключением сохраните или отбросьте черновик редактора.','Save or discard the editor draft before disconnecting.')}</p>}
      {terminalVisited&&<div hidden={mode!=='terminal'}><SshTerminal connectionId={info.id} visible={visible&&mode==='terminal'} busy={disconnecting} tr={tr} settings={terminalSettings}/></div>}
      <div hidden={mode!=='files'}><FileManager key={info.id} connectionId={info.id} visible={visible&&mode==='files'} busy={pending||editorBusy||searchBusy||monitorBusy||servicesBusy} onBusy={setTransferBusy} openEditor={openEditor} openPreview={target=>void openPreview(target)} openLog={target=>{setLogPath(target);setMode('logs');}} tr={tr}/></div>
      <div hidden={mode!=='editor'}><RemoteEditor key={info.id} connectionId={info.id} requestedPath={editorPath} busy={pending||transferBusy||searchBusy||monitorBusy||servicesBusy} onBusy={setEditorBusy} onDirty={setEditorDirty} tr={tr}/></div>
      <div hidden={mode!=='search'}><RemoteSearch key={info.id} connectionId={info.id} visible={visible&&mode==='search'} busy={pending||transferBusy||editorBusy||monitorBusy||servicesBusy} onBusy={setSearchBusy} openEditor={openEditor} tr={tr}/></div>
      <div hidden={mode!=='logs'}><RemoteLog key={info.id} connectionId={info.id} visible={visible&&mode==='logs'} busy={pending||transferBusy||editorBusy||searchBusy||monitorBusy||servicesBusy} requestedPath={logPath} tr={tr}/></div>
      <div hidden={mode!=='monitor'}><RemoteMonitor key={info.id} connectionId={info.id} visible={visible&&mode==='monitor'} busy={pending||disconnecting||transferBusy||editorBusy||searchBusy||servicesBusy} onBusy={setMonitorBusy} tr={tr}/></div>
      <div hidden={mode!=='services'}><RemoteServices key={info.id} connectionId={info.id} visible={visible&&mode==='services'} busy={pending||disconnecting||transferBusy||editorBusy||searchBusy||monitorBusy} onBusy={setServicesBusy} tr={tr}/></div>
      <div hidden={mode!=='preview'}>
      <div className="form-row"><button disabled={pending} onClick={()=>void list(parent())}>↑</button><label>{tr('Удалённый каталог','Remote directory')}<input value={path} disabled={pending} onChange={e=>setPath(e.target.value)} maxLength={4096}/></label><button className="primary" disabled={pending} onClick={()=>void list()}>{tr('Открыть','Open')}</button></div>
      <div className={'remote-browser'+(preview?' has-preview':' compact-browser')}><div><input aria-label={tr('Фильтр файлов','File filter')} value={query} onChange={e=>setQuery(e.target.value)} placeholder={tr('Фильтр по имени','Filter by name')}/>
      {listing&&<p className="muted">{listing.path} · {rows.length}/{listing.rows.length}{listing.truncated?' · '+tr('Достигнут лимит','Limit reached'):''}{listing.skipped?' · '+tr('Пропущено: ','Skipped: ')+listing.skipped:''}</p>}
      <div className="table-scroll compact-file-list"><table><thead><tr><th>{tr('Имя','Name')}</th><th>{tr('Тип','Type')}</th><th>{tr('Размер, байт','Bytes')}</th><th>{tr('Права','Mode')}</th><th>{tr('Изменён','Modified')}</th></tr></thead><tbody>{rows.map(row=><tr key={row.name}><td>{['directory','file'].includes(row.kind)?<button className="remote-file" title={row.name} disabled={pending} onClick={()=>row.kind==='directory'?void list(child(row.name)):void read(row.name)}>{row.kind==='directory'?'▱':'·'} {row.name}</button>:row.name}</td><td>{kind[row.kind]??row.kind}</td><td>{row.size??'—'}</td><td className="mono">{row.permissions??'—'}</td><td>{row.modified===null?'—':new Date(row.modified*1000).toLocaleString(undefined,{year:'2-digit',month:'2-digit',day:'2-digit',hour:'2-digit',minute:'2-digit'})}</td></tr>)}</tbody></table></div></div>
      <div className="remote-preview">{preview?<><div className="job-line"><strong>{preview.path}</strong><button disabled={pending||preview.data.truncated||preview.data.encoding!=='UTF-8'} onClick={()=>openEditor(preview.path)}>{tr('Редактировать','Edit')}</button><button title={tr('Копировать всё содержимое просмотренной части','Copy entire preview')} onClick={()=>void navigator.clipboard.writeText(preview.data.text).catch(()=>setError(tr('Буфер обмена недоступен','Clipboard unavailable')))}>{tr('Копировать','Copy')}</button><button onClick={()=>setPreview(null)}>×</button></div><p className="muted">{preview.data.encoding}{preview.data.truncated?' · '+tr('Первые 128 КиБ','First 128 KiB'):''}</p><input value={search} onChange={e=>setSearch(e.target.value)} placeholder={tr('Поиск по тексту','Search text')}/>{search&&<p className="muted">{tr('Совпадений: ','Matches: ')}{matches}</p>}<textarea ref={previewArea} className="preview-text" onContextMenu={e=>{e.preventDefault();setPreviewMenu({x:Math.max(0,Math.min(e.clientX,window.innerWidth-170)),y:Math.max(0,Math.min(e.clientY,window.innerHeight-100))});}} readOnly value={preview.data.text} aria-label={tr('Содержимое файла','File content')} spellCheck={false} rows={24}/>{previewMenu&&visible&&<div className="terminal-copy-menu preview-copy-menu" style={{left:previewMenu.x,top:previewMenu.y}}><button onClick={()=>{const area=previewArea.current;if(area&&area.selectionStart!==area.selectionEnd)void navigator.clipboard.writeText(area.value.slice(area.selectionStart,area.selectionEnd)).catch(()=>setError(tr('Буфер обмена недоступен','Clipboard unavailable')));setPreviewMenu(null);}}>{tr('Копировать выделение','Copy selection')}</button><button onClick={()=>{void navigator.clipboard.writeText(preview.data.text).catch(()=>setError(tr('Буфер обмена недоступен','Clipboard unavailable')));setPreviewMenu(null);}}>{tr('Копировать всё','Copy all')}</button></div>}</>:<p className="muted">{tr('Выберите файл для просмотра. Символические ссылки не открываются автоматически.','Select a file to preview. Symlinks are not opened automatically.')}</p>}</div></div>
      </div>
    </>}
    {notice&&<p role="status">{notice}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
    {pending&&<p role="status" className="muted">{tr('Удалённая операция выполняется…','Remote operation in progress…')}</p>}
    <p className="muted">{tr('Ручная докачка отдельных файлов доступна при скачивании на Windows; загрузка и папки пока без докачки.','Manual resume is available for single-file downloads to Windows; uploads and folders do not support resume yet.')}</p>
  </section>;
}
