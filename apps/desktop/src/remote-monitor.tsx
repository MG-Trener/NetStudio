import {useCallback,useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {cpuPercent,kib,uptime,usage,diskRow,type MonitorSnapshot} from './monitor-model';

type Props={connectionId:string;visible:boolean;busy:boolean;onBusy:(value:boolean)=>void;tr:(ru:string,en:string)=>string};
const REFRESH_MS=10000;
const percent=(value:number|null)=>value===null?'—':value.toFixed(1)+'%';

export function RemoteMonitor({connectionId,visible,busy,onBusy,tr}:Props){
  const [snapshot,setSnapshot]=useState<MonitorSnapshot|null>(null);
  const [cpu,setCpu]=useState<number|null>(null);
  const [updated,setUpdated]=useState<number|null>(null);
  const [auto,setAuto]=useState(false);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const gate=useRef(false);
  const mounted=useRef(false);
  const prior=useRef<MonitorSnapshot|null>(null);
  const current=useRef({visible,busy,onBusy});
  current.current={visible,busy,onBusy};
  useEffect(()=>{mounted.current=true;return()=>{mounted.current=false;};},[]);
  const refresh=useCallback(async()=>{
    if(gate.current||!current.current.visible||current.current.busy)return;
    gate.current=true;setPending(true);setError('');current.current.onBusy(true);
    try{
      const value=await invoke<MonitorSnapshot>('remote_monitor_snapshot',{connectionId});
      if(!mounted.current)return;
      const previous=prior.current;
      const rebooted=previous?.uptimeSeconds!=null&&value.uptimeSeconds!=null&&value.uptimeSeconds<previous.uptimeSeconds;
      setCpu(rebooted?null:cpuPercent(previous?.cpu??null,value.cpu));
      prior.current=value;setSnapshot(value);setUpdated(Date.now());
    }catch(e){
      if(mounted.current){setError(errorText(e));setCpu(null);prior.current=null;}
    }finally{
      gate.current=false;
      if(mounted.current){setPending(false);current.current.onBusy(false);}
    }
  },[connectionId]);
  useEffect(()=>{
    if(!visible){setAuto(false);return;}
    if(!auto||busy||pending)return;
    const timer=window.setTimeout(()=>void refresh(),REFRESH_MS);
    return()=>window.clearTimeout(timer);
  },[auto,visible,busy,pending,refresh]);
  const memory=snapshot?.memory;
  const ram=memory?usage(memory.totalKib,memory.availableKib):null;
  const swap=memory?usage(memory.swapTotalKib,memory.swapFreeKib):null;
  function meter(title:string,value:number|null,detail:string){
    return <div className="monitor-metric"><small>{title}</small><strong>{percent(value)}</strong>{value===null?<span className="muted">—</span>:<progress max={100} value={value}/>}<span>{detail}</span></div>;
  }
  function section(title:string,lines:string[],limit:number,note?:string){
    return <section className="monitor-section"><h3>{title}</h3>{note&&<p className="muted">{note}</p>}{lines.length?<pre>{lines.join('\n')}</pre>:<p className="muted">{tr('Нет данных или команда недоступна.','No data or command unavailable.')}</p>}{lines.length>=limit&&<p className="muted">{tr('Достигнут лимит вывода; список может быть неполным.','Output limit reached; list may be incomplete.')}</p>}</section>;
  }
  return <section className="remote-monitor">
    <p className="muted">{tr('Мониторинг только для чтения. Используются стандартные команды Debian через существующий SSH-канал файловых операций; терминал независим. Без агента, sudo и записи истории. Списки ограничены и могут быть неполными при тайм-ауте отдельных команд.','Read-only monitoring using standard Debian commands through the existing file-operation SSH transport; terminal remains independent. No agent, sudo or persisted history. Lists are bounded and may be incomplete after individual command timeouts.')}</p>
    <div className="actions"><button className="primary" disabled={busy||pending||!visible} onClick={()=>void refresh()}>{pending?tr('Получение данных…','Collecting…'):tr('Обновить','Refresh')}</button><label className="check"><input type="checkbox" checked={auto} disabled={!visible} onChange={e=>setAuto(e.target.checked)}/>{tr('Автообновление каждые 10 сек. после завершения запроса','Auto-refresh 10 seconds after each request')}</label></div>
    {updated!==null&&<p className="muted">{tr('Последний успешный снимок','Last successful snapshot')}: {new Date(updated).toLocaleTimeString()}{error?' · '+tr('Устаревшие данные','Stale data'):''}</p>}
    {busy&&<p className="muted">{tr('Ожидание завершения файловой операции.','Waiting for the file operation to finish.')}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
    {snapshot&&<>
      <div className="monitor-metrics">
        {meter(tr('CPU','CPU'),cpu,cpu===null?tr('Нужны два последовательных снимка','Two consecutive samples required'):tr('Среднее между снимками','Average between snapshots'))}
        {meter('RAM',ram,memory?kib(memory.totalKib-memory.availableKib)+' / '+kib(memory.totalKib):'—')}
        {meter('Swap',swap,memory?memory.swapTotalKib===0?tr('Swap не настроен','No swap configured'):kib(memory.swapTotalKib-memory.swapFreeKib)+' / '+kib(memory.swapTotalKib):'—')}
      </div>
      <dl className="results"><div><dt>OS</dt><dd>{snapshot.os??'—'}</dd></div><div><dt>{tr('Ядро Linux','Linux kernel')}</dt><dd>{snapshot.kernel??'—'}</dd></div><div><dt>Uptime</dt><dd>{uptime(snapshot.uptimeSeconds)}</dd></div><div><dt>Load Average (1 / 5 / 15 min)</dt><dd>{snapshot.load?.map(n=>n.toFixed(2)).join(' / ')??'—'}</dd></div></dl>
      <section className="monitor-section"><h3>{tr('Файловые системы','Filesystems')}</h3><p className="muted">{tr('Локальные файловые системы, без tmpfs и devtmpfs.','Local filesystems excluding tmpfs and devtmpfs.')}</p>
        {snapshot.disks.length>1?<div className="monitor-disks">{snapshot.disks.slice(1).map((line,index)=>{const row=diskRow(line);return row?<div key={index} className="monitor-metric"><small className="mono">{row.mount}</small><strong>{row.percent}%</strong><progress max={100} value={Math.min(100,row.percent)}/><span>{kib(row.availableKib)} {tr('свободно из','free of')} {kib(row.sizeKib)}</span><small className="mono">{row.device}</small></div>:<pre key={index}>{line}</pre>;})}</div>:<p className="muted">{tr('Нет данных или команда недоступна.','No data or command unavailable.')}</p>}
        {snapshot.disks.length>=65&&<p className="muted">{tr('Достигнут лимит вывода; список может быть неполным.','Output limit reached; list may be incomplete.')}</p>}
      </section>
      {section(tr('Сетевые интерфейсы и адреса','Network interfaces and addresses'),snapshot.interfaces,65)}
      {section(tr('Слушающие TCP/UDP-порты','Listening TCP/UDP ports'),snapshot.ports,101,tr('Числовые адреса и порты, без сканирования и аргументов процессов.','Numeric addresses and ports; no scanning or process arguments.'))}
      {section(tr('Процессы по CPU','Top processes by CPU'),snapshot.processes,21,tr('До 20 процессов, CPU в среднем за время жизни процесса (не мгновенная нагрузка), RAM % и имя без командной строки.','Up to 20 processes; lifetime-average CPU (not instantaneous), RAM % and name without command-line arguments.'))}
    </>}
  </section>;
}
