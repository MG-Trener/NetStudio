import {useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {ResultTable,TaskNotice} from './ui-common';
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
  const gate=useRef(false);
  function changed(){setAuthorized(false);setResult(null);setError('');}
  async function run(){
    if(!ready||!authorized||gate.current)return;
    gate.current=true;setPending(true);setResult(null);setError('');
    try{
      setResult(await invoke<Response>('dns_lookup',{request:{name:name.trim(),server:server.trim(),recordType,authorized}}));setAuthorized(false);
    }catch(e){setError(errorText(e));}finally{gate.current=false;setPending(false);setAuthorized(false);}
  }
  return <section className="panel network-tool"><h2>DNS Lookup</h2><p className="muted">{tr('Запрос A/AAAA/PTR к выбранному DNS-серверу. Публичный сервер по умолчанию отсутствует. Запрос может выйти за пределы локальной сети, если это допускает выбранный резолвер.','A/AAAA/PTR lookup against the chosen DNS resolver. No default public server. The selected resolver may forward queries beyond your LAN.')}</p>
    <form className="scan-form" onSubmit={e=>{e.preventDefault();void run();}}>
      <label>{tr('DNS-сервер (IP)','DNS server (IP)')}<input value={server} onChange={e=>{setServer(e.target.value);changed();}} placeholder={tr('Введите адрес своего DNS','Enter your DNS address')} required maxLength={64} disabled={pending}/></label>
      <label>{tr('Тип записи','Record type')}<select value={recordType} disabled={pending} onChange={e=>{setRecordType(e.target.value as RecordType);changed();}}><option>A</option><option>AAAA</option><option>PTR</option></select></label>
      <label>{recordType==='PTR'?tr('IP-адрес для обратного поиска','IP address for reverse lookup'):tr('Домен (ASCII / Punycode)','Domain (ASCII / Punycode)')}<input value={name} onChange={e=>{setName(e.target.value);changed();}} placeholder={recordType==='PTR'?'192.0.2.1':'host.example.test'} required maxLength={254} disabled={pending} spellCheck={false}/></label>
      <label className="check"><input type="checkbox" checked={authorized} disabled={pending} onChange={e=>setAuthorized(e.target.checked)}/>{tr('Разрешаю этот запрос к указанному серверу.','I authorize this query to the specified server.')}</label>
      <button className="primary" disabled={!ready||pending||!authorized}>{pending?tr('Запрос…','Querying…'):tr('Выполнить запрос','Run lookup')}</button>
    </form>
    <TaskNotice tr={tr} pending={pending} state={result?'completed':error?'failed':undefined}/>
    {error&&<p className="error" role="alert">{error}</p>}
    {result&&<><p className="job-line"><strong>{result.status}</strong><span>{result.records.length} {tr('записей','records')}</span></p><p className="muted">{result.query} · {result.server} · {result.source}</p>
      <ResultTable tr={tr} label={tr('DNS-записи','DNS records')} scope="all" headers={[tr('Имя','Name'),tr('Тип','Type'),'TTL, s',tr('Значение','Value')]} rows={result.records.map(r=>[r.name,r.kind,r.ttl,r.value])} cellClass={(_,column)=>column===3?'mono':undefined}/>
      {!result.records.length&&<p className="muted">{tr('Нет доступных записей. Проверьте статус запроса.','No records available. Check the query status.')}</p>}
      {result.truncated&&<p className="muted">{tr('Показаны первые 256 записей.','Showing the first 256 records.')}</p>}
    </>}
  </section>;
}
