import React, {useEffect,useMemo,useRef,useState} from 'react';
import {createRoot} from 'react-dom/client';
import {active,api,errorText,type Calculation,type Capability,type Job,type Settings,type ScanMode} from './ipc';
import {ResultTable,Pager,TaskProgress,TaskNotice} from './ui-common';
import {formatScanTime,scanRate,scanEta} from './scan-metrics';
import {parseHosts,parsePorts,MAX_SCAN_ENDPOINTS,scanPreview} from './validation';
import {initialLayout,loadLayout,openPanel,type PanelId} from './layout';
import {panels,moduleOrder,quickOrder,canonicalPanel,panelReadiness} from './panels';
import {toolHelp} from './tool-help';
import {PingPanel,usePing} from './ping-panel';
import {SubnetPing} from './subnet-ping';
import {pingActive} from './ping-model';
import {DiagnosticsPanel} from './diagnostics-panel';
import {AdaptPanel} from './adapt-panel';
import {FirewallPanel} from './firewall-panel';
import {CapturePanel} from './capture-panel';
import {IpAdvanced} from './ip-advanced';
import {DnsPanel} from './dns-panel';
import {RdapPanel} from './rdap-panel';
import {TracePanel,useTrace,traceActive} from './trace-panel';
import {RemoteWorkspace} from './remote-workspace';
import {FtpPanel} from './ftp-panel';
import {profileApi,type SshProfile} from './ssh-profiles';
import {LogPanel} from './log-panel';
import {SpeedPanel} from './speed-panel';
import {reportFrontend} from './logged-invoke';
import {APP_VERSION} from './app-version';
import './style.css';
window.addEventListener('error',()=>reportFrontend('ui_error'));
window.addEventListener('unhandledrejection',()=>reportFrontend('unhandled_rejection'));

