import {useState} from 'react';
import {invoke} from './logged-invoke';
import {ResultTable,Pager} from './ui-common';
import {errorText} from './ipc';
import {filterRows,type DiagnosticView,type DiagnosticSnapshot} from './diagnostics-model';
type Props={ready:boolean;tr:(ru:string,en:string)=>string;initial?:DiagnosticView};
const views:DiagnosticView[]=['interfaces','connections','routes','neighbors'];

export function DiagnosticsPanel({ready,tr,initial='interfaces'}:Props){
  const [view,setView]=useState<DiagnosticView>(initial);
  const [data,setData]=useState<Partial<Record<DiagnosticView,{snapshot:DiagnosticSnapshot;time:string}>>>({});
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [query,setQuery]=useState('');
  const [listen,setListen]=useState(false);
  const [page,setPage]=useState(0);
  const current=data[view];
  const names:Record<DiagnosticView,string>={interfaces:tr('Интерфейсы','Interfaces'),connections:tr('Соединения (Netstat)','Connections (Netstat)'),routes:tr('Маршруты','Routes'),neighbors:tr('Соседи (ARP / NDP)','Neighbors (ARP / NDP)')};
  const hints:Record<DiagnosticView,string>={interfaces:tr('IP, маски и шлюзы сетевых адаптеров','Adapter IPs, masks and gateways'),connections:tr('Какие порты слушает компьютер и какие соединения открыты','Local listeners and active connections'),routes:tr('Через какой шлюз и адаптер отправляется трафик','Gateway and interface used for traffic'),neighbors:tr('Известные IP и MAC устройств в локальном сегменте; помогает найти конфликт IP','Known IP and MAC addresses on local link; helps investigate IP conflicts')};
  const headers:Record<DiagnosticView,string[]>={
    interfaces:[tr('Адаптер','Adapter'),'Index',tr('Состояние','State'),'MAC','MTU',tr('IP / префикс','IP / prefix'),tr('Шлюзы','Gateways'),'DNS'],
    connections:[tr('Протокол','Protocol'),tr('Локальный адрес','Local address'),tr('Удалённый адрес','Remote address'),tr('Состояние','State'),'PID / Process'],
    routes:[tr('Назначение','Destination'),tr('Шлюз','Gateway'),tr('Интерфейс','Interface'),tr('Метрика','Metric')],
    neighbors:['IP','MAC',tr('Интерфейс','Interface'),tr('Состояние','State')]
  };
  const rows=current?filterRows(current.snapshot.data,query,listen):[];
  const pageSize=100;
  const lastPage=Math.max(0,Math.ceil(rows.length/pageSize)-1);
  const displayedPage=Math.min(page,lastPage);
  async function refresh(){
    setPending(true);setError('');
    const requested=view;
    try{
      const snapshot=await invoke<DiagnosticSnapshot>('diagnostics_read',{view:requested});
      if(snapshot.data.kind!==requested)throw new Error('Unexpected snapshot type');
      setData(previous=>({...previous,[requested]:{snapshot,time:new Date().toISOString()}}));setPage(0);
    }catch(e){setError(errorText(e));}finally{setPending(false);}
  }
  return <section className="panel diagnostics-panel" aria-busy={pending}>
    <div className="diag-tabs" role="group" aria-label={tr('Диагностика','Diagnostics')}>
      {views.map(v=><button key={v} title={hints[v]} aria-pressed={view===v} className={view===v?'selected':''} disabled={pending} onClick={()=>{setView(v);setQuery('');setPage(0);setError('');}}>{names[v]}</button>)}
    </div>
    <p className="muted">{tr('Локальный снимок состояния. Настройки не изменяются, внешние запросы не выполняются.','Local read-only snapshot. No configuration changes or external queries.')}</p>
    <p className="muted">{hints[view]}</p>
    <div className="diag-tools"><button className="primary" disabled={!ready||pending} onClick={()=>void refresh()}>{pending?tr('Чтение…','Reading…'):tr('Обновить','Refresh')}</button>
      <input aria-label={tr('Поиск','Search')} placeholder={tr('Фильтр таблицы','Filter table')} value={query} onChange={e=>{setQuery(e.target.value);setPage(0);}}/>
      {view==='connections'&&<label className="check"><input type="checkbox" checked={listen} onChange={e=>{setListen(e.target.checked);setPage(0);}}/>{tr('Только TCP LISTEN','TCP LISTEN only')}</label>}
    </div>
    {pending&&<div role="status" className="ui-status" data-tone="busy"><progress aria-label={tr('Чтение снимка','Reading snapshot')}/><span>{tr('Чтение состояния Windows. Может занять несколько секунд.','Reading Windows state. This may take a few seconds.')}{current?' · '+tr('Пока показан предыдущий снимок','Previous snapshot remains visible'):''}</span></div>}
    {error&&<p role="alert" className="error">{error}{current?' · '+tr('Показан предыдущий снимок','Showing previous snapshot'):''}</p>}
    {current?<><p className="muted">{current.snapshot.source} · {current.time} · {rows.length}/{current.snapshot.data.rows.length} {tr('строк','rows')}{current.snapshot.truncated?' · '+tr('Достигнут лимит строк','Row limit reached'):''}</p>
      {view==='interfaces'&&<p className="muted">{tr('Пустые DNS и шлюзы означают отсутствие доступных данных. На Linux DNS по интерфейсам пока не определяется.','Empty DNS/gateway cells mean no available data. Linux per-interface DNS is not implemented yet.')}</p>}
      {view==='connections'&&<p className="muted">{tr('PID и процесс отображаются при доступных правах. UDP endpoint не равнозначен TCP LISTEN.','PID and process depend on permissions. A UDP endpoint is not a TCP listener.')}</p>}
      {view==='routes'&&<p className="muted">{tr('Linux: основные IPv4/IPv6 таблицы маршрутов (main). Политики маршрутизации не показаны.','Linux: main IPv4/IPv6 routing tables. Policy routing is not shown.')}</p>}
      {view==='neighbors'&&<p className="muted">{tr('ARP сопоставляет IPv4 с MAC-адресом, NDP выполняет аналогичную задачу для IPv6. Это существующий кэш соседей, не сканер. Отсутствие записи не означает отсутствие устройства.','Existing neighbor cache only. A missing entry does not imply that a device is absent.')}</p>}
      <ResultTable key={view} tr={tr} label={names[view]} headers={headers[view]} rows={rows.slice(displayedPage*pageSize,(displayedPage+1)*pageSize)}/>
      {lastPage>0&&<Pager page={displayedPage} count={lastPage+1} onChange={setPage} tr={tr}/>}
    </>:<p className="muted">{pending?tr('Ожидается первый снимок.','Waiting for the first snapshot.'):tr('Нажмите «Обновить» для получения фактических данных.','Click Refresh to read actual data.')}</p>}
    <p className="muted">{tr('Брандмауэр доступен отдельным инструментом в режиме чтения и подготовки правил. Расширенная диагностика DHCP запланирована.','Firewall is a separate read-only inventory and rule-planning tool. Extended DHCP diagnostics are planned.')}</p>
  </section>;
}
