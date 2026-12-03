import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {ResultTable,TaskProgress,TaskNotice} from './ui-common';
import {errorText} from './ipc';
import {subnetPreview} from './validation';
type Status='reply'|'timeout'|'unreachable'|'no_reply'|'error';
type Row={ip:string;result:{status:Status;rttMs:number|null}};
type Snapshot={id:string;cidr:string;total:number;state:string;rows:Row[]};
type Props={ready:boolean;tr:(ru:string,en:string)=>string;visible:boolean;busy:boolean;onBusy:(value:boolean)=>void;openAdapt:()=>void};
const active=(job:Snapshot|null)=>!!job&&['running','cancelling'].includes(job.state);
export function SubnetPing({ready,tr,visible,busy,onBusy,openAdapt}:Props){
  const [cidr,setCidr]=useState('192.168.50.0/24');
  const [job,setJob]=useState<Snapshot|null>(null);
  const [pending,setPending]=useState(false);
  const [stopping,setStopping]=useState(false);
  const [recovering,setRecovering]=useState(false);
  const preview=subnetPreview(cidr);
  const [error,setError]=useState('');
  const [filter,setFilter]=useState('all');
  const gate=useRef(false);
  const currentBusy=useRef(onBusy);currentBusy.current=onBusy;
  const reading=useRef(false);
  const generation=useRef(0);
  const [refresh,setRefresh]=useState(0);
  useEffect(()=>{
    if(!ready)return;
    let disposed=false,timer:number|undefined;
    const schedule=(delay:number)=>{if(!disposed)timer=window.setTimeout(()=>void poll(),delay);};
    async function poll(){
      if(disposed)return;
      if(gate.current||reading.current){schedule(100);return;}
      reading.current=true;
      const version=generation.current;
      try{
        const value=await invoke<Snapshot|null>('subnet_ping_get');
        if(!disposed&&version===generation.current){
          setJob(value);setRecovering(false);currentBusy.current(active(value));
          if(active(value))schedule(visible?600:1500);
        }else if(!disposed)schedule(100);
      }catch(e){if(!disposed&&version===generation.current){setError(errorText(e));setRecovering(true);currentBusy.current(true);schedule(2000);}else if(!disposed)schedule(100);}
      finally{reading.current=false;}
    }
    void poll();return()=>{disposed=true;if(timer!==undefined)window.clearTimeout(timer);};
  },[ready,visible,refresh]);
  async function start(){
    if(!ready||!visible||busy||recovering||!preview||gate.current||active(job))return;
    gate.current=true;generation.current++;setPending(true);setError('');onBusy(true);
    try{
      await invoke('subnet_ping_start',{request:{cidr:cidr.trim(),authorized:true}});
      const value=await invoke<Snapshot|null>('subnet_ping_get');
      setJob(value);currentBusy.current(active(value));
    }catch(e){setError(errorText(e));setRecovering(true);}
    finally{gate.current=false;setPending(false);setRefresh(v=>v+1);}
  }
  async function stop(){
    if(!job||!active(job)||gate.current)return;
    gate.current=true;generation.current++;setStopping(true);setError('');
    try{
      await invoke('subnet_ping_cancel',{id:job.id});
      const value=await invoke<Snapshot|null>('subnet_ping_get');
      setJob(value);currentBusy.current(active(value));
    }catch(e){setError(errorText(e));setRecovering(true);currentBusy.current(true);}
    finally{gate.current=false;setStopping(false);setRefresh(v=>v+1);}
  }
  const names:Record<Status,string>={reply:tr('Отвечает','Responds'),timeout:tr('Нет ответа','No reply'),unreachable:tr('Недостижим','Unreachable'),no_reply:tr('Нет ответа','No reply'),error:tr('Ошибка проверки','Probe error')};
  const sorted=[...(job?.rows??[])].sort((a,b)=>Number(a.ip.split('.').at(-1))-Number(b.ip.split('.').at(-1)));
  const rows=sorted.filter(row=>filter==='all'||(filter==='reply'?row.result.status==='reply':filter==='unconfirmed'?['timeout','no_reply'].includes(row.result.status):['unreachable','error'].includes(row.result.status)));
  const replies=sorted.filter(row=>row.result.status==='reply').length;
  const unanswered=sorted.filter(row=>['timeout','no_reply'].includes(row.result.status)).length;
  const locked=pending||stopping||recovering||active(job)||busy;
  return <section className="panel subnet-discovery network-tool">
    <h2>{tr('Поиск устройств в подсети (Ping)','Subnet discovery (Ping)')}</h2>
    <p className="muted">{tr('Проверьте только свою или разрешённую частную подсеть IPv4 /24–/30. Например 192.168.50.0/24. Не отвечающий IP — кандидат для дополнительной проверки, не гарантированно свободный адрес.','Probe only your own or authorized private IPv4 /24–/30 subnet, e.g. 192.168.50.0/24. No reply indicates a candidate for further verification, not a confirmed free address.')}</p>
    <form className="form-row" onSubmit={e=>{e.preventDefault();void start();}}><label title={tr('Сеть и длина маски; адреса сети и broadcast исключаются','Network and prefix; network and broadcast excluded')}>{tr('Подсеть IPv4','IPv4 subnet')}<input value={cidr} onChange={e=>setCidr(e.target.value)} required maxLength={32} disabled={locked}/></label><button className="primary" title={tr('Проверить ICMP до 254 адресов','Probe up to 254 addresses by ICMP')} disabled={!ready||locked||!preview}>{tr('Найти устройства','Discover devices')}</button><button type="button" disabled={pending||stopping||job?.state!=='running'} onClick={()=>void stop()}>{stopping?tr('Остановка…','Stopping…'):tr('Остановить','Stop')}</button></form>
    <div className="network-preview">{preview?<><strong className="mono">{preview.network}</strong><span className="mono">{preview.first} – {preview.last}</span><span>{preview.total} {tr('адресов для проверки','addresses to probe')}</span></>:<span className="field-error">{tr('Введите частный IPv4 с префиксом /24–/30.','Enter a private IPv4 with prefix /24–/30.')}</span>}</div>
    <TaskNotice tr={tr} pending={pending} stopping={stopping} recovering={recovering} state={job?.state}/>
    {job&&<><div className="job-line"><strong>{job.cidr}</strong><span>{job.rows.length}/{job.total} · {({running:tr('Проверка','Running'),cancelling:tr('Отмена','Cancelling'),completed:tr('Завершено','Completed'),cancelled:tr('Отменено','Cancelled'),failed:tr('Ошибка','Failed')} as Record<string,string>)[job.state]??job.state}</span></div><TaskProgress total={job.total} value={job.rows.length} tr={tr} label={tr("Прогресс поиска устройств","Discovery progress")}/><div className="adapt-facts"><div><small>{tr('Отвечают','Responding')}</small><strong>{replies}</strong></div><div><small>{tr('Без ответа — занятость неизвестна','No reply — occupancy unknown')}</small><strong>{unanswered}</strong></div><div><small>{tr('Недостижимы / ошибки','Unreachable / errors')}</small><strong>{job.rows.length-replies-unanswered}</strong></div><div><small>{tr('Ещё не проверены','Not yet checked')}</small><strong>{Math.max(0,job.total-job.rows.length)}</strong></div></div><select aria-label={tr('Фильтр адресов','Address filter')} value={filter} onChange={e=>setFilter(e.target.value)}><option value="all">{tr('Все адреса','All addresses')}</option><option value="reply">{tr('Отвечают','Responding')}</option><option value="unconfirmed">{tr('Нет ответа — кандидаты','No reply — candidates')}</option><option value="error">{tr('Недостижимы / ошибки','Unreachable / errors')}</option></select><ResultTable tr={tr} label={tr('Адреса подсети','Subnet addresses')} scope="all" headers={['IP',tr('Результат','Result'),'RTT, ms']} rows={rows.map(row=>[row.ip,names[row.result.status],row.result.rttMs])}/><p className="muted">{tr('Проверьте кандидатов по ARP, DHCP/IPAM и локальной конфигурации. ICMP может быть заблокирован. Не назначайте адрес автоматически.','Verify candidates via ARP, DHCP/IPAM and local configuration. ICMP may be blocked. Never assign an address automatically.')}</p></>}
    <button type="button" title={tr('Проверить MAC-адреса в локальной сети и подобрать кандидата','Check local MAC addresses and find candidates')} onClick={openAdapt}>{tr('Расширенная проверка ARP + Ping и подбор IP','Advanced ARP + Ping and IP candidates')}</button>
    {error&&<p className="error" role="alert">{error}</p>}
  </section>;
}
