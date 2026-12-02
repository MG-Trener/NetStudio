import {useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {errorText} from './ipc';
type RecordType='A'|'AAAA'|'PTR';
type Response={query:string;server:string;source:string;status:string;records:{name:string;ttl:number;kind:string;value:string}[];truncated:boolean};
type Props={ready:boolean;tr:(ru:string,en:string)=>string};
export function DnsPanel({ready,tr}:Props){
  const [server,setServer]=useState('');
  const [name,setName]=useState('');
  const [recordType,setRecordType]=useState<RecordType>('A');
  const [authorized,setAuthorized]=useState(false);
  const [pending,setPending]=useState(false);
  const [result,setResult]=useState<Response|null>(null);
  const [error,setError]=useState('');
  function changed(){setAuthorized(false);setResult(null);setError('');}
  async function run(){
    setPending(true);setResult(null);setError('');
    try{
      setResult(await invoke<Response>('dns_lookup',{request:{name:name.trim(),server:server.trim(),recordType,authorized}}));setAuthorized(false);
    }catch(e){setError(errorText(e));}finally{setPending(false);}
  }
  return <section className="panel"><h2>DNS Lookup</h2><p className="muted">{tr('Запрос A/AAAA/PTR к выбранному DNS-серверу. Публичный сервер по умолчанию отсутствует. Запрос может выйти за пределы локальной сети, если это допускает выбранный резолвер.','A/AAAA/PTR lookup against the chosen DNS resolver. No default public server. The selected resolver may forward queries beyond your LAN.')}</p>
    <form className="scan-form" onSubmit={e=>{e.preventDefault();void run();}}>
      <label>{tr('DNS-сервер (IP)','DNS server (IP)')}<input value={server} onChange={e=>{setServer(e.target.value);changed();}} placeholder={tr('Введите адрес своего DNS','Enter your DNS address')} required maxLength={64} disabled={pending}/></label>
      <label>{tr('Тип записи','Record type')}<select value={recordType} disabled={pending} onChange={e=>{setRecordType(e.target.value as RecordType);changed();}}><option>A</option><option>AAAA</option><option>PTR</option></select></label>
      <label>{recordType==='PTR'?tr('IP-адрес для обратного поиска','IP address for reverse lookup'):tr('Домен (ASCII / Punycode)','Domain (ASCII / Punycode)')}<input value={name} onChange={e=>{setName(e.target.value);changed();}} placeholder={recordType==='PTR'?'192.0.2.1':'host.example.test'} required maxLength={254} disabled={pending} spellCheck={false}/></label>
      <label className="check"><input type="checkbox" checked={authorized} disabled={pending} onChange={e=>setAuthorized(e.target.checked)}/>{tr('Разрешаю этот запрос к указанному серверу.','I authorize this query to the specified server.')}</label>
      <button className="primary" disabled={!ready||pending||!authorized}>{pending?tr('Запрос…','Querying…'):tr('Выполнить запрос','Run lookup')}</button>
    </form>
    {error&&<p className="error" role="alert">{error}</p>}
    {result&&<><p className="job-line"><strong>{result.status}</strong><span>{result.records.length} {tr('записей','records')}</span></p><p className="muted">{result.query} · {result.server} · {result.source}</p>
      <div className="table-scroll"><table><thead><tr><th>{tr('Имя','Name')}</th><th>{tr('Тип','Type')}</th><th>TTL, s</th><th>{tr('Значение','Value')}</th></tr></thead><tbody>{result.records.map((record,i)=><tr key={i}><td>{record.name}</td><td>{record.kind}</td><td>{record.ttl}</td><td className="mono">{record.value}</td></tr>)}</tbody></table></div>
      {!result.records.length&&<p className="muted">{tr('Нет доступных записей. Проверьте статус запроса.','No records available. Check the query status.')}</p>}
      {result.truncated&&<p className="muted">{tr('Показаны первые 256 записей.','Showing the first 256 records.')}</p>}
    </>}
  </section>;
}
