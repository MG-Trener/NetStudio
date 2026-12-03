import {useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
type Summary={domain:string|null;network:string|null;handle:string|null;country:string|null;registration:string|null;expiration:string|null;lastChanged:string|null;nameservers:string[];status:string[]};
type Response={target:string;status:string;source:string|null;fetchedAt:number|null;expiresAt:number|null;summary:Summary|null};
type Props={ready:boolean;tr:(ru:string,en:string)=>string};
export function WhoisPanel({ready,tr}:Props){
  const [target,setTarget]=useState(''),[online,setOnline]=useState(false),[raw,setRaw]=useState('');
  const [result,setResult]=useState<Response|null>(null),[pending,setPending]=useState(false),[error,setError]=useState('');
  const gate=useRef(false);
  async function run(imported=false){
    if(!ready||gate.current||!target.trim())return;
    gate.current=true;setPending(true);setError('');setResult(null);
    try{
      const value=imported?await invoke<Response>('whois_import',{target:target.trim(),raw}):
        await invoke<Response>('whois_lookup',{target:target.trim(),online});
      setResult(value);if(imported)setRaw('');
    }catch(e){setError(errorText(e));}finally{setPending(false);setOnline(false);gate.current=false;}
  }
  const labels:Record<string,string>={
    no_data:tr('Нет локальных данных','No local data'),local_only:tr('Локальный или специальный адрес','Local or special-use target'),
    cached:tr('Данные кэша','Cached data'),stale:tr('Устаревшие или импортированные данные','Stale or imported data'),
    online:tr('Получен ответ WHOIS','WHOIS response received'),imported:tr('Импортировано, источник не проверен','Imported, source unverified'),
    no_supported_registry:tr('Нет поддерживаемого WHOIS-сервера в ответе IANA','No supported WHOIS registry in IANA response'),
    no_parsed_data:tr('Нет распознанных полей; это не подтверждает отсутствие регистрации','No recognized fields; does not prove absence of registration')
  };
  return <div className="adapt-section">
    <h3>{tr('Классический WHOIS (TCP/43)','Classic WHOIS (TCP/43)')}</h3>
    <p className="muted">{tr('RDAP предпочтителен. WHOIS не шифруется и не подтверждает подлинность ответа. Поддерживается ограниченный список реестров. По умолчанию только локальный кэш.','RDAP is preferred. WHOIS is unencrypted and does not authenticate replies. Limited registry list. Local cache by default.')}</p>
    <form onSubmit={e=>{e.preventDefault();void run();}}>
      <label>{tr('IP или домен','IP or domain')}<input required maxLength={254} value={target} disabled={pending} onChange={e=>{setTarget(e.target.value);setResult(null);setError('');setOnline(false);}}/></label>
      <label className="check"><input type="checkbox" checked={online} disabled={pending} onChange={e=>setOnline(e.target.checked)}/>{tr('Разрешить незашифрованный запрос к IANA и указанному ею поддерживаемому реестру','Authorize plaintext lookup to IANA and its supported registry referral')}</label>
      <button className="primary" disabled={!ready||pending}>{online?tr('Запросить WHOIS','Query WHOIS'):tr('Проверить кэш WHOIS','Check WHOIS cache')}</button>
    </form>
    <details><summary>{tr('Ручной импорт ответа','Manual response import')}</summary>
      <p className="muted">{tr('Вставьте текст ответа (до 256 КиБ). Импорт не выполняет сетевые запросы. Сохраняются только распознанные поля; источник и соответствие цели не проверяются. Заменяет запись WHOIS для этой цели.','Paste a response (up to 256 KiB). Import never queries the network. Only recognized fields are stored; source and target match are unverified. Replaces WHOIS cache entry for this target.')}</p>
      <textarea value={raw} maxLength={262144} disabled={pending} onChange={e=>setRaw(e.target.value)} rows={5}/>
      <button disabled={!ready||pending||!target.trim()||!raw.trim()} onClick={()=>void run(true)}>{tr('Импортировать','Import')}</button>
    </details>
    {pending&&<p role="status">{tr('Получение данных…','Loading…')}</p>}
    {error&&<p role="alert" className="error">{error}</p>}
    {result&&<><p role="status"><strong>{result.target}</strong> · {labels[result.status]??result.status}</p>
      {result.source&&<p className="muted">{tr('Источник:','Source:')} {result.source} · {result.fetchedAt===null?'—':new Date(result.fetchedAt*1000).toLocaleString()}</p>}
      {result.summary&&<dl className="results">{Object.entries({
        [tr('Домен','Domain')]:result.summary.domain,[tr('Сеть','Network')]:result.summary.network,
        [tr('Идентификатор','Handle')]:result.summary.handle,[tr('Страна регистрации','Registration country')]:result.summary.country,
        [tr('Регистрация','Registered')]:result.summary.registration,[tr('Окончание','Expires')]:result.summary.expiration,
        [tr('Изменение','Changed')]:result.summary.lastChanged,[tr('DNS-серверы','Nameservers')]:result.summary.nameservers.join(', '),
        [tr('Статусы','Statuses')]:result.summary.status.join(', ')
      }).map(([k,v])=><div key={k}><dt>{k}</dt><dd>{v||'—'}</dd></div>)}</dl>}
    </>}
  </div>;
}
