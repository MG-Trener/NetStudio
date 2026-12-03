import {useState,useEffect,useRef} from 'react';
import {invoke} from './logged-invoke';
import {ResultTable,TaskProgress,TaskNotice} from './ui-common';
import {errorText} from './ipc';
import {pingActive,pingStats,packetLoss,type PingSnapshot,type PingRequest} from './ping-model';

export function usePing(ready:boolean){
  const [job,setJob]=useState<PingSnapshot|null>(null);
  const [available,setAvailable]=useState<boolean|null>(null);
  const [pending,setPending]=useState(false);
  const [stopping,setStopping]=useState(false);
  const [error,setError]=useState('');
  const busy=useRef(false);
  const mutation=useRef(0);
  const changing=useRef(false);
  const [refresh,setRefresh]=useState(0);
  useEffect(()=>{
    if(!ready)return;
    let disposed=false;
    invoke<boolean>('ping_available').then(value=>{if(!disposed)setAvailable(value);}).catch(e=>{if(!disposed)setError(errorText(e));});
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
      const generation=mutation.current;
      try{
        const value=await invoke<PingSnapshot|null>('ping_get');
        if(!disposed&&generation===mutation.current){
          setJob(value);
          if(pingActive(value))schedule(500);
        }else if(!disposed)schedule(100);
      }catch(e){if(!disposed){setError(errorText(e));schedule(2000);}}
      finally{busy.current=false;}
    }
    void poll();
    return()=>{disposed=true;if(timer!==undefined)window.clearTimeout(timer);};
  },[ready,refresh]);
  async function start(request:PingRequest){
    if(!ready||changing.current||pingActive(job))return false;
    changing.current=true;setPending(true);setError('');mutation.current++;
    try{await invoke('ping_start',{request});setJob(await invoke<PingSnapshot|null>('ping_get'));return true;}
    catch(e){setError(errorText(e));return false;}
    finally{mutation.current++;changing.current=false;setPending(false);setRefresh(v=>v+1);}
  }
  async function stop(){
    if(!job||changing.current||!pingActive(job))return;
    changing.current=true;mutation.current++;setStopping(true);setError('');
    try{await invoke('ping_cancel',{id:job.id});setJob(await invoke<PingSnapshot|null>('ping_get'));}
    catch(e){setError(errorText(e));}
    finally{mutation.current++;changing.current=false;setStopping(false);setRefresh(v=>v+1);}
  }
  return {job,available,pending,stopping,error,start,stop};
}

