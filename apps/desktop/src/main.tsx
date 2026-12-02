import React, {useEffect,useRef,useState} from 'react';
import {createRoot} from 'react-dom/client';
import {active,api,errorText,type Calculation,type Capability,type History,type Job,type Settings} from './ipc';
import {parseHosts,parsePorts} from './validation';
import {initialLayout,layoutKey,loadLayout,openPanel,type PanelId} from './layout';
import {panels,moduleOrder,quickOrder} from './panels';
import {PingPanel,usePing} from './ping-panel';
import {pingActive} from './ping-model';
import {DiagnosticsPanel} from './diagnostics-panel';
import {IpAdvanced} from './ip-advanced';
import {DnsPanel} from './dns-panel';
import {RdapPanel} from './rdap-panel';
import {TracePanel,useTrace,traceActive} from './trace-panel';
import './style.css';

const states:Record<string,string>={running:'Выполняется',cancelling:'Отмена',saving:'Сохранение',completed:'Завершено',failed:'Ошибка',cancelled:'Отменено',interrupted:'Прервано',open:'Открыт',refused:'Отказ',timeout:'Таймаут',unreachable:'Недоступен',unknown:'Неизвестно'};
function App(){
  const [settings,setSettings]=useState<Settings>({locale:'ru',theme:'system'});
  const [cap,setCap]=useState<Capability|null>(null);
  const [layout,setLayout]=useState(loadLayout);
  const [visited,setVisited]=useState<PanelId[]>(()=>[layout.selected]);
  const [layoutSaved,setLayoutSaved]=useState(true);
  const [input,setInput]=useState('192.168.50.106/24');
  const [calc,setCalc]=useState<Calculation|null>(null);
  const [hosts,setHosts]=useState('127.0.0.1');
  const [ports,setPorts]=useState('22, 80, 443');
  const [timeout,setTimeoutValue]=useState(1000);
  const [authorized,setAuthorized]=useState(false);
  const [job,setJob]=useState<Job|null>(null);
  const [history,setHistory]=useState<History[]>([]);
  const [selectedHistory,setSelectedHistory]=useState<string|null>(null);
  const [error,setError]=useState('');
  const [pending,setPending]=useState(false);
  const [settingsPending,setSettingsPending]=useState(false);
  const [ready,setReady]=useState(false);
  const ping=usePing(ready);
  const trace=useTrace(ready);
  const requestInFlight=useRef(false);
  const tr=(ru:string,en:string)=>settings.locale==='ru'?ru:en;
  const stateLabel=(state:string)=>settings.locale==='ru'?(states[state]??state):state;
  useEffect(()=>{
    let disposed=false;
    Promise.all([api.settings(),api.capabilities(),api.history()]).then(([s,c,h])=>{
      if(!disposed){setSettings(s);setCap(c);setHistory(h);setReady(true);}
    }).catch(e=>{if(!disposed)setError(errorText(e));});
    return()=>{disposed=true;};
  },[]);
  useEffect(()=>{
    document.documentElement.lang=settings.locale;
    document.documentElement.dataset.theme=settings.theme;
  },[settings]);
  useEffect(()=>{
    if(!ready)return;
    let disposed=false;
    const poll=async()=>{
      if(requestInFlight.current)return;
      requestInFlight.current=true;
      try{const j=await api.current();if(!disposed)setJob(j);}
      catch(e){if(!disposed)setError(errorText(e));}
      finally{requestInFlight.current=false;}
    };
    void poll();
    const timer=window.setInterval(()=>void poll(),500);
    return()=>{disposed=true;window.clearInterval(timer);};
  },[ready]);
  useEffect(()=>{
    if(!job||active(job))return;
    let disposed=false;
    api.history().then(h=>{if(!disposed)setHistory(h);}).catch(e=>{if(!disposed)setError(errorText(e));});
    return()=>{disposed=true;};
  },[job?.id,job?.state]); // refresh history only on state transitions, not every poll
  async function calculate(){
    setError('');setCalc(null);
    try{setCalc(await api.calculate(input));}catch(e){setError(errorText(e));}
  }
  async function start(){
    setError('');setPending(true);
    try{
      const selectedHosts=parseHosts(hosts),selectedPorts=parsePorts(ports);
      if(selectedHosts.length*selectedPorts.length>256)throw new Error('Maximum 256 endpoints');
      await api.start({hosts:selectedHosts,ports:selectedPorts,timeoutMs:timeout,authorized});
      setJob(await api.current());
      setAuthorized(false);
    }catch(e){setError(errorText(e));}finally{setPending(false);}
  }
  async function stop(){
    if(!job)return;
    try{await api.cancel(job.id);setJob(await api.current());}catch(e){setError(errorText(e));}
  }
  async function changeSettings(next:Settings){
    setSettingsPending(true);
    try{await api.saveSettings(next);setSettings(next);}catch(e){setError(errorText(e));}finally{setSettingsPending(false);}
  }
  const resultRows=(results:Job['results'])=><div className="table-scroll"><table><thead><tr><th>{tr('Адрес и порт','Endpoint')}</th><th>{tr('Состояние','State')}</th><th>{tr('Время, мс','Elapsed, ms')}</th></tr></thead><tbody>{results.map(p=><tr key={p.endpoint}><td className="mono">{p.endpoint}</td><td className={'state '+p.state}>{stateLabel(p.state)}</td><td>{p.elapsed_ms}</td></tr>)}</tbody></table>{!results.length&&<p className="muted">{tr('Нет результатов','No results')}</p>}</div>;
  const saved=history.find(h=>h.id===selectedHistory);
  useEffect(()=>{
    try{localStorage.setItem(layoutKey,JSON.stringify(layout));setLayoutSaved(true);}
    catch{setLayoutSaved(false);}
  },[layout]);
  const open=(id:PanelId)=>{setVisited(current=>current.includes(id)?current:[...current,id]);setLayout(current=>openPanel(current,id));};
  const reset=()=>{open(initialLayout().selected);};
  const name=(id:PanelId)=>settings.locale==='ru'?panels[id].ru:panels[id].en;
  const detail=(id:PanelId)=>settings.locale==='ru'?panels[id].detailRu:panels[id].detail;
  const quickName=(id:PanelId)=>id==='scan'?tr('Сканер портов','Port scanner'):name(id);
  const selected=layout.selected;
  function renderPanel(id:PanelId){
    switch(id){
      case 'trace':return <TracePanel trace={trace} ready={ready} tr={tr}/>;
      case 'whois':return <RdapPanel ready={ready} tr={tr}/>;
      case 'dns':return <DnsPanel ready={ready} tr={tr}/>;
      case 'diagnostics':return <DiagnosticsPanel key="diagnostics" ready={ready} tr={tr}/>;
      case 'netstat':return <DiagnosticsPanel key="netstat" ready={ready} tr={tr} initial="connections"/>;
      case 'ping':return <PingPanel ping={ping} ready={ready} tr={tr}/>;
      case 'ip':return <section className="panel"><h2>{tr('IPv4 / IPv6','IPv4 / IPv6')}</h2><p className="muted">{tr('Локальный расчёт без сетевых запросов.','Local calculation without network requests.')}</p><form onSubmit={e=>{e.preventDefault();void calculate();}} className="form-row"><label>{tr('IP-адрес / префикс или маска','IP address / prefix or mask')}<input value={input} onChange={e=>{setInput(e.target.value);setCalc(null);}} maxLength={128} required spellCheck={false}/></label><button className="primary" disabled={!ready}>{tr('Рассчитать','Calculate')}</button></form>
          {calc&&<dl className="results">{Object.entries({[tr('Сеть','Network')]:calc.network+'/'+calc.prefix,[tr('Маска','Netmask')]:calc.netmask,[tr('Broadcast','Broadcast')]:calc.broadcast,[tr('Первый адрес','First address')]:calc.first,[tr('Последний адрес','Last address')]:calc.last,[tr('Всего адресов','Total addresses')]:calc.address_count,[tr('Доступных IPv4','Usable IPv4')]:calc.usable_count}).map(([key,value])=><div key={key}><dt>{key}</dt><dd>{value??'—'}</dd></div>)}</dl>}
        <IpAdvanced key={input} cidr={input} ready={ready} tr={tr}/>
        </section>;
      case 'scan':return <section className="panel"><h2>{tr('Проверка TCP-соединения','TCP connect probe')}</h2><p className="muted">{tr('Только выбранные IP. До 256 комбинаций, 32 одновременных соединения. Без ICMP и определения сервиса.','Selected IPs only. Up to 256 endpoints, 32 concurrent connects. No ICMP or service detection.')}</p>
          <form onSubmit={e=>{e.preventDefault();void start();}} className="scan-form">
            <label>{tr('IP-адреса (через пробел или запятую)','IP addresses (space or comma separated)')}<textarea value={hosts} maxLength={16000} onChange={e=>{setHosts(e.target.value);setAuthorized(false);}} disabled={pending||active(job)} spellCheck={false} required/></label>
            <label>{tr('Порты или диапазоны','Ports or ranges')}<input value={ports} maxLength={2000} onChange={e=>{setPorts(e.target.value);setAuthorized(false);}} disabled={pending||active(job)} required/></label>
            <label>{tr('Таймаут, мс','Timeout, ms')}<select value={timeout} onChange={e=>setTimeoutValue(Number(e.target.value))} disabled={pending||active(job)}>{[1000,2000,3000].map(n=><option key={n}>{n}</option>)}</select></label>
            <label className="check"><input type="checkbox" checked={authorized} onChange={e=>setAuthorized(e.target.checked)} disabled={pending||active(job)}/>{tr('Подтверждаю право проверять выбранные устройства.','I am authorized to probe the selected devices.')}</label>
            <div className="actions"><button className="primary" disabled={!ready||!cap?.tcpConnect||!authorized||pending||active(job)}>{tr('Запустить','Start')}</button><button type="button" onClick={()=>void stop()} disabled={!job||job.state!=='running'}>{tr('Остановить','Stop')}</button></div>
          </form>
          {job&&<><div className="job-line"><strong>{stateLabel(job.state)}</strong><span>{job.results.length}/{job.total}</span></div><progress value={job.results.length} max={job.total}/>{!active(job)&&!job.history_saved&&<p role="alert" className="error">{tr('Результат не сохранён в историю.','Results were not saved to history.')}</p>}{resultRows(job.results)}</>}
        </section>;
      case 'history':return <section className="panel"><h2>{tr('Последние 20 заданий','Last 20 jobs')}</h2><button onClick={()=>api.history().then(setHistory).catch(e=>setError(errorText(e)))} disabled={!ready}>{tr('Обновить','Refresh')}</button>
          {!history.length?<p className="muted">{tr('История пока пуста.','No history yet.')}</p>:<div className="history">{history.map(h=><button className={selectedHistory===h.id?'selected':''} key={h.id} onClick={()=>setSelectedHistory(h.id)}>{h.updatedAt} UTC · {stateLabel(h.state)} · {h.snapshot.results?.length??0}/{h.snapshot.total}</button>)}</div>}
          {saved&&resultRows(saved.snapshot.results??[])}
        </section>;
      default:return <section className="planned-panel"><div className="planned-icon">{panels[id].symbol}</div><strong>{tr('Запланировано','Planned')} · {panels[id].stage}</strong><p className="muted">{detail(id)}</p><small>{tr('Дорожная карта: docs/roadmap.md','Roadmap: docs/roadmap.md')}</small></section>;
    }
  }
  return <div className="shell studio-shell">
    <header className="studio-top"><div className="brand"><span className="mark">N</span>NetStudio <small>0.1.0 · DEV</small></div><div className="workspace-top"><span>{tr('Рабочее пространство:','Workspace:')}</span><strong>{tr('Локальный проект','Local workspace')}</strong><button onClick={reset} title={tr('Вернуться к сканеру','Return to scanner')}>{tr('На главную','Home')}</button></div><div className="top-controls">
      <label>{tr('Язык','Language')} <select disabled={!ready||settingsPending} value={settings.locale} onChange={e=>void changeSettings({...settings,locale:e.target.value as Settings['locale']})}><option value="ru">RU</option><option value="en">EN</option></select></label>
      <label>{tr('Тема','Theme')} <select disabled={!ready||settingsPending} value={settings.theme} onChange={e=>void changeSettings({...settings,theme:e.target.value as Settings['theme']})}><option value="system">{tr('Системная','System')}</option><option value="dark">{tr('Тёмная','Dark')}</option><option value="light">{tr('Светлая','Light')}</option></select></label>
    </div></header>
    <aside className="studio-sidebar"><button className="nav home" onClick={reset}>⌂ {tr('Рабочее пространство','Workspace')}</button>
      <div className="section-label">{tr('МОДУЛИ','MODULES')}</div>
      {moduleOrder.map(id=><button key={id} onClick={()=>open(id)} className={'nav module-nav module-'+id+(layout.selected===id?' selected':'')}><span className="module-symbol">{panels[id].symbol}</span><span><strong>{name(id)}</strong><small>{detail(id)}</small></span></button>)}
      <div className="section-label">{tr('БЫСТРЫЕ ИНСТРУМЕНТЫ','QUICK TOOLS')}</div>
      {quickOrder.map(id=><button key={id} className={'nav quick-nav'+(selected===id?' selected':'')} aria-current={selected===id?'page':undefined} onClick={()=>open(id)}><span className="module-symbol">{panels[id].symbol}</span>{quickName(id)}</button>)}
      <button className={'nav quick-nav'+(selected==='history'?' selected':'')} onClick={()=>open('history')}><span className="module-symbol">◷</span>{tr('История проверок','Scan history')}</button>
      <div className="section-label">{tr('ПОДКЛЮЧЕНИЯ','CONNECTIONS')}</div>
      <div className="connections-empty"><p>{tr('Нет сохранённых подключений','No saved connections')}</p><small>{tr('Профили SSH/SFTP — этап E2','SSH/SFTP profiles — E2')}</small><button className="nav quick-nav" onClick={()=>open('sftp')}>SFTP</button></div>
    </aside>
    <main className="studio-main">
      <div className="work-context-bar"><strong>{tr('Рабочее пространство','Workspace')}</strong><span>{tr('Инструменты /','Tools /')} {name(selected)}</span></div>
      {error&&<div role="alert" className="error">{error}<button onClick={()=>setError('')} aria-label={tr('Закрыть','Dismiss')}>×</button></div>}
      {!ready&&<p className="muted ipc-notice">{tr('Ожидание локального IPC. Запустите desktop-приложение.','Waiting for local IPC. Run the desktop application.')}</p>}
      <div className="workspace-split">
        <div className="workspace-context">
          <article className="dock-panel context-panel"><div className="dock-heading"><span className="dock-title">{tr('Состояние рабочего пространства','Workspace status')}</span></div>
            <div className="dock-content context-content">
              <p className="context-caption">{tr('Активные и последние задания','Active and latest jobs')}</p>
              <div className="task-summary"><button onClick={()=>open('scan')}><span>TCP Scanner</span><strong>{job?stateLabel(job.state):'—'}</strong></button>{job&&<><progress max={job.total} value={job.results.length}/><small>{job.results.length} / {job.total}</small></>}</div>
              <div className="task-summary"><button onClick={()=>open('ping')}><span>Ping</span><strong>{ping.job?stateLabel(ping.job.state):'—'}</strong></button>{ping.job&&<small>{ping.job.target} · {ping.job.completed}/{ping.job.count??'∞'}</small>}</div>
              <div className="task-summary"><button onClick={()=>open('trace')}><span>Traceroute</span><strong>{trace.job?stateLabel(trace.job.state):'—'}</strong></button>{trace.job&&<small>{trace.job.target}</small>}</div>
              <dl className="context-info"><dt>{tr('Платформа','Platform')}</dt><dd>{cap?cap.os+' / '+cap.arch:'—'}</dd><dt>{tr('Хранилище','Storage')}</dt><dd>{ready?'SQLite':'—'}</dd></dl>
            </div>
          </article>
          <article className="dock-panel context-panel"><div className="dock-heading"><span className="dock-title">{tr('Последние проверки TCP','Recent TCP checks')}</span><button className="context-link" onClick={()=>open('history')}>{tr('История','History')}</button></div>
            <div className="dock-content context-content">{history.length?<div className="history-list">{history.slice(0,10).map(h=><button key={h.id} onClick={()=>{setSelectedHistory(h.id);open('history');}}><span>{h.updatedAt} UTC</span><strong>{stateLabel(h.state)} · {h.snapshot.results?.length??0}/{h.snapshot.total}</strong></button>)}</div>:<p className="muted">{tr('История пока пуста.','No history yet.')}</p>}</div>
          </article>
        </div>
        <article className="dock-panel focused active-tool">
          <div className="dock-heading"><span className="dock-title"><span className={'module-symbol module-'+selected}>{panels[selected].symbol}</span>{name(selected)}</span><small>{tr('Активный инструмент','Active tool')}</small></div>
          <div className="dock-content tool-content">{visited.map(id=><div key={id} hidden={id!==selected} className="tool-session">{renderPanel(id)}</div>)}</div>
        </article>
      </div>
    </main>
    <footer className="studio-footer"><div className="footer-status"><span className={'status-dot '+(!ready?'offline':'')}/>{ready?tr('Локальный режим','Local mode'):tr('IPC недоступен','IPC unavailable')}<span>{cap?cap.os+' / '+cap.arch:'—'}</span><span>{layoutSaved?tr('Раскладка сохранена','Layout saved'):tr('Раскладка не сохранена','Layout not saved')}</span><span>{active(job)?stateLabel(job!.state):pingActive(ping.job)?'Ping: '+stateLabel(ping.job!.state):traceActive(trace.job)?'Trace: '+stateLabel(trace.job!.state):tr('Нет активного задания','No active job')}</span>{job?.state==='running'&&<button onClick={()=>void stop()}>{tr('Стоп TCP','Stop TCP')}</button>}{ping.job?.state==='running'&&<button onClick={()=>void ping.stop()}>{tr('Стоп Ping','Stop Ping')}</button>}{trace.job?.state==='running'&&<button onClick={()=>void trace.stop()}>{tr('Стоп Trace','Stop Trace')}</button>}</div></footer>
  </div>;
}
createRoot(document.getElementById('root')!).render(<React.StrictMode><App/></React.StrictMode>);
