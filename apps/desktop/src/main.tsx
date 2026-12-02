import React, {useEffect,useRef,useState} from 'react';
import {createRoot} from 'react-dom/client';
import {active,api,errorText,type Calculation,type Capability,type History,type Job,type Settings} from './ipc';
import {parseHosts,parsePorts} from './validation';
import './style.css';

const modules = [
  ['Network Discovery','Обнаружение сети'],['Packet Analyzer','Анализ пакетов'],['Remote Manager','Удалённое управление'],['Protocol Studio','Протоколы'],
  ['API Studio','API'],['System Diagnostics','Диагностика'],['Network Monitor','Мониторинг'],['Database Studio','Базы данных'],
] as const;
const states:Record<string,string>={running:'Выполняется',cancelling:'Отмена',saving:'Сохранение',completed:'Завершено',failed:'Ошибка',cancelled:'Отменено',interrupted:'Прервано',open:'Открыт',refused:'Отказ',timeout:'Таймаут',unreachable:'Недоступен',unknown:'Неизвестно'};
function App(){
  const [settings,setSettings]=useState<Settings>({locale:'ru',theme:'system'});
  const [cap,setCap]=useState<Capability|null>(null);
  const [tab,setTab]=useState(0);
  const [tool,setTool]=useState<'ip'|'scan'|'history'>('ip');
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
  return <div className="shell">
    <header><div className="brand"><span className="mark">N</span>NetStudio <small>0.1.0 · DEV</small></div><div className="top-controls">
      <span className="muted">{cap?cap.os+' / '+cap.arch:tr('Среда не проверена','Runtime not checked')}</span>
      <label>{tr('Язык','Language')} <select disabled={!ready||settingsPending} value={settings.locale} onChange={e=>void changeSettings({...settings,locale:e.target.value as Settings['locale']})}><option value="ru">RU</option><option value="en">EN</option></select></label>
      <label>{tr('Тема','Theme')} <select disabled={!ready||settingsPending} value={settings.theme} onChange={e=>void changeSettings({...settings,theme:e.target.value as Settings['theme']})}><option value="system">{tr('Системная','System')}</option><option value="dark">{tr('Тёмная','Dark')}</option><option value="light">{tr('Светлая','Light')}</option></select></label>
    </div></header>
    <aside><div className="section-label">{tr('РАБОЧЕЕ ПРОСТРАНСТВО','WORKSPACE')}</div><div className="workspace">{tr('Локальный проект','Local workspace')}</div><div className="section-label">{tr('МОДУЛИ','MODULES')}</div>
      {modules.map((m,i)=><button key={m[0]} onClick={()=>{setTab(i);setError('');}} className={'nav '+(tab===i?'selected':'')} aria-current={tab===i?'page':undefined}><span className="number">{String(i+1).padStart(2,'0')}</span><span>{settings.locale==='ru'?m[1]:m[0]}</span>{i!==0&&<span className="planned-dot" title={tr('Запланировано','Planned')}>·</span>}</button>)}
      <p className="aside-note">{tr('Без облака. Без фонового сканирования.','No cloud. No background scanning.')}</p>
    </aside>
    <main><div className="breadcrumb">NetStudio / {modules[tab][0]}</div><h1>{settings.locale==='ru'?modules[tab][1]:modules[tab][0]}</h1>
      {error&&<div role="alert" className="error">{error}<button onClick={()=>setError('')} aria-label={tr('Закрыть','Dismiss')}>×</button></div>}
      {!ready&&<p className="muted">{tr('Ожидание локального IPC. Для работы запустите desktop-приложение.','Waiting for local IPC. Run the desktop application.')}</p>}
      {tab!==0?<section className="panel"><h2>{tr('Запланировано','Planned')}</h2><p className="muted">{tr('Модуль ещё не реализован.','This module is not implemented yet.')}</p><p>{tr('Дорожная карта: docs/roadmap.md в репозитории.','Roadmap: docs/roadmap.md in the repository.')}</p></section>:<>
        <nav className="tabs" aria-label={tr('Инструменты','Tools')}>{(['ip','scan','history'] as const).map((v,i)=><button key={v} className={tool===v?'selected':''} onClick={()=>{setTool(v);setError('');}}>{[tr('IP-калькулятор','IP calculator'),tr('TCP-порты','TCP ports'),tr('История','History')][i]}</button>)}</nav>
        {tool==='ip'&&<section className="panel"><h2>{tr('IPv4 / IPv6','IPv4 / IPv6')}</h2><p className="muted">{tr('Локальный расчёт без сетевых запросов.','Local calculation without network requests.')}</p><form onSubmit={e=>{e.preventDefault();void calculate();}} className="form-row"><label>{tr('IP-адрес / префикс или маска','IP address / prefix or mask')}<input value={input} onChange={e=>{setInput(e.target.value);setCalc(null);}} maxLength={128} required spellCheck={false}/></label><button className="primary" disabled={!ready}>{tr('Рассчитать','Calculate')}</button></form>
          {calc&&<dl className="results">{Object.entries({[tr('Сеть','Network')]:calc.network+'/'+calc.prefix,[tr('Маска','Netmask')]:calc.netmask,[tr('Broadcast','Broadcast')]:calc.broadcast,[tr('Первый адрес','First address')]:calc.first,[tr('Последний адрес','Last address')]:calc.last,[tr('Всего адресов','Total addresses')]:calc.address_count,[tr('Доступных IPv4','Usable IPv4')]:calc.usable_count}).map(([key,value])=><div key={key}><dt>{key}</dt><dd>{value??'—'}</dd></div>)}</dl>}
        </section>}
        {tool==='scan'&&<section className="panel"><h2>{tr('Проверка TCP-соединения','TCP connect probe')}</h2><p className="muted">{tr('Только выбранные IP. До 256 комбинаций, 32 одновременных соединения. Без ICMP и определения сервиса.','Selected IPs only. Up to 256 endpoints, 32 concurrent connects. No ICMP or service detection.')}</p>
          <form onSubmit={e=>{e.preventDefault();void start();}} className="scan-form">
            <label>{tr('IP-адреса (через пробел или запятую)','IP addresses (space or comma separated)')}<textarea value={hosts} maxLength={16000} onChange={e=>{setHosts(e.target.value);setAuthorized(false);}} disabled={pending||active(job)} spellCheck={false} required/></label>
            <label>{tr('Порты или диапазоны','Ports or ranges')}<input value={ports} maxLength={2000} onChange={e=>{setPorts(e.target.value);setAuthorized(false);}} disabled={pending||active(job)} required/></label>
            <label>{tr('Таймаут, мс','Timeout, ms')}<select value={timeout} onChange={e=>setTimeoutValue(Number(e.target.value))} disabled={pending||active(job)}>{[1000,2000,3000].map(n=><option key={n}>{n}</option>)}</select></label>
            <label className="check"><input type="checkbox" checked={authorized} onChange={e=>setAuthorized(e.target.checked)} disabled={pending||active(job)}/>{tr('Подтверждаю право проверять выбранные устройства.','I am authorized to probe the selected devices.')}</label>
            <div className="actions"><button className="primary" disabled={!ready||!cap?.tcpConnect||!authorized||pending||active(job)}>{tr('Запустить','Start')}</button><button type="button" onClick={()=>void stop()} disabled={!job||job.state!=='running'}>{tr('Остановить','Stop')}</button></div>
          </form>
          {job&&<><div className="job-line"><strong>{stateLabel(job.state)}</strong><span>{job.results.length}/{job.total}</span></div><progress value={job.results.length} max={job.total}/>{!active(job)&&!job.history_saved&&<p role="alert" className="error">{tr('Результат не сохранён в историю.','Results were not saved to history.')}</p>}{resultRows(job.results)}</>}
        </section>}
        {tool==='history'&&<section className="panel"><h2>{tr('Последние 20 заданий','Last 20 jobs')}</h2><button onClick={()=>api.history().then(setHistory).catch(e=>setError(errorText(e)))} disabled={!ready}>{tr('Обновить','Refresh')}</button>
          {!history.length?<p className="muted">{tr('История пока пуста.','No history yet.')}</p>:<div className="history">{history.map(h=><button className={selectedHistory===h.id?'selected':''} key={h.id} onClick={()=>setSelectedHistory(h.id)}>{h.updatedAt} UTC · {stateLabel(h.state)} · {h.snapshot.results?.length??0}/{h.snapshot.total}</button>)}</div>}
          {saved&&resultRows(saved.snapshot.results??[])}
        </section>}
      </>}
    </main>
    <footer><span className="status-dot"/>{tr('Локальный режим · внешние сервисы не реализованы','Local mode · external services not implemented')}<span className="spacer"/>{job?stateLabel(job.state):tr('Нет активного задания','No active job')}</footer>
  </div>;
}
createRoot(document.getElementById('root')!).render(<React.StrictMode><App/></React.StrictMode>);
