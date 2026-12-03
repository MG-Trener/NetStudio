import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {TaskProgress} from './ui-common';
import {speedSeries,speedIssues,type SpeedSample,type SpeedIssue} from './speed-model';
type Direction='upload'|'download';
type Snapshot={id:string;state:string;phase:string;role:string;endpoint:string;code:string|null;direction:Direction|null;bytes:number;total:number|null;receiverMicros:number|null;handshakeMs:number|null;message:string|null;rateMbps:number;sending:boolean|null;samples:SpeedSample[]};
type Props={ready:boolean;visible:boolean;tr:(ru:string,en:string)=>string};
const active=(s:Snapshot|null)=>!!s&&['running','cancelling'].includes(s.state);
export function SpeedPanel({ready,visible,tr}:Props){
  const [role,setRole]=useState<'client'|'server'>('client');
  const [target,setTarget]=useState('127.0.0.1'),[source,setSource]=useState(''),[peer,setPeer]=useState('127.0.0.1');
  const [port,setPort]=useState('55201'),[code,setCode]=useState('');
  const [direction,setDirection]=useState<Direction>('download'),[size,setSize]=useState(32);
  const [job,setJob]=useState<Snapshot|null>(null),[pending,setPending]=useState(false),[recovering,setRecovering]=useState(false),[error,setError]=useState('');
  const [epoch,setEpoch]=useState(0);
  const [rateLimit,setRateLimit]=useState(100);
  const gate=useRef(false),reading=useRef(false),generation=useRef(0);
  const blocked=pending||recovering||active(job);
  const [attempted,setAttempted]=useState(false);
  const issues=speedIssues({role,target,peer,source,port,code});
  const invalid=(field:SpeedIssue)=>attempted&&issues.includes(field);
  const fieldMessages:Record<SpeedIssue,string>={
    target:tr('Введите частный IPv4 (10.x.x.x, 172.16–31.x.x, 192.168.x.x) или 127.x.x.x.','Enter a private IPv4 (10.x.x.x, 172.16–31.x.x, 192.168.x.x) or 127.x.x.x.'),
    peer:tr('IP клиента должен быть частным IPv4; loopback можно сочетать только с loopback.','Client IP must be private IPv4; loopback requires loopback on both ends.'),
    source:tr('Оставьте пустым или укажите исходный IPv4 того же типа (LAN/loopback).','Leave blank or enter a source IPv4 of the same type (LAN/loopback).'),
    port:tr('Укажите целое число от 1024 до 65535.','Enter an integer from 1024 to 65535.'),
    code:tr('Скопируйте UUID из запущенного сервера NetStudio: 36 символов с дефисами.','Copy the UUID from the running NetStudio server: 36 characters with hyphens.')
  };
  const fieldError=(field:SpeedIssue)=>invalid(field)?<small id={'speed-error-'+field} className="field-error">{fieldMessages[field]}</small>:null;
  useEffect(()=>{
    if(!ready)return;
    let disposed=false,timer:number|undefined;
    const schedule=(delay:number)=>{if(!disposed)timer=window.setTimeout(()=>void poll(),delay);};
    async function poll(){
      if(disposed)return;
      if(gate.current||reading.current){schedule(100);return;}
      reading.current=true;const version=generation.current;
      try{
        const value=await invoke<Snapshot|null>('speed_get');
        if(!disposed&&version===generation.current){setJob(value);setRecovering(false);if(active(value))schedule(visible?500:1500);}
        else if(!disposed)schedule(100);
      }catch(e){if(!disposed){if(version===generation.current){setError(errorText(e));setRecovering(true);}schedule(2000);}}
      finally{reading.current=false;}
    }
    void poll();return()=>{disposed=true;if(timer!==undefined)window.clearTimeout(timer);};
  },[ready,visible,epoch]);
  async function start(){
    if(!ready||!visible||blocked||gate.current)return;
    setAttempted(true);
    if(issues.length)return;
    setAttempted(false);gate.current=true;generation.current++;setPending(true);setError('');
    const common={port:Number(port),authorized:true,rateMbps:rateLimit};
    const request=role==='server'?{role,bind:target.trim(),peer:peer.trim(),...common}:{role,target:target.trim(),source:source.trim()||null,code:code.trim(),direction,sizeMiB:size,...common};
    try{await invoke<string>('speed_start',{request});setJob(await invoke<Snapshot|null>('speed_get'));}
    catch(e){setError(errorText(e));setRecovering(true);}
    finally{generation.current++;gate.current=false;setPending(false);setEpoch(v=>v+1);}
  }
  async function stop(){
    if(!job||!active(job)||gate.current)return;
    gate.current=true;generation.current++;setPending(true);
    try{await invoke('speed_cancel',{id:job.id});setJob(await invoke<Snapshot|null>('speed_get'));}
    catch(e){setError(errorText(e));setRecovering(true);}
    finally{generation.current++;gate.current=false;setPending(false);setEpoch(v=>v+1);}
  }
  const rate=job?.state==='completed'&&job.receiverMicros&&job.total?job.total*8/job.receiverMicros:null;
  const points=speedSeries(job?.samples??[]);
  const scale=Math.max(1,...points.map(p=>p.mbps));
  const duration=Math.max(0.001,...points.map(p=>p.seconds));
  const coordinates=points.map(p=>({x:35+p.seconds/duration*285,y:100-p.mbps/scale*80}));
  const names:Record<string,string>={running:tr('Выполняется','Running'),cancelling:tr('Отмена','Cancelling'),completed:tr('Завершено','Completed'),failed:tr('Ошибка','Failed'),cancelled:tr('Отменено','Cancelled'),waiting:tr('Ожидание клиента','Waiting for client'),starting:tr('Подготовка','Starting'),transfer:tr('Передача','Transfer'),finished:tr('Завершение','Finished')};
  return <section className="panel speed-panel"><h2>Speed Test — TCP LAN</h2>
    <p className="muted">{tr('На втором компьютере запустите сервер NetStudio или одноразовый Python peer для Debian (tools/speed-peer/speed_peer.py в репозитории). Укажите разрешённый IP клиента и передайте одноразовый код. Укажите реальные частные IPv4 для LAN. Сервер принимает одно соединение за 60 секунд, клиент ограничен 30 секундами.','On the second PC start NetStudio server or the one-shot Debian Python peer (tools/speed-peer/speed_peer.py in the repository). Enter the allowed client IP and share its one-time code. Use private IPv4 addresses for LAN. Server accepts one connection within 60 seconds; client limited to 30 seconds.')}</p>
    <p className="muted">{tr('Тест создаёт нагрузку. Только разрешённая тестовая сеть. Код передаётся без TLS; не используйте недоверенную сеть. Порты Firewall автоматически не открываются.','Test generates load. Authorized test network only. Code is sent without TLS; avoid untrusted networks. Firewall ports are not opened automatically.')}</p>
    <details className="ui-help"><summary>{tr('Как выполнить тест между двумя компьютерами','How to test between two computers')}</summary><ol><li>{tr('На втором компьютере выберите «Сервер», его локальный IP и разрешённый IP клиента. Запустите сервер.','On the second computer choose Server, its local IP and allowed client IP. Start the server.')}</li><li>{tr('На первом компьютере выберите «Клиент», введите IP сервера, тот же порт и полученный одноразовый код.','On the first computer choose Client, enter the server IP, the same port and the one-time code.')}</li><li>{tr('Выберите направление и объём. Начните измерение, пока сервер ожидает подключения.','Choose direction and volume. Start the measurement while the server is waiting.')}</li></ol></details>
    <form className="scan-form" noValidate onSubmit={e=>{e.preventDefault();void start();}}>
      <div className="form-row"><label>{tr('Режим','Role')}<select value={role} disabled={blocked} onChange={e=>{setRole(e.target.value as 'client'|'server');setAttempted(false);setError('');}}><option value="client">{tr('Клиент','Client')}</option><option value="server">{tr('Сервер','Server')}</option></select></label>
      <label>{role==='server'?tr('Локальный IP привязки','Local bind IP'):tr('IP сервера','Server IP')}<input value={target} required maxLength={15} disabled={blocked} aria-invalid={invalid('target')} aria-describedby={invalid('target')?'speed-error-target':undefined} onChange={e=>setTarget(e.target.value)}/>{fieldError('target')}</label>
      <label>{tr('Порт','Port')}<input type="number" min={1024} max={65535} value={port} required disabled={blocked} aria-invalid={invalid('port')} aria-describedby={invalid('port')?'speed-error-port':undefined} onChange={e=>setPort(e.target.value)}/>{fieldError('port')}</label></div>
      {role==='server'?<label>{tr('Разрешённый IP клиента','Allowed client IP')}<input value={peer} required maxLength={15} disabled={blocked} aria-invalid={invalid('peer')} aria-describedby={invalid('peer')?'speed-error-peer':undefined} onChange={e=>setPeer(e.target.value)}/>{fieldError('peer')}</label>:<>
        <label>{tr('Исходный IP (необязательно)','Source IP (optional)')}<input value={source} maxLength={15} disabled={blocked} aria-invalid={invalid('source')} aria-describedby={invalid('source')?'speed-error-source':undefined} onChange={e=>setSource(e.target.value)}/>{fieldError('source')}</label>
        <label>{tr('Одноразовый код сервера','One-time server code')}<input value={code} required maxLength={36} autoComplete="off" spellCheck={false} disabled={blocked} aria-invalid={invalid('code')} aria-describedby={invalid('code')?'speed-error-code':undefined} onChange={e=>setCode(e.target.value)}/>{fieldError('code')}</label>
        <div className="form-row"><label>{tr('Направление','Direction')}<select value={direction} disabled={blocked} onChange={e=>setDirection(e.target.value as Direction)}><option value="download">{tr('Приём (Download)','Download')}</option><option value="upload">{tr('Отправка (Upload)','Upload')}</option></select></label><label>{tr('Объём','Volume')}<select value={size} disabled={blocked} onChange={e=>setSize(Number(e.target.value))}>{[8,32,128].map(v=><option key={v} value={v}>{v} MiB</option>)}</select></label></div>
      </>}
      {(role==='server'||direction==='upload')&&<label>{tr('Лимит локальной отправки','Local send limit')}<select disabled={blocked} value={rateLimit} onChange={e=>setRateLimit(Number(e.target.value))}>{[50,100,250,500,0].map(v=><option key={v} value={v}>{v===0?tr('Без ограничения (только тестовая сеть)','Unlimited (lab only)'):v+' Mbps'}</option>)}</select></label>}
      {role==='client'&&direction==='download'&&<p className="muted">{tr('Лимит Download задаётся на отправляющем сервере, а не клиентом.','Download limit is configured on the sending server, not the client.')}</p>}
      <div className="actions"><button className="primary" disabled={!ready||blocked}>{role==='server'?tr('Разрешить одно подключение','Allow one connection'):tr('Начать измерение','Start test')}</button><button type="button" disabled={pending||!active(job)} onClick={()=>void stop()}>{tr('Остановить','Stop')}</button></div>
    </form>
    {attempted&&issues.length>0&&<p className="ui-status" data-tone="warning" role="alert">{tr('Проверьте отмеченные поля. Запрос не отправлен.','Check the marked fields. No request was sent.')}</p>}
    {pending&&<div className="ui-status" data-tone="busy" role="status"><progress aria-label={tr('Ожидание','Waiting')}/>{tr('Обрабатывается запрос…','Processing request…')}</div>}
    {recovering&&<p className="ui-status" data-tone="busy" role="status">{tr('Проверяется состояние теста.','Reconciling test state.')}</p>}
    {job&&<><p className="job-line"><strong>{job.endpoint} · {names[job.state]??job.state}</strong><span>{names[job.phase]??job.phase} · {job.direction??'—'}</span></p>
      {job.code&&<label>{tr('Код для клиента','Client code')}<input readOnly value={job.code}/></label>}
      {job.total!==null&&<TaskProgress total={job.total} value={job.bytes} tr={tr} label={tr('Передача тестовых данных','Test data transfer')}/>}
      <dl className="results"><div><dt>{tr('Пропускная способность TCP','TCP throughput')}</dt><dd>{rate===null?'—':rate.toFixed(2)+' Mbps'}</dd></div><div><dt>{tr('Передано','Transferred')}</dt><dd>{(job.bytes/1048576).toFixed(2)} MiB</dd></div><div><dt>{tr('Время приёма','Receiver time')}</dt><dd>{job.receiverMicros===null?'—':(job.receiverMicros/1000000).toFixed(3)+' s'}</dd></div><div><dt>{tr('Подключение и handshake','Connect and handshake')}</dt><dd>{job.handshakeMs===null?'—':job.handshakeMs+' ms'}</dd></div></dl>
      {job.sending!==null&&<p className="muted">{job.sending?tr('Локальная отправка (буферы TCP)','Local send (TCP buffers)'):tr('Локальный приём','Local receive')} · {job.sending?(job.rateMbps?job.rateMbps+' Mbps':tr('Без ограничения','Unlimited')):tr('Лимит зависит от отправителя','Sender controls limit')}</p>}
      {points.length>0&&<><svg className="ping-chart" viewBox="0 0 340 120" role="img" aria-label={tr('График локальной скорости','Local throughput chart')}>
        <line x1="35" y1="20" x2="35" y2="100" stroke="currentColor" opacity=".4"/><line x1="35" y1="100" x2="320" y2="100" stroke="currentColor" opacity=".4"/>
        <text x="35" y="12" fontSize="9" fill="currentColor">{scale.toFixed(1)} Mbps</text><text x="320" y="114" fontSize="9" textAnchor="end" fill="currentColor">{duration.toFixed(2)} s</text>
        <polyline points={coordinates.map(p=>p.x+','+p.y).join(' ')} fill="none" stroke="var(--accent)" strokeWidth="1.5"/>
        {coordinates.map((p,i)=><circle key={i} cx={p.x} cy={p.y} r="2" fill="var(--accent)"/>)}
      </svg><p className="muted">{tr('Последний измеренный интервал','Last measured interval')}: {points.at(-1)?.mbps.toFixed(2)} Mbps</p></>}
      {job.message&&<p className="error">{job.message}</p>}</>}
    {error&&<p className="error" role="alert">{error}</p>}
    <p className="muted">{tr('Один TCP-поток, фиксированный объём. Скорость рассчитана по времени приёма; при отправке время сообщает peer. Handshake не является чистым RTT; UDP loss/jitter не измеряются. Loopback не измеряет скорость физической сети.','Single TCP stream, fixed volume. Throughput uses receiver time; sender trusts peer receipt. Handshake is not pure RTT; UDP loss/jitter are not measured. Loopback does not measure physical network speed.')}</p>
  </section>;
}