const states:Record<string,string>={running:'Выполняется',cancelling:'Отмена',saving:'Сохранение',completed:'Завершено',failed:'Ошибка',cancelled:'Отменено',interrupted:'Прервано',open:'Открыт',refused:'Отказ',timeout:'Таймаут',unreachable:'Недоступен',unknown:'Неизвестно'};
function App(){
  const [settings,setSettings]=useState<Settings>({locale:'ru',theme:'system'});
  const [cap,setCap]=useState<Capability|null>(null);
  const [layout,setLayout]=useState(loadLayout);
  const [visited,setVisited]=useState<PanelId[]>(()=>layout.selected?[layout.selected]:[]);
  const [input,setInput]=useState('192.168.50.106/24');
  const [calc,setCalc]=useState<Calculation|null>(null);
  const [hosts,setHosts]=useState('127.0.0.1');
  const [ports,setPorts]=useState('22, 80, 443');
  const preview=useMemo(()=>scanPreview(hosts,ports),[hosts,ports]);
  const [timeout,setTimeoutValue]=useState(1000);
  const [scanLoad,setScanLoad]=useState<ScanMode>('standard');
  const [onlyOpen,setOnlyOpen]=useState(true);
  const [scanPage,setScanPage]=useState(0);
  const [scanMode,setScanMode]=useState<'tcp'|'subnet'>('tcp');
  const [subnetBusy,setSubnetBusy]=useState(false);
  const [job,setJob]=useState<Job|null>(null);
  const [error,setError]=useState('');
  const [pending,setPending]=useState(false);
  const [stopping,setStopping]=useState(false);
  const [scanSyncLost,setScanSyncLost]=useState(false);
  const [settingsPending,setSettingsPending]=useState(false);
  const [ready,setReady]=useState(false);
  const [profiles,setProfiles]=useState<SshProfile[]>([]);
  const ping=usePing(ready);
  const trace=useTrace(ready);
  const requestInFlight=useRef(false);
  const scanMutation=useRef(false);
  const scanGeneration=useRef(0);
  const [scanRefresh,setScanRefresh]=useState(0);
  async function refreshProfiles(){
    const value=await profileApi.list();
    setProfiles(value);
  }
  useEffect(()=>{
    if(!ready)return;
    let alive=true;
    profileApi.list().then(value=>{if(alive)setProfiles(value);}).catch(e=>{if(alive)setError(errorText(e));});
    return()=>{alive=false;};
  },[ready]);
  const tr=(ru:string,en:string)=>settings.locale==='ru'?ru:en;
  const stateLabel=(state:string)=>settings.locale==='ru'?(states[state]??state):state;
  useEffect(()=>{
    let disposed=false;
    Promise.all([api.settings(),api.capabilities()]).then(([s,c])=>{
      if(!disposed){setSettings(s);setCap(c);setReady(true);}
    }).catch(e=>{if(!disposed)setError(errorText(e));});
    return()=>{disposed=true;};
  },[]);
  useEffect(()=>{
    document.documentElement.lang=settings.locale;
    document.documentElement.dataset.theme=settings.theme;
  },[settings]);
  useEffect(()=>{
    if(!ready)return;
    let disposed=false,timer:number|undefined;
    const schedule=(delay:number)=>{if(!disposed)timer=window.setTimeout(()=>void poll(),delay);};
    const poll=async()=>{
      if(disposed)return;
      if(requestInFlight.current||scanMutation.current){schedule(100);return;}
      requestInFlight.current=true;
      const generation=scanGeneration.current;
      try{
        const j=await api.current(scanPage,onlyOpen);
        if(!disposed&&generation===scanGeneration.current){
          setJob(j);setScanSyncLost(false);
          if(active(j))schedule(layout.selected==='scan'&&scanMode==='tcp'?500:1200);
        }else if(!disposed)schedule(100);
      }catch(e){if(!disposed&&generation===scanGeneration.current){setError(errorText(e));setScanSyncLost(true);schedule(2000);}else if(!disposed)schedule(100);}
      finally{requestInFlight.current=false;}
    };
    void poll();
    return()=>{disposed=true;if(timer!==undefined)window.clearTimeout(timer);};
  },[ready,scanPage,onlyOpen,scanRefresh,layout.selected,scanMode]);
  async function calculate(){
    setError('');setCalc(null);
    try{setCalc(await api.calculate(input));}catch(e){setError(errorText(e));}
  }
  async function start(){
    if(!ready||subnetBusy||pending||stopping||scanSyncLost||active(job)||scanMutation.current||preview.issue)return;
    scanMutation.current=true;scanGeneration.current++;
    setError('');setPending(true);setScanPage(0);
    try{
      const selectedHosts=parseHosts(hosts),selectedPorts=parsePorts(ports);
      if(selectedHosts.length*selectedPorts.length>MAX_SCAN_ENDPOINTS)throw new Error(tr('Максимум 65535 комбинаций IP × порт за запуск. Полный диапазон — для одного IP.','Maximum 65535 IP × port combinations per run. Full range is available for one IP.'));
      await api.start({hosts:selectedHosts,ports:selectedPorts,timeoutMs:timeout,mode:scanLoad,authorized:true});
      setJob(await api.current(0,onlyOpen));
    }catch(e){setError(errorText(e));setScanSyncLost(true);}finally{scanMutation.current=false;setPending(false);setScanRefresh(v=>v+1);}
  }
  async function stop(){
    if(!job||job.state!=='running'||scanMutation.current)return;
    scanMutation.current=true;scanGeneration.current++;setStopping(true);setError('');
    try{await api.cancel(job.id);setJob(await api.current(scanPage,onlyOpen));}catch(e){setError(errorText(e));setScanSyncLost(true);}finally{scanMutation.current=false;setStopping(false);setScanRefresh(v=>v+1);}
  }
  async function changeSettings(next:Settings){
    setSettingsPending(true);
    try{await api.saveSettings(next);setSettings(next);}catch(e){setError(errorText(e));}finally{setSettingsPending(false);}
  }
  const resultRows=(snapshot:Job)=><><ResultTable tr={tr} label={tr('Результаты сканирования TCP','TCP scan results')} headers={[tr('Адрес и порт','Endpoint'),tr('Состояние','State'),tr('Время, мс','Elapsed, ms')]} rows={snapshot.results.map(p=>[p.endpoint,stateLabel(p.state),p.elapsed_ms])} cellClass={(row,column)=>column===0?'mono':column===1?'state '+snapshot.results[row].state:undefined}/>{snapshot.page_count>1&&<Pager page={snapshot.page} count={snapshot.page_count} onChange={setScanPage} tr={tr}/>}</>;
  const open=(requested:PanelId)=>{const id=canonicalPanel(requested);setVisited(current=>current.includes(id)?current:[...current,id]);setLayout(current=>openPanel(current,id));};
  const reset=()=>{setLayout(initialLayout());};
  const name=(id:PanelId)=>settings.locale==='ru'?panels[id].ru:panels[id].en;
  const detail=(id:PanelId)=>settings.locale==='ru'?panels[id].detailRu:panels[id].detail;
  const selected=layout.selected;
  const readiness=(id:PanelId)=>{const state=panelReadiness(id);return state==='planned'?tr('Запланировано','Planned'):state==='partial'?tr('Частично','Partial'):null;};
  function renderPanel(id:PanelId){
    switch(id){
      case 'ftp':return <FtpPanel visible={selected==='ftp'} ready={ready} tr={tr}/>;
      case 'remote':return <RemoteWorkspace visible={selected==='remote'} ready={ready} tr={tr} profiles={profiles} refreshProfiles={refreshProfiles}/>;
      case 'speed':return <SpeedPanel ready={ready} visible={selected==='speed'} tr={tr}/>;
      case 'trace':return <TracePanel trace={trace} ready={ready} tr={tr}/>;
      case 'whois':return <RdapPanel ready={ready} tr={tr}/>;
      case 'dns':return <DnsPanel ready={ready} tr={tr}/>;
      case 'logs':return <LogPanel ready={ready} tr={tr}/>;
      case 'packet':case 'pktmon':return <CapturePanel ready={ready} tr={tr}/>;
      case 'firewall':return <FirewallPanel ready={ready} tr={tr}/>;
      case 'adapt':return <AdaptPanel ready={ready} tr={tr}/>;
      case 'diagnostics':return <DiagnosticsPanel key="diagnostics" ready={ready} tr={tr}/>;
      case 'ping':return <PingPanel ping={ping} ready={ready} tr={tr}/>;
      case 'ip':return <section className="panel"><h2>{tr('IPv4 / IPv6','IPv4 / IPv6')}</h2><p className="muted">{tr('Введите IP и маску: например 192.168.50.106/24. Калькулятор покажет границы подсети, маску и диапазон адресов для устройств. Не проверяет занятость адресов.','Enter IP and prefix, e.g. 192.168.50.106/24. Calculates subnet boundaries, mask and device address range; does not check address occupancy.')}</p><form onSubmit={e=>{e.preventDefault();void calculate();}} className="form-row"><label>{tr('IP-адрес / префикс или маска','IP address / prefix or mask')}<input value={input} onChange={e=>{setInput(e.target.value);setCalc(null);}} maxLength={128} required spellCheck={false}/></label><button className="primary" disabled={!ready}>{tr('Рассчитать','Calculate')}</button></form>
          {calc&&<dl className="results">{Object.entries({[tr('Сеть','Network')]:calc.network+'/'+calc.prefix,[tr('Маска','Netmask')]:calc.netmask,[tr('Broadcast','Broadcast')]:calc.broadcast,[tr('Первый адрес устройства','First host address')]:calc.first,[tr('Последний адрес устройства','Last host address')]:calc.last,[tr('Всего адресов','Total addresses')]:calc.address_count,[tr('Доступных IPv4','Usable IPv4')]:calc.usable_count}).map(([key,value])=><div key={key}><dt>{key}</dt><dd>{value??'—'}</dd></div>)}</dl>}
        <details><summary>{tr('Дополнительные операции с подсетями','Advanced subnet operations')}</summary><IpAdvanced key={input} cidr={input} ready={ready} tr={tr}/></details>
        </section>;
      case 'scan':return <div><div className="diag-tabs network-tabs" role="group" aria-label={tr('Режим сканирования','Scan mode')}><button aria-pressed={scanMode==='tcp'} className={scanMode==='tcp'?'selected':''} title={tr('Проверить доступность TCP-портов','Check reachable TCP ports')} disabled={subnetBusy} onClick={()=>setScanMode('tcp')}>{tr('Сканирование портов','Port scan')}</button><button aria-pressed={scanMode==='subnet'} className={scanMode==='subnet'?'selected':''} title={tr('Проверить, какие IP отвечают на Ping','Discover IPs responding to Ping')} disabled={pending||stopping||scanSyncLost||active(job)} onClick={()=>setScanMode('subnet')}>{tr('Поиск устройств в подсети','Subnet discovery')}</button></div><section className="panel network-tool" hidden={scanMode!=='tcp'}><h2>{tr('Сканер портов','Port scanner')}</h2><p className="muted">{tr('Проверка доступности TCP-портов на указанных разрешённых IP. До 65535 комбинаций IP × порт. Выберите нагрузку с учётом возможностей оборудования. Таймаут не означает, что устройство выключено или адрес свободен.','Check TCP ports on explicitly selected authorized IPs. Up to 65535 IP × port combinations. Select a load suitable for the equipment. A timeout does not prove that a device is offline or an address is free.')}</p>
          <form onSubmit={e=>{e.preventDefault();void start();}} className="scan-form network-form">
            <label>{tr('IP-адреса (через пробел или запятую)','IP addresses (space or comma separated)')}<textarea value={hosts} maxLength={16000} onChange={e=>{setHosts(e.target.value);}} disabled={pending||active(job)} spellCheck={false} required/></label>
            <label>{tr('Порты или диапазоны','Ports or ranges')}<input value={ports} maxLength={2000} onChange={e=>{setPorts(e.target.value);}} disabled={pending||active(job)} required/></label><div className="actions"><button type="button" title={tr('Все 65535 TCP-портов одного IP','All 65535 TCP ports of one IP')} disabled={pending||active(job)} onClick={()=>setPorts('1-65535')}>{tr('Все порты (1–65535)','All ports (1–65535)')}</button><button type="button" disabled={pending||active(job)} onClick={()=>setPorts('22, 80, 443, 5432, 8080, 8443, 9291')}>{tr('Частые порты','Common ports')}</button></div>
            <div className="network-preview" aria-label={tr('Объём задания','Scan workload')}>{'total' in preview&&<span>{tr('Адресов','Addresses')}: <strong>{preview.hosts}</strong> · {tr('Портов','Ports')}: <strong>{preview.ports}</strong> · {tr('Проверок','Probes')}: <strong>{preview.total.toLocaleString(settings.locale)}</strong></span>}{preview.issue&&<span className="field-error">{preview.issue==='hosts'?tr('Укажите от 1 до 256 IP-адресов.','Enter 1–256 IP addresses.'):preview.issue==='ports'?tr('Укажите порты или диапазоны 1–65535.','Enter ports or ranges 1–65535.'):tr('Лимит — 65 535 комбинаций за один запуск.','Limit: 65,535 combinations per run.')}</span>}</div>
            <div className="network-parameters"><label title={tr('Ограничивает число одновременных соединений и частоту запуска. Для старого оборудования выбирайте щадящий режим.','Limits concurrent sockets and launch rate. Choose gentle for older devices.')}>{tr('Нагрузка','Load')}<select value={scanLoad} disabled={pending||active(job)} onChange={e=>setScanLoad(e.target.value as ScanMode)}><option value="gentle">{tr('Щадящая · 8 соединений','Gentle · 8 connections')}</option><option value="standard">{tr('Стандартная · 32 соединения','Standard · 32 connections')}</option><option value="fast">{tr('Быстрая · 64 соединения','Fast · 64 connections')}</option></select></label>
            {scanLoad==='fast'&&<p className="muted">{tr('Быстрый режим — только для оборудования, способного выдержать такую нагрузку.','Fast mode is for equipment able to sustain this load.')}</p>}
            <label>{tr('Таймаут, мс','Timeout, ms')}<select value={timeout} onChange={e=>setTimeoutValue(Number(e.target.value))} disabled={pending||active(job)}>{[500,1000,2000,3000,5000].map(n=><option key={n}>{n}</option>)}</select></label></div>
            <div className="actions"><button className="primary" disabled={!ready||!cap?.tcpConnect||pending||stopping||scanSyncLost||active(job)||subnetBusy||!!preview.issue}>{tr('Запустить','Start')}</button><button type="button" onClick={()=>void stop()} disabled={stopping||pending||!job||job.state!=='running'}>{stopping?tr('Остановка…','Stopping…'):tr('Остановить','Stop')}</button></div>
          </form>
          <TaskNotice tr={tr} pending={pending} stopping={stopping} recovering={scanSyncLost} state={job?.state}/>
          {job&&<><div className="job-line"><strong>{stateLabel(job.state)}</strong><span>{job.completed}/{job.total}</span></div><TaskProgress value={job.completed} total={job.total} tr={tr} label={tr("Прогресс сканирования","Scan progress")}/><p className="muted">{tr('Прошло','Elapsed')}: {formatScanTime(job.elapsed_ms)} · {tr('Скорость','Rate')}: {scanRate(job.completed,job.elapsed_ms)?.toFixed(1)??'—'} {tr('проверок/с','probes/s')}{job.state==='running'?' · '+tr('Осталось примерно','Estimated remaining')+': '+(scanEta(job.total,job.completed,job.elapsed_ms)===null?'—':formatScanTime(scanEta(job.total,job.completed,job.elapsed_ms)!)):''}</p>{!active(job)&&!job.history_saved&&<p role="alert" className="error">{tr('Не удалось сохранить техническую запись задания. Результат доступен в текущем окне.','Could not save the internal job record. Results remain available in the current view.')}</p>}<div className="actions"><strong>{tr('Открытых портов','Open ports')}: {job.counts.open}</strong><label className="check"><input type="checkbox" checked={onlyOpen} disabled={pending} onChange={e=>{setOnlyOpen(e.target.checked);setScanPage(0);}}/>{tr('Только открытые','Open only')}</label></div><div className="adapt-facts">{(['open','refused','timeout','unreachable','unknown'] as const).map(status=><div key={status}><small>{stateLabel(status)}</small><strong>{job.counts[status]}</strong></div>)}</div>{job.only_open===onlyOpen?resultRows(job):<p className="muted">{tr('Обновление результатов…','Updating results…')}</p>}</>}
        </section><div hidden={scanMode!=='subnet'}><SubnetPing ready={ready} tr={tr} visible={selected==='scan'&&scanMode==='subnet'} busy={pending||stopping||scanSyncLost||active(job)} onBusy={setSubnetBusy} openAdapt={()=>open('adapt')}/></div></div>;
      default:return <section className="planned-panel"><div className="planned-icon">{panels[id].symbol}</div><strong>{tr('Запланировано','Planned')} · {panels[id].stage}</strong><p className="muted">{detail(id)}</p><small>{tr('Дорожная карта: docs/roadmap.md','Roadmap: docs/roadmap.md')}</small></section>;
    }
  }
  return <div className="shell studio-shell">
    <header className="studio-top"><div className="brand"><span className="mark">N</span>NetStudio <small>{APP_VERSION} · DEV</small></div><div className="workspace-top"><span>{tr('Рабочее пространство:','Workspace:')}</span><strong>{tr('Локальный проект','Local workspace')}</strong><button onClick={reset} title={tr('Очистить рабочую область','Clear workspace')}>{tr('На главную','Home')}</button></div><div className="top-controls">
      <label>{tr('Язык','Language')} <select disabled={!ready||settingsPending} value={settings.locale} onChange={e=>void changeSettings({...settings,locale:e.target.value as Settings['locale']})}><option value="ru">RU</option><option value="en">EN</option></select></label>
      <label>{tr('Тема','Theme')} <select disabled={!ready||settingsPending} value={settings.theme} onChange={e=>void changeSettings({...settings,theme:e.target.value as Settings['theme']})}><option value="system">{tr('Системная','System')}</option><option value="dark">{tr('Тёмная','Dark')}</option><option value="light">{tr('Светлая','Light')}</option></select></label>
      <button aria-pressed={selected==='logs'} title={toolHelp('logs',settings.locale)} onClick={()=>open('logs')}>{tr('Диагностический отчёт','Diagnostic report')}</button>
    </div></header>
    <aside className="studio-sidebar" aria-label={tr('Инструменты NetStudio','NetStudio tools')}><button className={'nav home'+(!selected?' selected':'')} aria-current={!selected?'page':undefined} title={tr('Вернуться к пустой рабочей области','Return to the empty workspace')} onClick={reset}>⌂ {tr('Рабочее пространство','Workspace')}</button>
      <div className="section-label">{tr('МОДУЛИ','MODULES')}</div>
      {moduleOrder.map(id=><button key={id} title={toolHelp(id,settings.locale)} onClick={()=>open(id)} aria-current={selected===canonicalPanel(id)?'page':undefined} className={'nav module-nav module-'+id+(selected===canonicalPanel(id)?' selected':'')}><span className="module-symbol">{panels[id].symbol}</span><span><strong>{name(id)}</strong><small>{detail(id)}{readiness(id)?' · '+readiness(id):''}</small></span></button>)}
      <div className="section-label">{tr('БЫСТРЫЕ ИНСТРУМЕНТЫ','QUICK TOOLS')}</div>
      {quickOrder.map(id=><button key={id} title={toolHelp(id,settings.locale)} className={'nav quick-nav'+(selected===canonicalPanel(id)?' selected':'')} aria-current={selected===canonicalPanel(id)?'page':undefined} onClick={()=>open(id)}><span className="module-symbol">{panels[id].symbol}</span><span className="nav-text">{name(id)}{readiness(id)&&<small className="nav-readiness">{readiness(id)}</small>}</span></button>)}
    </aside>
    <main className="studio-main">
      <div className="work-context-bar"><strong>{tr('Рабочее пространство','Workspace')}</strong><span>{tr('Инструменты /','Tools /')} {selected?name(selected):tr('Выберите инструмент','Select a tool')}</span></div>
      {error&&<div role="alert" className="error">{error}<button onClick={()=>setError('')} aria-label={tr('Закрыть','Dismiss')}>×</button></div>}
      {!ready&&<p className="muted ipc-notice">{tr('Ожидание локального IPC. Запустите desktop-приложение.','Waiting for local IPC. Run the desktop application.')}</p>}
      <div className="workspace-tool">
        <article className={'dock-panel active-tool'+(selected?' focused':' empty-workspace')}>
          {selected&&<div className="dock-heading"><span className="dock-title"><span className={'module-symbol module-'+selected}>{panels[selected].symbol}</span>{name(selected)}</span><button className="context-link" onClick={reset} title={tr('Закрыть текущий инструмент','Close current tool')} aria-label={tr('Закрыть инструмент','Close tool')}>×</button></div>}
          <div className="dock-content tool-content">{visited.map(id=><div key={id} hidden={id!==selected} className="tool-session">{renderPanel(id)}</div>)}</div>
        </article>
      </div>
    </main>
    <footer className="studio-footer"><div className="footer-status"><span className={'status-dot '+(!ready?'offline':'')}/>{ready?tr('Локальный режим','Local mode'):tr('IPC недоступен','IPC unavailable')}<span>{cap?cap.os+' / '+cap.arch:'—'}</span><span>{active(job)?stateLabel(job!.state):pingActive(ping.job)?'Ping: '+stateLabel(ping.job!.state):traceActive(trace.job)?'Trace: '+stateLabel(trace.job!.state):tr('Нет активного задания','No active job')}</span>{job?.state==='running'&&<button disabled={stopping||pending} onClick={()=>void stop()}>{stopping?tr('Остановка…','Stopping…'):tr('Стоп TCP','Stop TCP')}</button>}{ping.job?.state==='running'&&<button onClick={()=>void ping.stop()}>{tr('Стоп Ping','Stop Ping')}</button>}{trace.job?.state==='running'&&<button onClick={()=>void trace.stop()}>{tr('Стоп Trace','Stop Trace')}</button>}</div></footer>
  </div>;
}
createRoot(document.getElementById('root')!).render(<React.StrictMode><App/></React.StrictMode>);
