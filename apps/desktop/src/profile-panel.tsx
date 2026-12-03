import {useState,useEffect,useRef} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {profileApi,type SshProfile,type PasswordMode} from './ssh-profiles';
import {knownKey,observedKey,validEndpoint,sshError,type HostKey} from './ssh-connect-model';
type Props={visible:boolean;profiles:SshProfile[];ready:boolean;refresh:()=>Promise<void>;launch:(id:string)=>void;tr:(ru:string,en:string)=>string};
export function ProfilePanel({visible,profiles,ready,refresh,launch,tr}:Props){
  const [editing,setEditing]=useState<string|null>(null);
  const [query,setQuery]=useState('');
  const [name,setName]=useState('');
  const [host,setHost]=useState('');
  const [port,setPort]=useState(22);
  const [username,setUsername]=useState('');
  const [fingerprint,setFingerprint]=useState('');
  const [observed,setObserved]=useState<HostKey|null>(null);
  const gate=useRef(false);
  const visibleRef=useRef(visible);
  visibleRef.current=visible;
  const [remember,setRemember]=useState(false);
  const [auth,setAuth]=useState<'password'|'key'>('password');
  const [mode,setMode]=useState<PasswordMode>('keep');
  const [password,setPassword]=useState('');
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [notice,setNotice]=useState('');
  const [confirmDelete,setConfirmDelete]=useState(false);
  const current=profiles.find(p=>p.id===editing);
  useEffect(()=>{if(!visible){setPassword('');setObserved(null);}},[visible]);
  function select(p?:SshProfile){
    setEditing(p?.id??null);setName(p?.name??'');setHost(p?.host??'');setPort(p?.port??22);setUsername(p?.username??'');setFingerprint(p?.fingerprint??'');
    setRemember(p?.rememberPassword??false);setAuth(p?.authMethod??'password');setMode('keep');setPassword('');setObserved(null);setError('');setNotice('');setConfirmDelete(false);
  }
  function endpointChanged(){setObserved(null);setFingerprint('');setError('');}
  async function run(action:()=>Promise<void>){
    if(gate.current)return;
    gate.current=true;setPending(true);setError('');setNotice('');
    try{await action();}catch(e){setError(sshError(e,tr,errorText));}finally{gate.current=false;setPending(false);}
  }
  const pin=observedKey(observed,host,port);
  async function save(confirmedKey=false){
    await run(async()=>{
      if(!editing){
        if(!validEndpoint(host,port)||!username.trim()||!name.trim()||(remember&&!password))return;
        const expected=knownKey(profiles,host,port)??(confirmedKey?pin:null);
        if(!expected){
          const value=await invoke<string>('ssh_fingerprint',{endpoint:{host:host.trim(),port,authorized:true}});
          if(visibleRef.current)setObserved({host:host.trim(),port,fingerprint:value});
          return;
        }
        try{
          const saved=await profileApi.create({name,host:host.trim(),port,username:username.trim(),fingerprint:expected,verified:true,rememberPassword:remember,authMethod:auth,password:remember?password:null});
          select(saved);setNotice(tr('Профиль сохранён.','Profile saved.'));
        }finally{setPassword('');setObserved(null);await refresh();}
      }else{
        try{
          const saved=await profileApi.update(editing,name,auth==='key'?(current?.rememberPassword?'remove':'keep'):mode,auth,auth==='password'&&mode==='replace'?password:null);
          select(saved);setNotice(tr('Профиль сохранён.','Profile saved.'));
        }finally{setPassword('');await refresh();}
      }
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
      <input aria-label={tr('Поиск подключений','Search connections')} placeholder={tr('Имя, IP или логин','Name, IP or username')} value={query} onChange={e=>setQuery(e.target.value)}/>
      {profiles.filter(p=>[p.name,p.host,p.username,String(p.port)].some(value=>value.toLowerCase().includes(query.trim().toLowerCase()))).map(p=><button key={p.id} className={editing===p.id?'selected':''} disabled={pending} onClick={()=>select(p)}><strong>{p.name}</strong><small>{p.username}@{p.host}:{p.port}</small><small>{p.rememberPassword?tr('Пароль сохранён','Password saved'):p.authMethod==='key'?tr('SSH-ключ при входе','SSH key at login'):tr('Пароль при входе','Password at login')}</small></button>)}
      {!profiles.length&&<p className="muted">{tr('Нет сохранённых подключений','No saved connections')}</p>}
    </div><form className="scan-form profile-editor" onSubmit={e=>{e.preventDefault();void save();}}>
      <h2>{current?tr('Редактировать профиль','Edit profile'):tr('Новое подключение','New connection')}</h2>
      <label>{tr('Название подключения','Connection name')}<input required maxLength={128} value={name} disabled={pending} onChange={e=>setName(e.target.value)} placeholder={tr('Например: тестовый Debian','For example: test Debian')}/></label>
      <div className="remote-fields"><label>{tr('IP сервера','Server IP')}<input required maxLength={64} value={host} disabled={pending||!!editing} onChange={e=>{setHost(e.target.value);endpointChanged();}}/></label><label>{tr('Порт','Port')}<input type="number" min={1} max={65535} value={port} disabled={pending||!!editing} onChange={e=>{setPort(Number(e.target.value));endpointChanged();}}/></label><label>{tr('Логин','Username')}<input required maxLength={128} value={username} disabled={pending||!!editing} onChange={e=>setUsername(e.target.value)}/></label></div>
      {editing&&<div className="remote-pin"><small>{tr('Сохранённый ключ сервера','Saved server key')}</small><code>{fingerprint}</code></div>}
      {!editing?<><p className="muted">{tr('Сохранение нового подключения запрашивает ключ указанного сервера. Подтвердите право доступа и сверку ключа перед сохранением.','Saving a new connection requests the selected server key. Confirm authorization and verify the key before saving.')}</p>
      <label>{tr('Способ входа','Authentication')}<select value={auth} disabled={pending} onChange={e=>{setAuth(e.target.value==='key'?'key':'password');setRemember(false);setPassword('');}}><option value="password">{tr('Пароль','Password')}</option><option value="key">{tr('Приватный SSH-ключ','Private SSH key')}</option></select></label>{auth==='key'?<p className="muted">{tr('Ключ и парольную фразу выберите при подключении. Секреты ключа не сохраняются.','Select the key and passphrase at connection time. Key secrets are not saved.')}</p>:<label className="check"><input type="checkbox" checked={remember} disabled={pending} onChange={e=>{setRemember(e.target.checked);if(!e.target.checked)setPassword('');}}/>{tr('Сохранить пароль в Windows','Save password in Windows')}</label>}</>:<>
      <p className="muted">{tr('Для смены адреса, порта, логина или ключа создайте новый проверенный профиль.','Create a new verified profile to change host, port, username or key.')}</p>
      <label>{tr('Способ входа','Authentication')}<select value={auth} disabled={pending} onChange={e=>{setAuth(e.target.value==='key'?'key':'password');setMode('keep');setPassword('');}}><option value="password">{tr('Пароль','Password')}</option><option value="key">{tr('Приватный SSH-ключ','Private SSH key')}</option></select></label>
      {auth==='key'?<p className="muted">{current?.rememberPassword?tr('При сохранении профиля сохранённый пароль будет удалён из Windows.','Saving this profile removes its saved Windows password.'):tr('Ключ выбирается при подключении.','Select the key when connecting.')}</p>:<label>{tr('Пароль','Password')}<select value={mode} disabled={pending} onChange={e=>{setMode(e.target.value as PasswordMode);setPassword('');}}><option value="keep">{tr('Оставить как есть','Keep unchanged')}</option><option value="replace">{tr('Сохранить новый пароль','Save new password')}</option><option value="remove">{tr('Удалить сохранённый пароль','Remove saved password')}</option></select></label>}</>}
      {(!editing&&remember||editing&&auth==='password'&&mode==='replace')&&<label>{tr('Новый пароль','New password')}<input type="password" required maxLength={512} value={password} autoComplete="off" disabled={pending} onChange={e=>setPassword(e.target.value)}/></label>}
      <div className="actions"><button className="primary" disabled={!ready||pending||!name.trim()||!!pin||(!editing&&(!validEndpoint(host,port)||!username.trim()))||((!editing&&remember||!!editing&&auth==='password'&&mode==='replace')&&!password)}>{tr('Сохранить','Save')}</button>{editing&&<button type="button" disabled={pending||!current} onClick={()=>{setPassword('');launch(editing);}}>{tr('Открыть подключение','Open connection')}</button>}</div>
      {pin&&!editing&&<div className="remote-pin" role="alert"><strong>{tr('Подтвердите ключ сервера','Confirm server key')}</strong><p>{host.trim()}:{port}</p><code>{pin}</code><p>{tr('Сравните с доверенным источником. Сохранение профиля не проверяет пароль.','Compare with a trusted source. Saving the profile does not test the password.')}</p><div className="actions"><button type="button" className="primary" disabled={pending||remember&&!password} onClick={()=>void save(true)}>{tr('Ключ проверен — сохранить','Key verified — save')}</button><button type="button" disabled={pending} onClick={()=>{setObserved(null);setPassword('');}}>{tr('Отмена','Cancel')}</button></div></div>}
      {editing&&<><label className="check"><input type="checkbox" checked={confirmDelete} disabled={pending} onChange={e=>setConfirmDelete(e.target.checked)}/>{tr('Удалить профиль и его пароль','Delete profile and its password')}</label><button type="button" disabled={pending||!confirmDelete} onClick={()=>void remove()}>{tr('Удалить','Delete')}</button></>}
      {notice&&<p role="status" className="muted">{notice}</p>}{error&&<p className="error" role="alert">{error}</p>}
    </form></div>
  </section>;
}
