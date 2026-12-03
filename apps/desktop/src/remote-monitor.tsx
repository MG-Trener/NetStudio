import {useCallback,useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {cpuPercent,kib,uptime,usage,diskRow,processRow,dockerOverlay,type DiskRow,type MonitorSnapshot} from './monitor-model';

type Props={connectionId:string;visible:boolean;busy:boolean;onBusy:(value:boolean)=>void;tr:(ru:string,en:string)=>string};
const REFRESH_MS=10000;
const percent=(value:number|null)=>value===null?'—':value.toFixed(1)+'%';

export function RemoteMonitor({connectionId,visible,busy,onBusy,tr}:Props){
  const [snapshot,setSnapshot]=useState<MonitorSnapshot|null>(null);
  const [cpu,setCpu]=useState<number|null>(null);
  const [coreCpu,setCoreCpu]=useState<Record<number,number|null>>({});
  const [showOverlay,setShowOverlay]=useState(false);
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
      const priorCpus=new Map((previous?.logicalCpus??[]).map(row=>[row.id,row.counters]));
      setCoreCpu(Object.fromEntries(value.logicalCpus.map(row=>[row.id,rebooted?null:cpuPercent(priorCpus.get(row.id)??null,row.counters)])));
      prior.current=value;setSnapshot(value);setUpdated(Date.now());
    }catch(e){
      if(mounted.current){setError(errorText(e));setCpu(null);setCoreCpu({});prior.current=null;}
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
  const disks=(snapshot?.disks??[]).slice(1).map(diskRow);
  const hiddenOverlays=disks.filter(row=>row&&dockerOverlay(row)).length;
  function processTable(title:string,lines:string[]){
    const rows=lines.map(processRow).filter(row=>row!==null);
    return <section className="monitor-section"><h3>{title}</h3><div className="table-scroll"><table><thead><tr><th>PID</th><th>{tr('Процесс','Process')}</th><th>CPU %</th><th>RAM %</th><th>RSS</th><th>{tr('Последний CPU','Last CPU')}</th></tr></thead><tbody>{rows.map(row=><tr key={row.pid}><td>{row.pid}</td><td>{row.name}</td><td>{row.cpu.toFixed(1)}%</td><td>{row.ram.toFixed(1)}%</td><td>{kib(row.rssKib)}</td><td>CPU {row.lastCpu}</td></tr>)}</tbody></table></div>{!rows.length&&<p className="muted">{tr('Нет доступных данных.','No available data.')}</p>}{rows.length!==lines.length&&<p className="muted">{tr('Часть строк не разобрана.','Some rows could not be parsed.')}</p>}</section>;
  }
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
      <section className="monitor-section"><h3>{tr('Процессоры и ядра','Processors and cores')}</h3>
        <div className="actions"><span>{tr('Сокеты','Sockets')}: <strong>{snapshot.topology?.sockets??'—'}</strong></span><span>{tr('Физические ядра (видимые ОС)','Physical cores visible to OS')}: <strong>{snapshot.topology?.cores??'—'}</strong></span><span>{tr('Логические CPU','Logical CPUs')}: <strong>{snapshot.logicalCpus.length}{snapshot.logicalCpusLimited?'+':''}</strong></span></div>
        <p className="muted">{tr('Нагрузка каждого логического CPU рассчитывается между двумя снимками. В виртуальной машине топология отражает представление гостевой ОС.','Per-logical-CPU utilization is measured between two samples. VM topology reflects the guest OS view.')}</p>
        <div className="monitor-core-grid">{snapshot.logicalCpus.map(row=>{
          const load=coreCpu[row.id]??null;
          return <div key={row.id} className="monitor-core"><span>CPU {row.id}</span><strong>{percent(load)}</strong>{load!==null?<progress max={100} value={load} aria-label={'CPU '+row.id}/>:<span className="monitor-core-unknown">{tr('Нет второго снимка','No second sample')}</span>}</div>;
        })}</div>
      </section>
      <section className="monitor-section"><h3>{tr('Файловые системы','Filesystems')}</h3><p className="muted">{tr('Локальные файловые системы, без tmpfs и devtmpfs.','Local filesystems excluding tmpfs and devtmpfs.')}</p>
        <p className="muted">{tr('Процент — занятость файловой системы по df (Used / (Used + Available), с учётом зарезервированного места).','Percentage is filesystem utilization from df (Used / (Used + Available), accounting for reserved space).')}</p>
        {hiddenOverlays>0&&<label className="check"><input type="checkbox" checked={showOverlay} onChange={e=>setShowOverlay(e.target.checked)}/>{tr('Показать точки Docker overlay','Show Docker overlay mounts')} ({hiddenOverlays})</label>}
        {disks.some(row=>row!==null)?<div className="table-scroll"><table className="monitor-disk-table"><thead><tr><th>{tr('Точка монтирования','Mount')}</th><th>{tr('Устройство','Device')}</th><th>{tr('Занято','Used')}</th><th>{tr('Доступно','Available')}</th><th>{tr('Всего','Total')}</th><th>{tr('Заполнение','Utilization')}</th></tr></thead><tbody>{disks.filter((row):row is DiskRow=>row!==null&&(showOverlay||!dockerOverlay(row))).map((row,i)=><tr key={i}><td className="mono">{row.mount}</td><td className="mono">{row.device}</td><td>{kib(row.usedKib)}</td><td>{kib(row.availableKib)}</td><td>{kib(row.sizeKib)}</td><td><div className="disk-use"><progress max={100} value={Math.min(100,row.percent)} aria-label={tr('Заполнение','Utilization')+' '+row.mount}/><strong>{row.percent}%</strong></div></td></tr>)}</tbody></table></div>:<p className="muted">{tr('Нет данных или команда недоступна.','No data or command unavailable.')}</p>}
        {disks.some(row=>row===null)&&<p className="muted">{tr('Часть строк df не разобрана.','Some df rows could not be parsed.')}</p>}
        {snapshot.disks.length>=65&&<p className="muted">{tr('Достигнут лимит вывода; список может быть неполным.','Output limit reached; list may be incomplete.')}</p>}
      </section>
      {section(tr('Сетевые интерфейсы и адреса','Network interfaces and addresses'),snapshot.interfaces,65)}
      {section(tr('Слушающие TCP/UDP-порты','Listening TCP/UDP ports'),snapshot.ports,101,tr('Числовые адреса и порты, без сканирования и аргументов процессов.','Numeric addresses and ports; no scanning or process arguments.'))}
      <p className="muted">{tr('CPU процесса — средняя нагрузка за время жизни по ps (100% = один логический CPU; многопоточные процессы могут превышать 100%). Последний CPU — последнее известное ядро планировщика, не закрепление. RSS — резидентная память, общие страницы могут учитываться в нескольких процессах.','Process CPU is lifetime average from ps (100% = one logical CPU; multithreaded processes may exceed 100%). Last CPU is the last scheduled logical processor, not affinity. RSS is resident memory; shared pages may be counted in several processes.')}</p>
      {processTable(tr('20 процессов по CPU','Top 20 by CPU'),snapshot.processes)}
      {processTable(tr('20 процессов по RAM','Top 20 by RAM'),snapshot.memoryProcesses)}
    </>}
  </section>;
}
