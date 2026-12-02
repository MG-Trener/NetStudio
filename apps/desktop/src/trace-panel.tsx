import {useEffect,useRef,useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {errorText} from './ipc';
type Trace={source:string;state:string;reached:boolean;hops:{number:number;addresses:string[];timings:string[]}[]};
type Snapshot={id:string;target:string;state:string;result:Trace|null};
export const traceActive=(job:Snapshot|null)=>!!job&&['running','cancelling'].includes(job.state);
export function useTrace(ready:boolean){
  const [job,setJob]=useState<Snapshot|null>(null);
  const [available,setAvailable]=useState<boolean|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const busy=useRef(false);
  const version=useRef(0);
  useEffect(()=>{
    if(!ready)return;
    let disposed=false;
    invoke<boolean>('trace_available').then(v=>{if(!disposed)setAvailable(v);}).catch(e=>{if(!disposed)setError(errorText(e));});
    async function poll(){
      if(busy.current)return;
      busy.current=true;const v=version.current;
      try{const value=await invoke<Snapshot|null>('trace_get');if(!disposed&&v===version.current)setJob(value);}
      catch(e){if(!disposed)setError(errorText(e));}finally{busy.current=false;}
    }
    void poll();
    const timer=window.setInterval(()=>void poll(),750);
    return()=>{disposed=true;window.clearInterval(timer);};
  },[ready]);
  async function start(target:string,maxHops:number,authorized:boolean){
    setPending(true);setError('');version.current++;
    try{await invoke('trace_start',{request:{target,maxHops,authorized}});setJob(await invoke<Snapshot|null>('trace_get'));return true;}
    catch(e){setError(errorText(e));return false;}finally{version.current++;setPending(false);}
  }
  async function stop(){
    if(!job)return;
    version.current++;
    try{await invoke('trace_cancel',{id:job.id});setJob(await invoke<Snapshot|null>('trace_get'));}
    catch(e){setError(errorText(e));}finally{version.current++;}
  }
  return {job,available,pending,error,start,stop};
}
type Props={trace:ReturnType<typeof useTrace>;ready:boolean;tr:(ru:string,en:string)=>string};
export function TracePanel({trace,ready,tr}:Props){
  const [target,setTarget]=useState('127.0.0.1');
  const [maxHops,setMaxHops]=useState(20);
  const [authorized,setAuthorized]=useState(false);
  const active=traceActive(trace.job)||trace.pending;
  const result=trace.job?.result;
  const labels:Record<string,string>={running:tr('Выполняется','Running'),cancelling:tr('Отмена','Cancelling'),completed:tr('Завершено','Completed'),cancelled:tr('Отменено','Cancelled'),failed:tr('Ошибка','Failed'),timeout:tr('Таймаут','Timeout'),unsupported:tr('Недоступно','Unavailable')};
  return <section className="panel"><h2>Traceroute</h2>
    <p className="muted">{tr('Только разрешённый IP. Windows: ICMP. DNS-имена не запрашиваются. Отсутствие ответа не доказывает обрыв маршрута. Результаты появляются после окончания задания.','Authorized IP only. Windows: ICMP. No DNS lookup. Missing replies do not prove a broken route. Results appear when the job finishes.')}</p>
    {trace.available===false&&<p className="error">{tr('Системная утилита не установлена.','System utility is not installed.')}</p>}
    <form className="scan-form" onSubmit={e=>{e.preventDefault();void trace.start(target.trim(),maxHops,authorized).then(ok=>{if(ok)setAuthorized(false);});}}>
      <label>IP (IPv4 / IPv6)<input value={target} required maxLength={64} disabled={active} onChange={e=>{setTarget(e.target.value);setAuthorized(false);}}/></label>
      <label>{tr('Максимум переходов','Maximum hops')}<select value={maxHops} disabled={active} onChange={e=>setMaxHops(Number(e.target.value))}>{[5,10,15,20].map(n=><option key={n}>{n}</option>)}</select></label>
      <label className="check"><input type="checkbox" checked={authorized} disabled={active} onChange={e=>setAuthorized(e.target.checked)}/>{tr('Подтверждаю право проверки цели.','I am authorized to probe this target.')}</label>
      <div className="actions"><button className="primary" disabled={!ready||trace.available!==true||active||!authorized}>{tr('Запустить','Start')}</button><button type="button" disabled={trace.job?.state!=='running'} onClick={()=>void trace.stop()}>{tr('Остановить','Stop')}</button></div>
    </form>
    {trace.error&&<p role="alert" className="error">{trace.error}</p>}
    {trace.job&&<p role="status">{trace.job.target} · {labels[trace.job.state]??trace.job.state}</p>}
    {result&&<><p className="muted">{result.source} · {result.reached?tr('Адрес цели наблюдался в ответах','Target address observed in replies'):tr('Адрес цели не наблюдался в ответах','Target address not observed in replies')}</p>
      <div className="table-scroll"><table><thead><tr><th>#</th><th>IP</th><th>{tr('RTT, мс','RTT, ms')}</th></tr></thead><tbody>{result.hops.map(h=><tr key={h.number}><td>{h.number}</td><td className="mono">{h.addresses.join(', ')||'—'}</td><td>{h.timings.length?h.timings.join(' / '):'—'}</td></tr>)}</tbody></table></div>
      <p className="muted">{tr('* — нет измеренного ответа; — — время недоступно. IP промежуточного узла не подтверждает достижение цели.','* — no measured reply; — — timing unavailable. An intermediate IP does not establish destination reachability.')}</p>
      {!result.hops.length&&<p className="muted">{tr('Нет полученных переходов.','No received hops.')}</p>}
    </>}
  </section>;
}
