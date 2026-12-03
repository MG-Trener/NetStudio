import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {ResultTable,TaskNotice} from './ui-common';
import {errorText} from './ipc';
type Trace={source:string;state:string;reached:boolean;hops:{number:number;addresses:string[];timings:string[]}[]};
type Snapshot={id:string;target:string;state:string;result:Trace|null};
export const traceActive=(job:Snapshot|null)=>!!job&&['running','cancelling'].includes(job.state);
export function useTrace(ready:boolean){
  const [job,setJob]=useState<Snapshot|null>(null);
  const [available,setAvailable]=useState<boolean|null>(null);
  const [pending,setPending]=useState(false);
  const [stopping,setStopping]=useState(false);
  const [error,setError]=useState('');
  const busy=useRef(false);
  const version=useRef(0);
  const changing=useRef(false);
  const [refresh,setRefresh]=useState(0);
  useEffect(()=>{
    if(!ready)return;
    let disposed=false;
    invoke<boolean>('trace_available').then(value=>{if(!disposed)setAvailable(value);}).catch(e=>{if(!disposed)setError(errorText(e));});
    return()=>{disposed=true;};
  },[ready]);
  useEffect(()=>{
    if(!ready)return;
    let disposed=false,timer:number|undefined;
    const schedule=(delay:number)=>{if(!disposed)timer=window.setTimeout(()=>void poll(),delay);};
    async function poll(){
      if(disposed)return;
      if(busy.current||changing.current){schedule(100);return;}
      busy.current=true;
      const generation=version.current;
      try{
        const value=await invoke<Snapshot|null>('trace_get');
        if(!disposed&&generation===version.current){
          setJob(value);
          if(traceActive(value))schedule(750);
        }else if(!disposed)schedule(100);
      }catch(e){if(!disposed){setError(errorText(e));schedule(2000);}}
      finally{busy.current=false;}
    }
    void poll();
    return()=>{disposed=true;if(timer!==undefined)window.clearTimeout(timer);};
  },[ready,refresh]);
  async function start(target:string,maxHops:number,authorized:boolean){
    if(!ready||changing.current||traceActive(job))return false;
    changing.current=true;setPending(true);setError('');version.current++;
    try{await invoke('trace_start',{request:{target,maxHops,authorized}});setJob(await invoke<Snapshot|null>('trace_get'));return true;}
    catch(e){setError(errorText(e));return false;}
    finally{version.current++;changing.current=false;setPending(false);setRefresh(v=>v+1);}
  }
  async function stop(){
    if(!job||changing.current||!traceActive(job))return;
    changing.current=true;version.current++;setStopping(true);setError('');
    try{await invoke('trace_cancel',{id:job.id});setJob(await invoke<Snapshot|null>('trace_get'));}
    catch(e){setError(errorText(e));}
    finally{version.current++;changing.current=false;setStopping(false);setRefresh(v=>v+1);}
  }
  return {job,available,pending,stopping,error,start,stop};
}
type Props={trace:ReturnType<typeof useTrace>;ready:boolean;tr:(ru:string,en:string)=>string};
export function TracePanel({trace,ready,tr}:Props){
  const [target,setTarget]=useState('127.0.0.1');
  const [maxHops,setMaxHops]=useState(20);
  const active=traceActive(trace.job)||trace.pending||trace.stopping;
  const result=trace.job?.result;
  const labels:Record<string,string>={running:tr('Выполняется','Running'),cancelling:tr('Отмена','Cancelling'),completed:tr('Завершено','Completed'),cancelled:tr('Отменено','Cancelled'),failed:tr('Ошибка','Failed'),timeout:tr('Таймаут','Timeout'),unsupported:tr('Недоступно','Unavailable')};
  return <section className="panel network-tool"><h2>{tr('Трассировка маршрута (Traceroute)','Traceroute')}</h2>
    <p className="muted">{tr('Показывает промежуточные маршрутизаторы на пути к указанному IP. Полезно, когда пинг или SSH не работают: помогает найти участок маршрута с потерями. Только разрешённый IP. Windows: ICMP. DNS-имена не запрашиваются. Отсутствие ответа не доказывает обрыв маршрута. Результаты появляются после окончания задания.','Authorized IP only. Windows: ICMP. No DNS lookup. Missing replies do not prove a broken route. Results appear when the job finishes.')}</p>
    {trace.available===false&&<p className="error">{tr('Системная утилита не установлена.','System utility is not installed.')}</p>}
    <form className="scan-form" onSubmit={e=>{e.preventDefault();void trace.start(target.trim(),maxHops,true);}}>
      <label>IP (IPv4 / IPv6)<input value={target} required maxLength={64} disabled={active} onChange={e=>{setTarget(e.target.value);}}/></label>
      <label>{tr('Максимум переходов','Maximum hops')}<select value={maxHops} disabled={active} onChange={e=>setMaxHops(Number(e.target.value))}>{[5,10,15,20].map(n=><option key={n}>{n}</option>)}</select></label>
      <div className="actions"><button className="primary" disabled={!ready||trace.available!==true||active}>{tr('Запустить','Start')}</button><button type="button" disabled={trace.pending||trace.stopping||trace.job?.state!=='running'} onClick={()=>void trace.stop()}>{trace.stopping?tr('Остановка…','Stopping…'):tr('Остановить','Stop')}</button></div>
    </form>
    {trace.error&&<p role="alert" className="error">{trace.error}</p>}
    <TaskNotice tr={tr} pending={trace.pending} stopping={trace.stopping} state={trace.job?.state}/>
    {trace.job&&<p className="job-line">{trace.job.target} · {labels[trace.job.state]??trace.job.state}</p>}
    {result&&<><p className="muted">{result.source} · {result.reached?tr('Адрес цели наблюдался в ответах','Target address observed in replies'):tr('Адрес цели не наблюдался в ответах','Target address not observed in replies')}</p>
      <ResultTable tr={tr} label={tr('Переходы маршрута','Route hops')} scope="all" headers={['#','IP',tr('RTT, мс','RTT, ms')]} rows={result.hops.map(h=>[h.number,h.addresses.join(', ')||null,h.timings.length?h.timings.join(' / '):null])}/>
      <p className="muted">{tr('* — нет измеренного ответа; — — время недоступно. IP промежуточного узла не подтверждает достижение цели.','* — no measured reply; — — timing unavailable. An intermediate IP does not establish destination reachability.')}</p>
      {!result.hops.length&&<p className="muted">{tr('Нет полученных переходов.','No received hops.')}</p>}
    </>}
  </section>;
}
