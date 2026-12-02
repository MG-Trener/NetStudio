import {useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';

type Entry={name:string;kind:'file'|'directory'|'other';size:number|null};
type Reply={state:string;connected:boolean;directory:string|null;entries:Entry[];rawListing:string|null;limited:boolean;transferred:number|null;uniqueName:string|null};
type Request={action:'connect';host:string;port:number;username:string;password:string;authorized:boolean;cleartext:boolean}|{action:'list'|'disconnect'}|{action:'cwd';path:string}|{action:'download';path:string;destination:string}|{action:'upload';data:string};
type Props={ready:boolean;tr:(ru:string,en:string)=>string};
const FILE_LIMIT=8*1024*1024;
function encode(file:File):Promise<string>{
  return new Promise((resolve,reject)=>{
    const reader=new FileReader();
    reader.onerror=()=>reject(new Error('Local file read failed'));
    reader.onabort=()=>reject(new Error('Local file read cancelled'));
    reader.onload=()=>{
      if(typeof reader.result!=='string'||!reader.result.includes(',')){reject(new Error('Invalid file encoding'));return;}
      resolve(reader.result.slice(reader.result.indexOf(',')+1));
    };
    reader.readAsDataURL(file);
  });
}
export function FtpPanel({ready,tr}:Props){
  const [host,setHost]=useState('');
  const [port,setPort]=useState('21');
  const [username,setUsername]=useState('');
  const [password,setPassword]=useState('');
  const [consent,setConsent]=useState(false);
  const [connected,setConnected]=useState(false);
  const [listing,setListing]=useState<Reply|null>(null);
  const [path,setPath]=useState('');
  const [destination,setDestination]=useState('');
  const [upload,setUpload]=useState<File|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [notice,setNotice]=useState('');
  const [query,setQuery]=useState('');
  const running=useRef(false);
  const cancelRequested=useRef(false);
  const sentToBackend=useRef(false);
  const uploadInput=useRef<HTMLInputElement>(null);
  const portValid=/^\d+$/.test(port)&&Number(port)>=1&&Number(port)<=65535;
  async function run(make:()=>Request|Promise<Request>){
    if(!ready||running.current)return;
    running.current=true;cancelRequested.current=false;sentToBackend.current=false;setPending(true);setError('');setNotice('');
    let sent=false;
    try{
      const request=await make();
      if(cancelRequested.current){setNotice(tr('Операция отменена до передачи данных.','Operation cancelled before transfer.'));return;}
      sent=true;sentToBackend.current=true;
      const result=await invoke<Reply>('ftp_action',{request});
      setConnected(result.connected);
      if(request.action==='connect'||request.action==='list'||request.action==='cwd'){
        setListing(result);setPath('');setQuery('');
      }else if(request.action==='disconnect'){
        setListing(null);setPath('');setUpload(null);setDestination('');setConsent(false);
        if(uploadInput.current)uploadInput.current.value='';
      }else if(request.action==='download'){
        setNotice(tr('Файл сохранён без перезаписи. Байт: ','File saved without replacement. Bytes: ')+(result.transferred??0));
      }else{
        setNotice(tr('Загрузка завершена. Байт: ','Upload completed. Bytes: ')+(result.transferred??0)+' · '+(result.uniqueName??tr('Имя назначено сервером; обновите каталог.','Server assigned the name; refresh directory.')));
        setUpload(null);
        if(uploadInput.current)uploadInput.current.value='';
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
  const rows=listing?.entries.filter(e=>e.name.toLowerCase().includes(query.toLowerCase())).sort((a,b)=>(a.kind==='directory'?0:1)-(b.kind==='directory'?0:1)||a.name.localeCompare(b.name))??[];
  return <section className="panel">
    <h2>FTP Client</h2>
    <p className="error">{tr('Обычный FTP: пароль, команды и файлы передаются без шифрования. Используйте только в доверенной изолированной сети. Для защищённого соединения используйте SSH/SFTP.','Plain FTP sends passwords, commands and files without encryption. Use only on a trusted isolated network. For encrypted connections use SSH/SFTP.')}</p>
    <form onSubmit={e=>{e.preventDefault();if(connected||pending||!host.trim()||!portValid||!username||!consent)return;void run(()=>({action:'connect',host:host.trim(),port:Number(port),username,password,authorized:consent,cleartext:consent}));}}>
      <div className="form-row">
        <label>{tr('IP сервера','Server IP')}<input value={host} maxLength={64} disabled={pending||connected} onChange={e=>{setHost(e.target.value);setConsent(false);}} placeholder="192.0.2.10"/></label>
        <label>{tr('Порт','Port')}<input value={port} maxLength={5} inputMode="numeric" disabled={pending||connected} onChange={e=>{setPort(e.target.value);setConsent(false);}}/></label>
        <label>{tr('Пользователь','Username')}<input value={username} maxLength={256} autoComplete="off" disabled={pending||connected} onChange={e=>{setUsername(e.target.value);setConsent(false);}}/></label>
        <label>{tr('Пароль','Password')}<input type="password" value={password} maxLength={1024} autoComplete="new-password" disabled={pending||connected} onChange={e=>setPassword(e.target.value)}/></label>
      </div>
      <label className="check"><input type="checkbox" checked={consent} disabled={pending||connected} onChange={e=>setConsent(e.target.checked)}/>{tr('Сервер разрешён для работы, понимаю риск незашифрованного FTP','I am authorized to access this server and accept unencrypted FTP risk')}</label>
      <div className="actions">
        <button className="primary" disabled={!ready||pending||connected||!host.trim()||!portValid||!username||!consent}>{tr('Подключиться','Connect')}</button>
        <button type="button" disabled={!connected||pending} onClick={()=>void run(()=>({action:'disconnect'}))}>{tr('Отключиться','Disconnect')}</button>
        <button type="button" disabled={!pending} onClick={cancel}>{tr('Отменить операцию','Cancel operation')}</button>
      </div>
    </form>
    <p role="status">{pending?tr('Операция выполняется…','Working…'):connected?tr('FTP подключён · пассивный режим','FTP connected · passive mode'):tr('Нет подключения','Disconnected')}</p>
    {error&&<p className="error" role="alert">{error} {tr('При ошибке соединение закрывается; проверьте результат передачи перед повтором.','Errors close the session; verify transfer outcome before retrying.')}</p>}
    {notice&&<p role="status">{notice}</p>}
    {connected&&<>
      <h3>{tr('Удалённые файлы','Remote files')}</h3>
      <p className="mono">{listing?.directory??tr('Путь не определён','Path unavailable')}</p>
      <div className="actions">
        <button disabled={pending} onClick={()=>void run(()=>({action:'cwd',path:'..'}))}>↑ {tr('Вверх','Up')}</button>
        <button disabled={pending} onClick={()=>void run(()=>({action:'list'}))}>{tr('Обновить','Refresh')}</button>
      </div>
      <label>{tr('Поиск в каталоге','Filter directory')}<input value={query} maxLength={128} onChange={e=>setQuery(e.target.value)}/></label>
      {listing?.limited&&<p className="muted">{tr('Список ограничен или содержит неподдерживаемые имена.','Listing is limited or contains unsupported names.')}</p>}
      {listing?.rawListing!=null?<><p className="muted">{tr('Сервер не поддерживает MLSD. Показан исходный LIST; введите путь вручную.','Server does not support MLSD. Raw LIST is shown; enter path manually.')}</p><pre style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere',maxHeight:'24rem',overflow:'auto'}}>{listing.rawListing}</pre></>:<div className="table-scroll"><table><thead><tr><th>{tr('Имя','Name')}</th><th>{tr('Тип','Type')}</th><th>{tr('Размер','Size')}</th></tr></thead><tbody>{rows.map((row,i)=><tr key={i}><td><button className="remote-file" disabled={pending||row.kind==='other'} onClick={()=>row.kind==='directory'?void run(()=>({action:'cwd',path:row.name})):setPath(row.name)}>{row.name}</button></td><td>{row.kind==='directory'?tr('Папка','Folder'):row.kind==='file'?tr('Файл','File'):tr('Другое','Other')}</td><td>{row.size??'—'}</td></tr>)}</tbody></table></div>}
      <div className="form-row"><label>{tr('Удалённый путь','Remote path')}<input value={path} maxLength={2048} disabled={pending} onChange={e=>setPath(e.target.value)}/></label><button disabled={!path||pending} onClick={()=>void run(()=>({action:'cwd',path}))}>{tr('Открыть каталог','Open directory')}</button></div>
      <h3>{tr('Скачать файл','Download file')}</h3>
      <label>{tr('Локальный полный путь назначения (до 8 МиБ, без перезаписи)','Full local destination path (up to 8 MiB, no replacement)')}<input value={destination} maxLength={4096} disabled={pending} onChange={e=>setDestination(e.target.value)} placeholder="C:\Users\user\Downloads\file.txt"/></label>
      <button className="primary" disabled={!path||!destination||pending} onClick={()=>void run(()=>({action:'download',path,destination}))}>{tr('Скачать выбранный файл','Download selected file')}</button>
      <h3>{tr('Загрузить файл на сервер','Upload file to server')}</h3>
      <label>{tr('Локальный файл (до 8 МиБ)','Local file (up to 8 MiB)')}<input ref={uploadInput} type="file" disabled={pending} onChange={e=>setUpload(e.target.files?.[0]??null)}/></label>
      <p className="muted">{tr('Загрузка STOU: сервер создаёт уникальное имя в текущем каталоге. Исходное имя не сохраняется гарантированно. Перезапись через STOR отключена.','STOU upload: the server generates a unique name in the current directory. Original filename is not guaranteed. STOR replacement is disabled.')}</p>
      <button className="primary" disabled={!upload||upload.size>FILE_LIMIT||pending} onClick={()=>void run(async()=>{if(!upload||upload.size>FILE_LIMIT)throw new Error('File exceeds 8 MiB');return {action:'upload',data:await encode(upload)};})}>{tr('Загрузить с уникальным именем','Upload with unique name')}</button>
    </>}
  </section>;
}
