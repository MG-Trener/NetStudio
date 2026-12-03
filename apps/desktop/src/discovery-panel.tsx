import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {TaskProgress,CopyTextButton} from './ui-common';
import {tableTsv} from './result-table-model';
import {errorText} from './ipc';

import {scopeFor,candidate as isCandidate,observed,ipOrder,type DiscoveryRow as Row,type DiscoverySource} from './discovery-model';
type Snapshot={id:string;state:string;source:string;index:number;cidr:string;total:number;rows:Row[];message:string|null};
type Props={index:number|null;sources:DiscoverySource[];candidateOptions:string[];ready:boolean;tr:(ru:string,en:string)=>string;chooseTarget:(ip:string)=>void};
const active=(s:Snapshot|null)=>!!s&&['running','cancelling'].includes(s.state);

export function DiscoveryPanel({index,sources,candidateOptions,ready,tr,chooseTarget}:Props){
  const [source,setSource]=useState('');
  const [cidr,setCidr]=useState('');
  const [mode,setMode]=useState<'scope'|'candidate'>('scope');
  const [candidate,setCandidate]=useState('');
  const [pending,setPending]=useState(false);
  const [job,setJob]=useState<Snapshot|null>(null);
  const [error,setError]=useState('');
  const [filter,setFilter]=useState<'all'|'known'|'candidate'|'unknown'>('all');
  const gate=useRef(false);
  const jobId=useRef('');
  const sourceInfo=sources.find(s=>s.ip===source)??sources[0];
  const selectedSource=sourceInfo?.ip??'';
  const scope=cidr.trim()||(sourceInfo?scopeFor(sourceInfo):'');
  const busy=pending||active(job);
  useEffect(()=>{
    let stopped=false;
    let timer:number|undefined;
    async function poll(){
      try{
        if(jobId.current){
          const value=await invoke<Snapshot|null>('discovery_get');
          if(!stopped&&value?.id===jobId.current){
            setJob(value);
            if(!active(value))jobId.current='';
          }
        }
      }catch(e){if(!stopped)setError(errorText(e));}
      finally{if(!stopped)timer=window.setTimeout(()=>void poll(),450);}
    }
    void poll();
    return()=>{stopped=true;if(timer!==undefined)window.clearTimeout(timer);};
  },[]);
  async function start(){
    if(!ready||gate.current||busy||index===null||!selectedSource||!scope)return;
    gate.current=true;setPending(true);setError('');
    try{
      const id=await invoke<string>('discovery_start',{request:{index,source:selectedSource,cidr:scope,candidate:mode==='candidate'?candidate.trim():null,authorized:true}});
      jobId.current=id;
      setJob({id,state:'running',source:selectedSource,index,cidr:scope,total:0,rows:[],message:null});
    }catch(e){setError(errorText(e));}finally{gate.current=false;setPending(false);}
  }
  async function cancel(){if(!jobId.current)return;try{await invoke('discovery_cancel',{id:jobId.current});}catch(e){setError(errorText(e));}}
  const states:Record<string,string>={running:tr('Обнаружение','Discovering'),cancelling:tr('Отмена','Cancelling'),completed:tr('Завершено','Completed'),cancelled:tr('Отменено','Cancelled'),limited:tr('Частичный результат','Partial result'),scope_changed:tr('Сетевая конфигурация изменилась или недоступна','Network scope changed or unavailable'),failed:tr('Ошибка','Failed')};
  const evidence:Record<string,string>={local_address:tr('Локальный IP','Local IP'),reserved_known:tr('Известный шлюз / DNS','Known gateway / DNS'),cached_neighbor:tr('Запись кэша','Cached neighbor'),mac_observed:tr('MAC получен через SendARP','MAC resolved by SendARP'),not_confirmed:tr('Не подтверждено','Not confirmed'),ping_reply:tr('Ответ Ping, MAC неизвестен','Ping reply, MAC unknown')};
  const allRows=job?.rows??[];
  const known=allRows.filter(observed).length;
  const candidates=allRows.filter(isCandidate).length;
  const rows=allRows.filter(row=>filter==='all'||(filter==='known'?observed(row):filter==='candidate'?isCandidate(row):!observed(row)&&!isCandidate(row))).sort((a,b)=>ipOrder(a.ip,b.ip));
  const pingLabels:Record<string,string>={reply:tr('Ответ','Reply'),timeout:tr('Нет ответа','Timeout'),no_reply:tr('Нет ответа','No reply'),unreachable:tr('Недостижим','Unreachable'),error:tr('Ошибка','Error')};
  const sameScope=job?.index===index&&job?.source===selectedSource&&job?.cidr===scope;
  return <div className="adapt-section discovery-panel">
    <h3>{tr('Обнаружение устройств и подбор IP (ARP + Ping)','Device discovery and IP candidates (ARP + Ping)')}</h3>
    <p className="muted">{tr('Сначала проверяется локальная конфигурация, кэш и ARP; если MAC не получен, дополнительно выполняется Ping. Только частная подсеть /24–/30 внутри выбранного адаптера. Ping использует маршрутизацию Windows. Проверка ограничена по времени; отсутствие ответа не доказывает, что IP свободен.','Check local configuration, cache and ARP first; if no MAC is resolved, try Ping. Authorized private /24–/30 within the selected adapter only. Ping uses OS routing. Time budget applies; no reply does not prove vacancy.')}</p>
    <form className="scan-form" onSubmit={e=>{e.preventDefault();void start();}}>
      <div className="remote-fields"><label>{tr('Исходный IPv4','Source IPv4')}<select value={selectedSource} disabled={busy} onChange={e=>{setSource(e.target.value);setCidr('');setCandidate('');}}><option value="" disabled>{tr('Нет подходящего адреса','No eligible address')}</option>{sources.map(s=><option key={s.ip} value={s.ip}>{s.ip}/{s.prefix}</option>)}</select></label><label>{tr('Подсеть (автоматически или вручную)','Subnet (automatic or manual)')}<input value={cidr} disabled={busy} maxLength={24} placeholder={scope||'192.168.50.0/24'} onChange={e=>{setCidr(e.target.value);}}/></label><label>{tr('Режим','Mode')}<select value={mode} disabled={busy} onChange={e=>{setMode(e.target.value as 'scope'|'candidate');}}><option value="scope">{tr('Поиск устройств','Discover devices')}</option><option value="candidate">{tr('Один IP','One IP')}</option></select></label></div>
      {scope&&<p className="muted">{tr('Будет проверена подсеть','Selected scope')}: {scope}</p>}
      {mode==='candidate'&&<><label>{tr('Проверяемый адрес','Candidate IP')}<input value={candidate} disabled={busy} required maxLength={15} onChange={e=>{setCandidate(e.target.value);}}/></label>{candidateOptions.length>0&&<div className="actions">{candidateOptions.map(ip=><button type="button" key={ip} disabled={busy} onClick={()=>{setCandidate(ip);}}>{ip}</button>)}</div>}</>}
      <div className="actions"><button className="primary" disabled={!ready||busy||!selectedSource||!scope||(mode==='candidate'&&!candidate.trim())}>{tr('Начать проверку','Start discovery')}</button><button type="button" disabled={job?.state!=='running'} onClick={()=>void cancel()}>{tr('Остановить','Stop')}</button></div>
    </form>
    {job&&<><div className="job-line"><strong>{states[job.state]??job.state}</strong><span>{job.rows.length}/{job.total||'—'}</span></div><p className="muted">#{job.index} · {job.source} · {job.cidr}</p><TaskProgress total={job.total||null} value={job.rows.length} tr={tr} label={tr("Прогресс обнаружения","Discovery progress")}/>{job.total>0&&<p className="muted">{tr('Проверено адресов','Examined addresses')}: {Math.round(job.rows.length*100/job.total)}% · {tr('Не проверено','Not examined')}: {Math.max(0,job.total-job.rows.length)}. {tr('Непроверенные адреса не считаются кандидатами.','Unexamined addresses are not candidates.')}</p>}{job.message&&<p role="status">{job.state==='limited'?tr('Достигнут лимит времени; показан частичный результат.','Time budget reached; results are partial.'):job.state==='scope_changed'?tr('Адаптер, адрес, маршруты или доступность инвентаризации изменились. Проверка остановлена.','Adapter, source, routes or inventory availability changed. Discovery stopped.'):job.state==='failed'?tr('Ошибка рабочего процесса обнаружения.','Discovery worker failed.'):job.message}</p>}
      <div className="adapt-facts"><div><small>{tr('Известные / наблюдаемые','Known / observed')}</small><strong>{known}</strong></div><div><small>{tr('Кандидаты для проверки','Candidates for verification')}</small><strong>{candidates}</strong></div><div><small>{tr('Недостаточно данных','Insufficient evidence')}</small><strong>{allRows.length-known-candidates}</strong></div></div>
      <label>{tr('Показать','Show')}<select value={filter} onChange={e=>setFilter(e.target.value as typeof filter)}><option value="all">{tr('Все адреса','All addresses')}</option><option value="known">{tr('Известные устройства','Known devices')}</option><option value="candidate">{tr('Кандидаты (не подтверждены)','Unconfirmed candidates')}</option><option value="unknown">{tr('Недостаточно данных','Insufficient evidence')}</option></select></label>
      <p className="muted">{tr('Кандидат: MAC не получен, Ping без ответа. Это не гарантия свободного IP. Сверьте с DHCP/IPAM и повторите проверку.','Candidate: MAC not resolved and no Ping reply. Not proof of vacancy. Verify DHCP/IPAM and recheck.')}</p>
      <CopyTextButton tr={tr} label={tr("Копировать результаты","Copy results")} text={rows.length?tableTsv(["IP","MAC",tr("Свидетельство","Evidence"),"Ping","RTT, ms",tr("Код ARP","ARP code")],rows.map(row=>[row.ip,row.mac,evidence[row.state]??row.state,row.ping?pingLabels[row.ping.status]??row.ping.status:null,row.ping?.rttMs??null,row.osCode??null])):""}/><div className="table-scroll adapt-table"><table><thead><tr><th>IP</th><th>MAC</th><th>{tr('Свидетельство','Evidence')}</th><th>Ping</th><th>RTT, ms</th><th>{tr('Код ARP','ARP code')}</th><th/></tr></thead><tbody>{rows.map(row=><tr key={row.ip}><td className="mono">{row.ip}</td><td className="mono">{row.mac??'—'}</td><td>{evidence[row.state]??row.state}</td><td>{row.ping?pingLabels[row.ping.status]??row.ping.status:'—'}</td><td>{row.ping?.rttMs??'—'}</td><td>{row.osCode??'—'}</td><td>{(row.mac||row.state==='ping_reply')&&<button disabled={busy||!sameScope} onClick={()=>chooseTarget(row.ip)}>{tr('Выбрать устройство','Select device')}</button>}{isCandidate(row)&&<button disabled={busy||!sameScope} onClick={()=>{setMode('candidate');setCandidate(row.ip);}}>{tr('Проверить отдельно','Recheck individually')}</button>}</td></tr>)}</tbody></table></div>
    </>}
    {error&&<p className="error" role="alert">{error}</p>}
  </div>;
}
