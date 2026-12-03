import {useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {WhoisPanel} from './whois-panel';
type Summary={handle:string|null;name:string|null;objectClass:string|null;country:string|null;startAddress:string|null;endAddress:string|null;domain:string|null;status:string[];registration:string|null;expiration:string|null;lastChanged:string|null;nameservers:string[]};
type Response={target:string;status:'no_data'|'local_only'|'cached'|'stale'|'online'|'no_rdap_service';source:string|null;fetchedAt:number|null;expiresAt:number|null;summary:Summary|null};
type Props={ready:boolean;tr:(ru:string,en:string)=>string};
export function RdapPanel({ready,tr}:Props){
  const [target,setTarget]=useState('');
  const [online,setOnline]=useState(false);
  const [result,setResult]=useState<Response|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const messages:Record<Response['status'],string>={
    no_rdap_service:tr('Для этого домена или IP в реестре IANA нет подходящего HTTPS RDAP-сервера. Это не означает, что домен не зарегистрирован. Можно отдельно запросить классический WHOIS ниже.','No eligible HTTPS RDAP service is listed in IANA for this target. This does not mean the domain is unregistered. Classic WHOIS can be requested separately below.'),
    no_data:tr('Нет доступных данных в локальном кэше.','No data available in local cache.'),
    local_only:tr('Частный, специальный или локальный адрес/домен: внешний запрос не нужен.','Private, special-use or local address/domain: no external lookup needed.'),
    cached:tr('Актуальные данные локального кэша.','Fresh local cache data.'),
    stale:tr('Устаревшие данные кэша.','Stale cached data.'),
    online:tr('Данные получены от RDAP-сервера.','Data received from RDAP service.')
  };
  async function run(){
    setPending(true);setResult(null);setError('');
    try{setResult(await invoke<Response>('rdap_lookup',{target:target.trim(),online}));}
    catch(e){setError(errorText(e));}finally{setOnline(false);setPending(false);}
  }
  const date=(seconds:number|null)=>seconds===null?'—':new Date(seconds*1000).toLocaleString();
  return <section className="panel"><h2>WHOIS / RDAP</h2>
    <p className="muted">{tr('Регистрационные данные IP или домена. По умолчанию только локальный кэш. RDAP не определяет владельца устройства в локальной сети.','IP or domain registration data. Local cache only by default. RDAP does not identify the owner of a local device.')}</p>
    <form className="scan-form" onSubmit={e=>{e.preventDefault();void run();}}>
      <label>{tr('IP или домен (ASCII / Punycode)','IP or domain (ASCII / Punycode)')}<input value={target} required maxLength={254} disabled={pending} spellCheck={false} onChange={e=>{setTarget(e.target.value);setOnline(false);setResult(null);setError('');}} placeholder="192.168.50.3"/></label>
      <label className="check"><input type="checkbox" checked={online} disabled={pending} onChange={e=>setOnline(e.target.checked)}/>{tr('Разрешить HTTPS-запрос к IANA и RDAP-серверу (для .kz — возможен KazNIC).','Authorize HTTPS to IANA and the RDAP server (KazNIC may be used for .kz).')}</label>
      <button className="primary" disabled={!ready||pending}>{pending?tr('Получение…','Loading…'):online?tr('Запросить RDAP','Query RDAP'):tr('Проверить локально','Check locally')}</button>
    </form>
    {error&&<p className="error" role="alert">{error}</p>}
    {result&&<><p role="status"><strong>{result.target}</strong> · {messages[result.status]}</p>
      {result.status==='no_rdap_service'&&<p className="muted">IANA: {result.source}</p>}
      {result.summary&&<><p className="muted">{tr('Источник:','Source:')} <span className="mono">{result.source}</span></p><p className="muted">{tr('Получено:','Fetched:')} {date(result.fetchedAt)} · {tr('Актуально до:','Fresh until:')} {date(result.expiresAt)}</p>
        <dl className="results">{Object.entries(result.summary.objectClass==='domain'?{
          [tr('Домен','Domain')]:result.summary.domain,
          [tr('Дата регистрации','Registered')]:result.summary.registration,
          [tr('Дата окончания','Expires')]:result.summary.expiration,
          [tr('Последнее изменение','Last changed')]:result.summary.lastChanged,
          [tr('DNS-серверы','Nameservers')]:result.summary.nameservers.join(', '),
          [tr('Статусы','Statuses')]:result.summary.status.join(', '),
          [tr('Идентификатор','Handle')]:result.summary.handle
        }:{
          [tr('Идентификатор','Handle')]:result.summary.handle,
          [tr('Название','Name')]:result.summary.name,
          [tr('Страна регистрации','Registration country')]:result.summary.country,
          [tr('Начало диапазона','Range start')]:result.summary.startAddress,
          [tr('Конец диапазона','Range end')]:result.summary.endAddress,
          [tr('Статусы','Statuses')]:result.summary.status.join(', ')
        }).map(([key,value])=><div key={key}><dt>{key}</dt><dd>{value||'—'}</dd></div>)}</dl>
        <p className="muted">{tr('Поля регистрации не являются геолокацией устройства. Контактные карточки и ссылки не сохраняются.','Registration fields are not device geolocation. Contact cards and links are not stored.')}</p>
      </>}
    </>}
    <WhoisPanel ready={ready} tr={tr}/>
  </section>;
}
