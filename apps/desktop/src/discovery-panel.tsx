import {useEffect,useRef,useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {errorText} from './ipc';

type Row={ip:string;mac:string|null;state:string;osCode:number|null};
type Snapshot={id:string;state:string;source:string;index:number;cidr:string;total:number;rows:Row[];message:string|null};
type Props={index:number|null;sources:string[];candidateOptions:string[];ready:boolean;tr:(ru:string,en:string)=>string;chooseTarget:(ip:string)=>void};
const active=(s:Snapshot|null)=>!!s&&['running','cancelling'].includes(s.state);

export function DiscoveryPanel({index,sources,candidateOptions,ready,tr,chooseTarget}:Props){
  const [source,setSource]=useState('');
  const [cidr,setCidr]=useState('');
  const [mode,setMode]=useState<'scope'|'candidate'>('scope');
  const [candidate,setCandidate]=useState('');
  const [authorized,setAuthorized]=useState(false);
  const [pending,setPending]=useState(false);
  const [job,setJob]=useState<Snapshot|null>(null);
  const [error,setError]=useState('');
  const [observedOnly,setObservedOnly]=useState(false);
  const gate=useRef(false);
  const jobId=useRef('');
  const selectedSource=sources.includes(source)?source:sources[0]??'';
  const busy=pending||active(job);
  useEffect(()=>{setAuthorized(false);},[index,selectedSource]);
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
    if(gate.current||busy||index===null||!selectedSource||!authorized)return;
    gate.current=true;setPending(true);setError('');setAuthorized(false);
    try{
      const id=await invoke<string>('discovery_start',{request:{index,source:selectedSource,cidr:cidr.trim(),candidate:mode==='candidate'?candidate.trim():null,authorized}});
      jobId.current=id;
      setJob({id,state:'running',source:selectedSource,index,cidr:cidr.trim(),total:0,rows:[],message:null});
    }catch(e){setError(errorText(e));}finally{gate.current=false;setPending(false);}
  }
  async function cancel(){if(!jobId.current)return;try{await invoke('discovery_cancel',{id:jobId.current});}catch(e){setError(errorText(e));}}
  const states:Record<string,string>={running:tr('Обнаружение','Discovering'),cancelling:tr('Отмена','Cancelling'),completed:tr('Завершено','Completed'),cancelled:tr('Отменено','Cancelled'),limited:tr('Частичный результат','Partial result'),failed:tr('Ошибка','Failed')};
  const evidence:Record<string,string>={local_address:tr('Локальный IP','Local IP'),reserved_known:tr('Известный шлюз / DNS','Known gateway / DNS'),cached_neighbor:tr('Запись кэша','Cached neighbor'),mac_observed:tr('MAC получен через SendARP','MAC resolved by SendARP'),not_confirmed:tr('Не подтверждено','Not confirmed')};
  const rows=(job?.rows??[]).filter(row=>!observedOnly||row.state!=='not_confirmed');
  return <div className="adapt-section discovery-panel">
    <h3>{tr('Активное обнаружение IPv4 / проверка кандидата','Active IPv4 discovery / candidate check')}</h3>
    <p className="muted">{tr('SendARP использует настроенный исходный IP. Только разрешённая частная сеть /24–/30 внутри существующей локальной подсети, до 254 адресов, одна операция за раз. Кэш может обновляться; отрицательный результат не означает свободный IP. Нативный вызов нельзя прервать в середине.','SendARP uses a configured source IP. Authorized private /24–/30 only within the existing on-link subnet, up to 254 addresses, one operation at a time. Cache may change; a negative result does not mean vacancy. Native calls cannot be interrupted mid-call.')}</p>
    <form className="scan-form" onSubmit={e=>{e.preventDefault();void start();}}>
      <div className="remote-fields"><label>{tr('Исходный IPv4','Source IPv4')}<select value={selectedSource} disabled={busy} onChange={e=>{setSource(e.target.value);setAuthorized(false);}}><option value="" disabled>{tr('Нет подходящего адреса','No eligible address')}</option>{sources.map(s=><option key={s} value={s}>{s}</option>)}</select></label><label>{tr('Сеть CIDR','Network CIDR')}<input value={cidr} disabled={busy} maxLength={24} required placeholder="192.168.50.0/24" onChange={e=>{setCidr(e.target.value);setAuthorized(false);}}/></label><label>{tr('Режим','Mode')}<select value={mode} disabled={busy} onChange={e=>{setMode(e.target.value as 'scope'|'candidate');setAuthorized(false);}}><option value="scope">{tr('Поиск устройств','Discover devices')}</option><option value="candidate">{tr('Один IP','One IP')}</option></select></label></div>
      {mode==='candidate'&&<><label>{tr('Проверяемый адрес','Candidate IP')}<input value={candidate} disabled={busy} required maxLength={15} onChange={e=>{setCandidate(e.target.value);setAuthorized(false);}}/></label>{candidateOptions.length>0&&<div className="actions">{candidateOptions.map(ip=><button type="button" key={ip} disabled={busy} onClick={()=>{setCandidate(ip);setAuthorized(false);}}>{ip}</button>)}</div>}</>}
      <label className="check"><input type="checkbox" checked={authorized} disabled={busy||index===null||!selectedSource} onChange={e=>setAuthorized(e.target.checked)}/>{tr('Подтверждаю право проверки указанной сети с выбранного адаптера.','I am authorized to probe this scope from the selected adapter.')}</label>
      <div className="actions"><button className="primary" disabled={!ready||busy||!authorized||!selectedSource||!cidr.trim()||(mode==='candidate'&&!candidate.trim())}>{tr('Начать проверку','Start discovery')}</button><button type="button" disabled={job?.state!=='running'} onClick={()=>void cancel()}>{tr('Остановить','Stop')}</button></div>
    </form>
    {job&&<><div className="job-line"><strong>{states[job.state]??job.state}</strong><span>{job.rows.length}/{job.total||'—'}</span></div><p className="muted">#{job.index} · {job.source} · {job.cidr}</p><progress max={Math.max(1,job.total)} value={job.rows.length}/>{job.message&&<p role="status">{job.message}</p>}
      <label className="check"><input type="checkbox" checked={observedOnly} onChange={e=>setObservedOnly(e.target.checked)}/>{tr('Только известные адреса и MAC','Known addresses and MAC only')}</label>
      <div className="table-scroll adapt-table"><table><thead><tr><th>IP</th><th>MAC</th><th>{tr('Свидетельство','Evidence')}</th><th>{tr('Код ОС','OS code')}</th><th/></tr></thead><tbody>{rows.map(row=><tr key={row.ip}><td className="mono">{row.ip}</td><td className="mono">{row.mac??'—'}</td><td>{evidence[row.state]??row.state}</td><td>{row.osCode??'—'}</td><td>{row.mac&&<button disabled={busy||job.index!==index} onClick={()=>chooseTarget(row.ip)}>{tr('Выбрать цель','Select target')}</button>}</td></tr>)}</tbody></table></div>
    </>}
    {error&&<p className="error" role="alert">{error}</p>}
  </div>;
}
