import {useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';

type Protocol='any'|'tcp'|'udp'|'icmp'|'icmpv6';
type Plan={componentId:number;target:string;protocol:Protocol;port:number|null;durationSeconds:number;fileSizeMb:number;packetBytes:number;logMode:string;filterArguments:string[];captureArguments:string[];startAvailable:boolean;blockers:string[]};
type Props={ready:boolean;tr:(ru:string,en:string)=>string};
export function CapturePlanPanel({ready,tr}:Props){
  const [component,setComponent]=useState('');
  const [target,setTarget]=useState('');
  const [protocol,setProtocol]=useState<Protocol>('tcp');
  const [port,setPort]=useState('');
  const [duration,setDuration]=useState('30');
  const [size,setSize]=useState('16');
  const [packet,setPacket]=useState('128');
  const [authorized,setAuthorized]=useState(false);
  const [plan,setPlan]=useState<Plan|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const running=useRef(false);
  function changed(){setPlan(null);setError('');setAuthorized(false);}
  function integer(value:string,min:number,max:number){return /^\d+$/.test(value)&&Number.isSafeInteger(Number(value))&&Number(value)>=min&&Number(value)<=max;}
  const portAllowed=protocol==='tcp'||protocol==='udp';
  const valid=integer(component,1,4294967295)&&target.trim().length>0&&target.length<=64&&
    (!port||portAllowed&&integer(port,1,65535))&&integer(duration,5,120)&&integer(size,1,64)&&
    ['128','256','512','1024','1514'].includes(packet);
  async function prepare(){
    if(!ready||!valid||!authorized||running.current)return;
    running.current=true;setPending(true);setError('');setPlan(null);
    try{setPlan(await invoke<Plan>('pktmon_prepare',{request:{componentId:Number(component),target:target.trim(),protocol,port:port?Number(port):null,durationSeconds:Number(duration),fileSizeMb:Number(size),packetBytes:Number(packet),authorized}}));}
    catch(e){setError(errorText(e));}
    finally{running.current=false;setPending(false);}
  }
  const blocker=(value:string)=>({
    trusted_helper_missing:tr('Нет подключённого доверенного привилегированного помощника','Trusted privileged helper is not connected'),
    component_not_verified:tr('Идентификатор компонента ещё не проверен','Component identity not verified'),
    global_ownership_not_verified:tr('Не подтверждено отсутствие чужого захвата и фильтров','Global session and filters not verified'),
    independent_deadline_not_verified:tr('Независимое ограничение времени ещё не проверено','Independent deadline not verified')
  } as Record<string,string>)[value]??tr('Неизвестное ограничение','Unknown blocker');
  return <section className="panel">
    <h3>{tr('Подготовка захвата Pktmon','Pktmon capture preparation')}</h3>
    <p className="muted">{tr('Укажите ID компонента из системного списка и разрешённый IP. Это только проверка параметров, без изменения фильтров и запуска записи.','Enter a component ID from the system inventory and an authorized IP. This validates settings only; no filters or capture are changed.')}</p>
    <form onSubmit={e=>{e.preventDefault();void prepare();}}>
      <div className="form-row">
        <label>{tr('ID компонента Pktmon','Pktmon component ID')}<input inputMode="numeric" value={component} maxLength={10} disabled={pending} onChange={e=>{setComponent(e.target.value);changed();}}/></label>
        <label>{tr('IP-адрес (источник или назначение)','IP address (source or destination)')}<input value={target} maxLength={64} disabled={pending} onChange={e=>{setTarget(e.target.value);changed();}}/></label>
        <label>{tr('Протокол','Protocol')}<select value={protocol} disabled={pending} onChange={e=>{setProtocol(e.target.value as Protocol);setPort('');changed();}}><option value="any">{tr('Любой IP','Any IP')}</option><option value="tcp">TCP</option><option value="udp">UDP</option><option value="icmp">ICMP</option><option value="icmpv6">ICMPv6</option></select></label>
        <label>{tr('Порт (необязательно)','Port (optional)')}<input inputMode="numeric" value={port} maxLength={5} disabled={pending||!portAllowed} onChange={e=>{setPort(e.target.value);changed();}}/></label>
      </div>
      <div className="form-row">
        <label>{tr('Длительность, с (5–120)','Duration, s (5–120)')}<input inputMode="numeric" value={duration} maxLength={3} disabled={pending} onChange={e=>{setDuration(e.target.value);changed();}}/></label>
        <label>{tr('Лимит ETL, МБ (1–64)','ETL limit, MB (1–64)')}<input inputMode="numeric" value={size} maxLength={2} disabled={pending} onChange={e=>{setSize(e.target.value);changed();}}/></label>
        <label>{tr('Байт на пакет','Bytes per packet')}<select value={packet} disabled={pending} onChange={e=>{setPacket(e.target.value);changed();}}>{['128','256','512','1024','1514'].map(v=><option key={v}>{v}</option>)}</select></label>
      </div>
      <p className="muted">{tr('Циклическая запись: старые события заменяются при заполнении. IP и порт относятся к обоим направлениям. Длительность требует независимого таймера помощника; сам Pktmon её не ограничивает.','Circular logging replaces old events when full. IP and port match both directions. Duration requires an independent helper timer; Pktmon itself does not enforce it.')}</p>
      <label className="check"><input type="checkbox" checked={authorized} disabled={pending} onChange={e=>{setAuthorized(e.target.checked);setPlan(null);}}/>{tr('У меня есть разрешение на захват указанного трафика','I am authorized to capture the selected traffic')}</label>
      <div className="actions"><button className="primary" disabled={!ready||!valid||!authorized||pending}>{tr('Проверить параметры','Validate settings')}</button></div>
    </form>
    {error&&<p role="alert" className="error">{error}</p>}
    {plan&&<div className="transfer-plan">
      <strong>{tr('Параметры проверены. Захват не запущен.','Settings validated. No capture started.')}</strong>
      <p>{plan.target} · {plan.protocol.toUpperCase()}{plan.port!==null?' : '+plan.port:''} · {plan.durationSeconds} s · {plan.fileSizeMb} MB</p>
      <p className="muted">{tr('Предварительные аргументы; имена файлов и фильтров создаст помощник.','Preview arguments; the helper will generate file and filter names.')}</p>
      <pre style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere'}}>{'pktmon '+plan.filterArguments.join(' ')+'\npktmon '+plan.captureArguments.join(' ')}</pre>
      <p className="error">{tr('Запуск пока недоступен:','Start is not available yet:')}</p>
      <ul>{plan.blockers.map(v=><li key={v}>{blocker(v)}</li>)}</ul>
      <button disabled>{tr('Начать захват','Start capture')}</button>
    </div>}
  </section>;
}
