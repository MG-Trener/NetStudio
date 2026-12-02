import {useState,useEffect} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {errorText} from './ipc';
import {profileApi,type SshProfile,type PasswordMode} from './ssh-profiles';
type Props={visible:boolean;profiles:SshProfile[];ready:boolean;refresh:()=>Promise<void>;launch:(id:string)=>void;tr:(ru:string,en:string)=>string};
export function ProfilePanel({visible,profiles,ready,refresh,launch,tr}:Props){
  const [editing,setEditing]=useState<string|null>(null);
  const [name,setName]=useState('');
  const [host,setHost]=useState('');
  const [port,setPort]=useState(22);
  const [username,setUsername]=useState('');
  const [fingerprint,setFingerprint]=useState('');
  const [observed,setObserved]=useState('');
  const [authorized,setAuthorized]=useState(false);
  const [verified,setVerified]=useState(false);
  const [remember,setRemember]=useState(false);
  const [mode,setMode]=useState<PasswordMode>('keep');
  const [password,setPassword]=useState('');
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [notice,setNotice]=useState('');
  const [confirmDelete,setConfirmDelete]=useState(false);
  const current=profiles.find(p=>p.id===editing);
  useEffect(()=>{if(!visible)setPassword('');},[visible]);
  function select(p?:SshProfile){
    setEditing(p?.id??null);setName(p?.name??'');setHost(p?.host??'');setPort(p?.port??22);setUsername(p?.username??'');setFingerprint(p?.fingerprint??'');
    setRemember(p?.rememberPassword??false);setMode('keep');setPassword('');setObserved('');setVerified(false);setAuthorized(false);setError('');setNotice('');setConfirmDelete(false);
  }
  function endpointChanged(){setObserved('');setFingerprint('');setVerified(false);setAuthorized(false);}
  async function run(action:()=>Promise<void>){
    setPending(true);setError('');setNotice('');
    try{await action();}catch(e){setError(errorText(e));}finally{setPending(false);}
  }
  async function save(){
    await run(async()=>{
      try{
        const saved=editing?await profileApi.update(editing,name,mode,mode==='replace'?password:null):
          await profileApi.create({name,host:host.trim(),port,username:username.trim(),fingerprint:fingerprint.trim(),verified,rememberPassword:remember,password:remember?password:null});
        select(saved);setNotice(tr('Профиль сохранён.','Profile saved.'));
      }finally{setPassword('');await refresh();}
    });
  }
  async function remove(){
    if(!editing||!confirmDelete)return;
    await run(async()=>{try{await profileApi.remove(editing);select();setNotice(tr('Профиль и сохранённый пароль удалены.','Profile and saved password removed.'));}finally{await refresh();}});
  }
  return <section className="panel profiles-panel"><h2>{tr('Настройки · SSH-подключения','Settings · SSH connections')}</h2>
    <p className="muted">{tr('Сохраняйте профили как в WinSCP. Пароли по желанию хранятся в диспетчере учётных данных Windows; SQLite содержит только настройки и признак сохранения.','Save sessions like WinSCP. Optional passwords are stored in Windows Credential Manager; SQLite contains metadata and the saved-password flag.')}</p>
    <div className="profile-manager"><div className="profile-list">
      <button className="primary" disabled={pending} onClick={()=>select()}>+ {tr('Новое подключение','New connection')}</button>
      <button disabled={!ready||pending} onClick={()=>void run(refresh)}>{tr('Обновить список','Refresh list')}</button>
      {profiles.map(p=><button key={p.id} className={editing===p.id?'selected':''} disabled={pending} onClick={()=>select(p)}><strong>{p.name}</strong><small>{p.username}@{p.host}:{p.port}</small><small>{p.rememberPassword?tr('Пароль сохранён','Password saved'):tr('Пароль при входе','Prompt for password')}</small></button>)}
      {!profiles.length&&<p className="muted">{tr('Нет сохранённых подключений','No saved connections')}</p>}
    </div><form className="scan-form profile-editor" onSubmit={e=>{e.preventDefault();void save();}}>
      <h2>{current?tr('Редактировать профиль','Edit profile'):tr('Новое подключение','New connection')}</h2>
      <label>{tr('Название подключения','Connection name')}<input required maxLength={128} value={name} disabled={pending} onChange={e=>setName(e.target.value)} placeholder={tr('Например: тестовый Debian','For example: test Debian')}/></label>
      <div className="remote-fields"><label>{tr('IP сервера','Server IP')}<input required maxLength={64} value={host} disabled={pending||!!editing} onChange={e=>{setHost(e.target.value);endpointChanged();}}/></label><label>{tr('Порт','Port')}<input type="number" min={1} max={65535} value={port} disabled={pending||!!editing} onChange={e=>{setPort(Number(e.target.value));endpointChanged();}}/></label><label>{tr('Логин','Username')}<input required maxLength={128} value={username} disabled={pending||!!editing} onChange={e=>setUsername(e.target.value)}/></label></div>
      {!editing&&<><label className="check"><input type="checkbox" checked={authorized} disabled={pending} onChange={e=>setAuthorized(e.target.checked)}/>{tr('Разрешаю проверку ключа указанного сервера.','Authorize key discovery for this server.')}</label>
      <button type="button" disabled={!ready||pending||!authorized||!host.trim()} onClick={()=>void run(async()=>{setObserved('');setVerified(false);setObserved(await invoke<string>('ssh_fingerprint',{endpoint:{host:host.trim(),port,authorized}}));})}>{tr('Получить fingerprint','Read fingerprint')}</button>
      {observed&&<div className="remote-pin"><strong>{tr('Предъявленный ключ — сравните с доверенным источником','Presented key — compare with trusted source')}</strong><code>{observed}</code></div>}</>}
      <label>SHA256 fingerprint<input required maxLength={64} value={fingerprint} disabled={pending||!!editing} onChange={e=>{setFingerprint(e.target.value);setVerified(false);}} placeholder="SHA256:..."/></label>
      {!editing?<><label className="check"><input type="checkbox" checked={verified} disabled={pending} onChange={e=>setVerified(e.target.checked)}/>{tr('Ключ сервера проверен независимо.','Server key independently verified.')}</label>
      <label className="check"><input type="checkbox" checked={remember} disabled={pending} onChange={e=>{setRemember(e.target.checked);setPassword('');}}/>{tr('Сохранить пароль в Windows','Save password in Windows')}</label></>:<>
      <p className="muted">{tr('Для смены адреса, порта, логина или ключа создайте новый проверенный профиль.','Create a new verified profile to change host, port, username or key.')}</p>
      <label>{tr('Пароль','Password')}<select value={mode} disabled={pending} onChange={e=>{setMode(e.target.value as PasswordMode);setPassword('');}}><option value="keep">{tr('Оставить как есть','Keep unchanged')}</option><option value="replace">{tr('Сохранить новый пароль','Save new password')}</option><option value="remove">{tr('Удалить сохранённый пароль','Remove saved password')}</option></select></label></>}
      {(!editing&&remember||editing&&mode==='replace')&&<label>{tr('Новый пароль','New password')}<input type="password" required maxLength={512} value={password} autoComplete="off" disabled={pending} onChange={e=>setPassword(e.target.value)}/></label>}
      <div className="actions"><button className="primary" disabled={!ready||pending||!name.trim()||(!editing&&(!verified||!username.trim()||!fingerprint.startsWith('SHA256:')))||((!editing&&remember||editing&&mode==='replace')&&!password)}>{tr('Сохранить','Save')}</button>{editing&&<button type="button" disabled={pending||!current} onClick={()=>{setPassword('');launch(editing);}}>{tr('Открыть подключение','Open connection')}</button>}</div>
      {editing&&<><label className="check"><input type="checkbox" checked={confirmDelete} disabled={pending} onChange={e=>setConfirmDelete(e.target.checked)}/>{tr('Удалить профиль и его пароль','Delete profile and its password')}</label><button type="button" disabled={pending||!confirmDelete} onClick={()=>void remove()}>{tr('Удалить','Delete')}</button></>}
      {notice&&<p role="status" className="muted">{notice}</p>}{error&&<p className="error" role="alert">{error}</p>}
    </form></div>
  </section>;
}
