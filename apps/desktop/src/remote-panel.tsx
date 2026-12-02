import {useState,useEffect} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {errorText} from './ipc';
import type {SshProfile} from './ssh-profiles';
import {SshTerminal} from './ssh-terminal';
import {FileManager} from './file-manager';
import {RemoteEditor} from './remote-editor';
import {RemoteSearch} from './remote-search';
import {RemoteLog} from './remote-log';
type Info={id:string;host:string;port:number;username:string;fingerprint:string};
type Entry={name:string;kind:string;size:number|null;modified:number|null;permissions:string|null};
type Listing={path:string;rows:Entry[];truncated:boolean;skipped:number};
type Preview={text:string;encoding:string;truncated:boolean};
type Props={visible:boolean;ready:boolean;tr:(ru:string,en:string)=>string;profiles:SshProfile[];profileId:string;chooseProfile:(id:string)=>void;manageProfiles:()=>void};
export function RemotePanel({visible,ready,tr,profiles,profileId,chooseProfile,manageProfiles}:Props){
  const [host,setHost]=useState('');
  const [port,setPort]=useState(22);
  const [username,setUsername]=useState('');
  const [password,setPassword]=useState('');
  const [authorized,setAuthorized]=useState(false);
  const [observed,setObserved]=useState('');
  const [pin,setPin]=useState('');
  const [verified,setVerified]=useState(false);
  const [info,setInfo]=useState<Info|null>(null);
  const [mode,setMode]=useState<'files'|'terminal'|'preview'|'editor'|'search'|'logs'>('files');
  const [terminalVisited,setTerminalVisited]=useState(false);
  const [transferBusy,setTransferBusy]=useState(false);
  const [editorBusy,setEditorBusy]=useState(false);
  const [editorDirty,setEditorDirty]=useState(false);
  const [editorPath,setEditorPath]=useState('');
  const [searchBusy,setSearchBusy]=useState(false);
  const [logPath,setLogPath]=useState('');
  const [path,setPath]=useState('/');
  const [listing,setListing]=useState<Listing|null>(null);
  const [query,setQuery]=useState('');
  const [preview,setPreview]=useState<{path:string;data:Preview}|null>(null);
  const [search,setSearch]=useState('');
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const selectedProfile=profiles.find(p=>p.id===profileId);
  const [useSaved,setUseSaved]=useState(true);
  useEffect(()=>{setPassword('');setAuthorized(false);setUseSaved(true);setError('');},[profileId]);
  useEffect(()=>{if(!visible)setPassword('');},[visible]);
  const endpoint={host:host.trim(),port,authorized};
  const changeEndpoint=()=>{setObserved('');setPin('');setVerified(false);setAuthorized(false);};
  async function operation(fn:()=>Promise<void>){
    setPending(true);setError('');
    try{await fn();}catch(e){setError(errorText(e));}finally{setPending(false);}
  }
  async function discover(){
    setObserved('');setVerified(false);
    await operation(async()=>setObserved(await invoke<string>('ssh_fingerprint',{endpoint})));
  }
  async function connect(){
    await operation(async()=>{
      try{
        const connected=selectedProfile?await invoke<Info>('ssh_connect_saved',{id:selectedProfile.id,authorized,password:selectedProfile.rememberPassword&&useSaved?null:password}):
          await invoke<Info>('ssh_connect',{request:{endpoint,username:username.trim(),password,fingerprint:pin.trim(),verified}});
        setInfo(connected);setTransferBusy(false);setEditorBusy(false);setEditorDirty(false);setEditorPath('');setSearchBusy(false);setLogPath('');setMode('files');setTerminalVisited(false);
      }
      finally{setPassword('');}
      setListing(null);setPreview(null);
    });
  }
  async function disconnect(){
    if(transferBusy||editorBusy||editorDirty||searchBusy)return;
    await operation(async()=>{await invoke('ssh_disconnect');setInfo(null);setTerminalVisited(false);setPassword('');setVerified(false);setObserved('');setListing(null);setPreview(null);});
  }
  function openEditor(target:string){
    if(!editorDirty)setEditorPath(target);
    setMode('editor');
    if(editorDirty)setError(tr('Сначала сохраните или отмените открытый черновик.','Save or discard the open draft first.'));
  }
  async function list(next=path){
    await operation(async()=>{const result=await invoke<Listing>('sftp_list',{path:next});setListing(result);setPath(next);setPreview(null);});
  }
  function child(name:string){return (listing?.path==='/'?'':listing?.path??path)+'/'+name;}
  function parent(){const parts=(listing?.path??path).split('/').filter(Boolean);parts.pop();return '/'+parts.join('/');}
  async function read(name:string){
    const target=child(name);
    await operation(async()=>{setPreview({path:target,data:await invoke<Preview>('sftp_preview',{path:target})});setSearch('');});
  }
  const rows=(listing?.rows??[]).filter(row=>row.name.toLocaleLowerCase().includes(query.toLocaleLowerCase())).sort((a,b)=>Number(b.kind==='directory')-Number(a.kind==='directory')||a.name.localeCompare(b.name));
  const matches=search&&preview?preview.data.text.toLocaleLowerCase().split(search.toLocaleLowerCase()).length-1:0;
  const kind:Record<string,string>={directory:tr('Каталог','Directory'),file:tr('Файл','File'),symlink:tr('Ссылка','Symlink'),other:tr('Другой','Other')};
  return <section className="panel remote-panel">
    <h2>SSH / SFTP</h2><p className="muted">{tr('Прямое подключение к разрешённому Debian-серверу. Просмотр файлов, передача и интерактивный терминал.','Direct connection to an authorized Debian host. File browsing, transfer and interactive terminal.')}</p>
    {!info?<div className="scan-form remote-connect">
      <div className="form-row"><label>{tr('Сохранённое подключение','Saved session')}<select value={selectedProfile?.id??''} disabled={pending} onChange={e=>chooseProfile(e.target.value)}><option value="">{tr('Новое / вручную','New / manual')}</option>{profiles.map(p=><option key={p.id} value={p.id}>{p.name}</option>)}</select></label><button disabled={pending} onClick={()=>{setPassword('');manageProfiles();}}>{tr('Настройки подключений','Connection settings')}</button></div>
      {selectedProfile?<><div className="remote-pin"><strong>{selectedProfile.name} · {selectedProfile.username}@{selectedProfile.host}:{selectedProfile.port}</strong><code>{selectedProfile.fingerprint}</code></div>
      <label className="check"><input type="checkbox" checked={authorized} disabled={pending} onChange={e=>setAuthorized(e.target.checked)}/>{tr('Подтверждаю право подключения к этому серверу.','I am authorized to connect to this server.')}</label>
      {selectedProfile.rememberPassword&&<label className="check"><input type="checkbox" checked={useSaved} disabled={pending} onChange={e=>{setUseSaved(e.target.checked);setPassword('');}}/>{tr('Использовать сохранённый пароль Windows','Use saved Windows password')}</label>}
      {(!selectedProfile.rememberPassword||!useSaved)&&<label>{tr('Пароль','Password')}<input type="password" maxLength={1024} value={password} autoComplete="off" disabled={pending} onChange={e=>setPassword(e.target.value)}/></label>}
      <button className="primary" disabled={!ready||pending||!authorized||(!(selectedProfile.rememberPassword&&useSaved)&&!password)} onClick={()=>void connect()}>{tr('Подключиться','Connect')}</button></>:<>
      <div className="remote-fields"><label>{tr('IP сервера','Server IP')}<input value={host} disabled={pending} maxLength={64} onChange={e=>{setHost(e.target.value);changeEndpoint();}} placeholder="192.168.50.3"/></label><label>{tr('Порт','Port')}<input type="number" min={1} max={65535} value={port} disabled={pending} onChange={e=>{setPort(Number(e.target.value));changeEndpoint();}}/></label><label>{tr('Пользователь','Username')}<input value={username} disabled={pending} maxLength={128} onChange={e=>setUsername(e.target.value)}/></label></div>
      <label className="check"><input type="checkbox" checked={authorized} disabled={pending} onChange={e=>setAuthorized(e.target.checked)}/>{tr('Подтверждаю право подключения к этому серверу.','I am authorized to connect to this server.')}</label>
      <button disabled={!ready||pending||!authorized||!host.trim()} onClick={()=>void discover()}>{tr('Получить fingerprint сервера','Read server fingerprint')}</button>
      {observed&&<div className="remote-pin"><strong>{tr('Предъявленный ключ (ещё не доверенный)','Presented key (not trusted yet)')}</strong><code>{observed}</code></div>}
      <p className="muted">{tr('Сверьте SHA256 с ключом из доверенного источника, например с консолью сервера. Получение fingerprint по сети само по себе не подтверждает подлинность.','Compare SHA256 against a trusted source, such as the server console. A network-observed fingerprint alone does not authenticate the server.')}</p>
      <label>{tr('Проверенный fingerprint SHA256','Verified SHA256 fingerprint')}<input value={pin} disabled={pending} maxLength={64} spellCheck={false} onChange={e=>{setPin(e.target.value);setVerified(false);}} placeholder="SHA256:..."/></label>
      <label className="check"><input type="checkbox" checked={verified} disabled={pending} onChange={e=>setVerified(e.target.checked)}/>{tr('Я независимо проверил ключ сервера.','I independently verified the server key.')}</label>
      <label>{tr('Пароль (только для подключения)','Password (connection only)')}<input type="password" value={password} autoComplete="off" maxLength={1024} disabled={pending} onChange={e=>setPassword(e.target.value)}/></label>
      <button className="primary" disabled={!ready||pending||!authorized||!verified||!username.trim()||!password||!pin.startsWith('SHA256:')} onClick={()=>void connect()}>{pending?tr('Выполняется…','Working…'):tr('Подключиться по SSH/SFTP','Connect SSH/SFTP')}</button>
      </>}
    </div>:<>
      <div className="remote-session"><div><strong>{info.username}@{info.host}:{info.port}</strong><small>{info.fingerprint}</small></div><button disabled={pending||transferBusy||editorBusy||editorDirty||searchBusy} onClick={()=>void disconnect()}>{tr('Отключиться','Disconnect')}</button></div>
      <div className="diag-tabs"><button className={mode==='files'?'selected':''} disabled={editorBusy||searchBusy} onClick={()=>setMode('files')}>{tr('Файлы SFTP','SFTP files')}</button><button className={mode==='preview'?'selected':''} disabled={transferBusy||editorBusy||searchBusy} onClick={()=>setMode('preview')}>{tr('Просмотр файлов','File preview')}</button><button className={mode==='terminal'?'selected':''} disabled={transferBusy||editorBusy||searchBusy} onClick={()=>{setTerminalVisited(true);setMode('terminal');}}>{tr('Терминал SSH','SSH terminal')}</button><button className={mode==='editor'?'selected':''} disabled={transferBusy||searchBusy} onClick={()=>setMode('editor')}>{tr('Редактор файлов','File editor')}{editorDirty?' *':''}</button><button className={mode==='search'?'selected':''} disabled={transferBusy||editorBusy} onClick={()=>setMode('search')}>{tr('Поиск файлов','File search')}</button><button className={mode==='logs'?'selected':''} disabled={transferBusy||editorBusy||searchBusy} onClick={()=>setMode('logs')}>{tr('Логи','Logs')}</button></div>
      {editorDirty&&<p className="muted">{tr('Перед отключением сохраните или отбросьте черновик редактора.','Save or discard the editor draft before disconnecting.')}</p>}
      {terminalVisited&&<div hidden={mode!=='terminal'}><SshTerminal visible={visible&&mode==='terminal'} busy={pending||transferBusy||editorBusy||searchBusy} tr={tr}/></div>}
      <div hidden={mode!=='files'}><FileManager key={info.id} connectionId={info.id} busy={pending||editorBusy||searchBusy} onBusy={setTransferBusy} openEditor={openEditor} openLog={target=>{setLogPath(target);setMode('logs');}} tr={tr}/></div>
      <div hidden={mode!=='editor'}><RemoteEditor key={info.id} connectionId={info.id} requestedPath={editorPath} busy={pending||transferBusy||searchBusy} onBusy={setEditorBusy} onDirty={setEditorDirty} tr={tr}/></div>
      <div hidden={mode!=='search'}><RemoteSearch key={info.id} connectionId={info.id} busy={pending||transferBusy||editorBusy} onBusy={setSearchBusy} openEditor={openEditor} tr={tr}/></div>
      <div hidden={mode!=='logs'}><RemoteLog key={info.id} connectionId={info.id} visible={visible&&mode==='logs'} busy={pending||transferBusy||editorBusy||searchBusy} requestedPath={logPath} tr={tr}/></div>
      <div hidden={mode!=='preview'}>
      <div className="form-row"><button disabled={pending} onClick={()=>void list(parent())}>↑</button><label>{tr('Удалённый каталог','Remote directory')}<input value={path} disabled={pending} onChange={e=>setPath(e.target.value)} maxLength={4096}/></label><button className="primary" disabled={pending} onClick={()=>void list()}>{tr('Открыть','Open')}</button></div>
      <div className="remote-browser"><div><input aria-label={tr('Фильтр файлов','File filter')} value={query} onChange={e=>setQuery(e.target.value)} placeholder={tr('Фильтр по имени','Filter by name')}/>
      {listing&&<p className="muted">{listing.path} · {rows.length}/{listing.rows.length}{listing.truncated?' · '+tr('Достигнут лимит','Limit reached'):''}{listing.skipped?' · '+tr('Пропущено: ','Skipped: ')+listing.skipped:''}</p>}
      <div className="table-scroll"><table><thead><tr><th>{tr('Имя','Name')}</th><th>{tr('Тип','Type')}</th><th>{tr('Размер, байт','Bytes')}</th><th>{tr('Права','Mode')}</th><th>{tr('Изменён','Modified')}</th></tr></thead><tbody>{rows.map(row=><tr key={row.name}><td>{['directory','file'].includes(row.kind)?<button className="remote-file" disabled={pending} onClick={()=>row.kind==='directory'?void list(child(row.name)):void read(row.name)}>{row.kind==='directory'?'▱':'·'} {row.name}</button>:row.name}</td><td>{kind[row.kind]??row.kind}</td><td>{row.size??'—'}</td><td className="mono">{row.permissions??'—'}</td><td>{row.modified===null?'—':new Date(row.modified*1000).toLocaleString()}</td></tr>)}</tbody></table></div></div>
      <div className="remote-preview">{preview?<><div className="job-line"><strong>{preview.path}</strong><button disabled={pending||preview.data.truncated||preview.data.encoding!=='UTF-8'} onClick={()=>openEditor(preview.path)}>{tr('Редактировать','Edit')}</button><button onClick={()=>setPreview(null)}>×</button></div><p className="muted">{preview.data.encoding}{preview.data.truncated?' · '+tr('Первые 128 КиБ','First 128 KiB'):''}</p><input value={search} onChange={e=>setSearch(e.target.value)} placeholder={tr('Поиск по тексту','Search text')}/>{search&&<p className="muted">{tr('Совпадений: ','Matches: ')}{matches}</p>}<pre>{preview.data.text}</pre></>:<p className="muted">{tr('Выберите файл для просмотра. Символические ссылки не открываются автоматически.','Select a file to preview. Symlinks are not opened automatically.')}</p>}</div></div>
      </div>
    </>}
    {error&&<p className="error" role="alert">{error}</p>}
    {pending&&<p role="status" className="muted">{tr('Удалённая операция выполняется…','Remote operation in progress…')}</p>}
    <p className="muted">{tr('Локальные файловые операции, копирование внутри сервера и возобновление передачи — следующие срезы.','Local file operations, same-server copy and transfer resume are subsequent slices.')}</p>
  </section>;
}