type Props={ping:ReturnType<typeof usePing>;ready:boolean;tr:(ru:string,en:string)=>string};
export function PingPanel({ping,ready,tr}:Props){
  const [target,setTarget]=useState('127.0.0.1');
  const [count,setCount]=useState('4');
  const [intervalMs,setIntervalMs]=useState(1000);
  const [timeoutMs,setTimeoutMs]=useState(1000);
  const job=ping.job;
  const running=pingActive(job);
  const disabled=running||ping.pending||ping.stopping;
  const fmt=(n:number|null)=>n===null?'—':n.toFixed(2);
  const labels:Record<string,string>={running:tr('Выполняется','Running'),cancelling:tr('Отмена','Cancelling'),completed:tr('Завершено','Completed'),cancelled:tr('Отменено','Cancelled'),failed:tr('Ошибка адаптера','Adapter error'),reply:tr('Ответ','Reply'),timeout:tr('Таймаут','Timeout'),unreachable:tr('Недоступен','Unreachable'),no_reply:tr('Нет ответа','No reply'),error:tr('Ошибка','Error')};
  const stats=pingStats(job?.samples??[]);
  const samples=(job?.samples??[]).slice(-60);
  const scale=Math.max(1,...samples.map(s=>s.result.rttMs??0));
  const plot=samples.map((s,i)=>({x:12+i*296/Math.max(1,samples.length-1),y:s.result.rttMs===null?null:88-s.result.rttMs/scale*74}));
  return <section className="panel ping-panel network-tool"><h2>{tr('ICMP Ping','ICMP Ping')}</h2>
    <p className="muted">{tr('Только разрешённый IP-адрес. Интервал — пауза между запросами. Отсутствие ответа не доказывает отключение устройства.','Authorized IP only. Interval is the pause between probes. No reply does not establish that a device is offline.')}</p>
    {ping.available===false&&<p role="alert" className="error">{tr('Системный адаптер ICMP отсутствует.','System ICMP adapter is unavailable.')}</p>}
    {ping.error&&<p role="alert" className="error">{ping.error}</p>}
    <form className="scan-form" onSubmit={e=>{e.preventDefault();void ping.start({target:target.trim(),count:count==='continuous'?null:Number(count),intervalMs,timeoutMs,authorized:true});}}>
      <label>{tr('IP-адрес (IPv4 / IPv6)','IP address (IPv4 / IPv6)')}<input value={target} maxLength={64} required disabled={disabled} spellCheck={false} onChange={e=>{setTarget(e.target.value);}}/></label>
      <div className="ping-options"><label>{tr('Количество','Count')}<select value={count} disabled={disabled} onChange={e=>setCount(e.target.value)}>{['4','10','100','continuous'].map(v=><option key={v} value={v}>{v==='continuous'?tr('До остановки','Until stopped'):v}</option>)}</select></label>
      <label>{tr('Интервал','Interval')}<select disabled={disabled} value={intervalMs} onChange={e=>setIntervalMs(Number(e.target.value))}>{[1000,2000,5000,10000].map(v=><option key={v} value={v}>{v/1000} s</option>)}</select></label>
      <label>{tr('Таймаут','Timeout')}<select disabled={disabled} value={timeoutMs} onChange={e=>setTimeoutMs(Number(e.target.value))}>{[1000,2000,3000,5000].map(v=><option key={v} value={v}>{v/1000} s</option>)}</select></label></div>
      <div className="actions"><button className="primary" disabled={!ready||ping.available!==true||disabled}>{tr('Запустить','Start')}</button><button type="button" disabled={ping.pending||ping.stopping||job?.state!=='running'} onClick={()=>void ping.stop()}>{ping.stopping?tr('Остановка…','Stopping…'):tr('Остановить','Stop')}</button></div>
    </form>
    <TaskNotice tr={tr} pending={ping.pending} stopping={ping.stopping} state={job?.state}/>
    {job&&<><p className="job-line"><strong>{job.target} · {labels[job.state]??job.state}</strong><span>{job.completed}/{job.count??'∞'}</span></p>{job.count!==null&&<TaskProgress value={job.completed} total={job.count} tr={tr} label={tr('Прогресс Ping','Ping progress')}/>}
      <dl className="results ping-results">{Object.entries({[tr('Ответы','Replies')]:String(job.replies),[tr('Потери','Loss')]:fmt(packetLoss(job))+(packetLoss(job)===null?'':'%'),[tr('Ошибки адаптера','Adapter errors')]:String(job.errors),['Min / Avg / Max, ms']:[stats.min,stats.avg,stats.max].map(fmt).join(' / '),['Jitter, ms']:fmt(stats.jitter)}).map(([k,v])=><div key={k}><dt>{k}</dt><dd>{v}</dd></div>)}</dl>
      <p className="muted">{tr('RTT и jitter: последние 300 результатов. Jitter — средняя абсолютная разница между соседними измеренными ответами.','RTT and jitter: last 300 samples. Jitter is the mean absolute difference between adjacent measured replies.')}</p>
      <svg className="ping-chart" viewBox="0 0 320 106" role="img" aria-label={tr('График последних 60 задержек','Last 60 RTT samples')}>
      <line x1="12" y1="88" x2="308" y2="88" stroke="currentColor" opacity=".3"/><line x1="12" y1="14" x2="308" y2="14" stroke="currentColor" opacity=".2"/><text x="14" y="10" fill="currentColor" fontSize="8">{fmt(scale)} ms</text>
      {plot.map((p,i)=>{const prev=plot[i-1];return <g key={samples[i].sequence}>{p.y!==null&&prev&&prev.y!==null&&<line x1={prev.x} y1={prev.y} x2={p.x} y2={p.y} stroke="var(--accent)" strokeWidth="1.5"/>}{p.y!==null?<circle cx={p.x} cy={p.y} r="2" fill="var(--accent)"/>:<path d={`M ${p.x-2} 94 l4 4 m-4 0 l4 -4`} stroke="#db925f" fill="none"/>}</g>;})}
      </svg>
      <ResultTable tr={tr} label={tr('Последние ответы Ping','Recent ping replies')} scope="all" headers={['#',tr('Состояние','Status'),'RTT, ms']} rows={[...samples].reverse().map(s=>[s.sequence,labels[s.result.status]??s.result.status,s.result.rttMs===null?null:Number(s.result.rttMs.toFixed(2))])}/>
    </>}
  </section>;
}
