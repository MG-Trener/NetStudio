import {useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
type Lease={ip:string;mac:string;server:string;network:string;prefix:number;router:string|null;kind:'offer'|'ack'};
type Report={observations:{ip:string;mac:string}[];dhcp:Lease[];frames:number;state:string};
type Props={ready:boolean;index:number|null;adapterGuid:string|null;tr:(ru:string,en:string)=>string;chooseTarget:(ip:string,prefix?:number)=>void;onBusy:(busy:boolean)=>void};
export function NpcapPanel({ready,index,adapterGuid,tr,chooseTarget,onBusy}:Props){
  const [status,setStatus]=useState(''),[report,setReport]=useState<Report|null>(null),[busy,setBusy]=useState(false),[checking,setChecking]=useState(false),[stopping,setStopping]=useState(false),[error,setError]=useState('');
  const gate=useRef(false),active=useRef<string|null>(null);
  const labels:Record<string,string>={
    library_loaded:tr('Библиотека загружена; захват ещё не проверен','Library loaded; capture unverified'),
    not_installed:tr('Npcap не найден. Установите оригинальный драйвер.','Npcap not found. Install the original driver.'),
    load_failed:tr('Не удалось загрузить библиотеку','Library load failed'),
    unsupported:tr('ОС не поддерживается','Unsupported OS'),
    system_directory:tr('Системный каталог недоступен','System directory unavailable')
  };
  async function check(){
    if(gate.current||!ready)return;
    gate.current=true;setChecking(true);setError('');
    try{setStatus(await invoke<string>('npcap_status'));}catch(e){setError(errorText(e));}
    finally{gate.current=false;setChecking(false);}
  }
  async function observe(){
    if(gate.current||!ready||index===null||!adapterGuid)return;
    const id=crypto.randomUUID();
    active.current=id;gate.current=true;onBusy(true);setBusy(true);setStopping(false);setReport(null);setError('');
    try{setReport(await invoke<Report>('npcap_observe',{index,adapterGuid,id,authorized:true}));}
    catch(e){setError(errorText(e));}
    finally{active.current=null;gate.current=false;setBusy(false);onBusy(false);setStopping(false);}
  }
  async function stop(){
    if(!active.current||stopping)return;
    setStopping(true);
    try{if(!await invoke<boolean>('npcap_cancel',{id:active.current})){setStopping(false);setError(tr('Остановка пока не подтверждена. Повторите при необходимости.','Stop not yet confirmed. Retry if needed.'));}}
    catch(e){setError(errorText(e));setStopping(false);}
  }
  return <div className="adapt-section">
    <h3>{tr('Обнаружение неизвестной сети — Npcap','Unknown network discovery — Npcap')}</h3>
    <p className="muted">{tr('На выбранном адаптере до 10 секунд наблюдаются ARP и ответы DHCP. Пакеты не отправляются, IP не изменяется. Молчащие устройства могут не обнаружиться. Маска из DHCP — наблюдаемая конфигурация, не гарантия настроек устройства.','Observe ARP and DHCP replies on the selected adapter for up to 10 seconds. No packets sent or IP configuration changed. Silent devices may not be found. DHCP mask is observed configuration, not proof of the device configuration.')}</p>
    <div className="actions"><button disabled={!ready||checking||busy} onClick={()=>void check()}>{checking?tr('Проверка…','Checking…'):tr('Проверить Npcap','Check Npcap')}</button><button className="primary" disabled={!ready||index===null||!adapterGuid||checking||busy} onClick={()=>void observe()}>{tr('Слушать выбранный адаптер','Listen on selected adapter')}</button><button disabled={!busy||stopping} onClick={()=>void stop()}>{stopping?tr('Остановка…','Stopping…'):tr('Остановить','Stop')}</button></div>
    <p className="muted">{tr('При выборе ARP-устройства префикс заполняется только при однозначном DHCP ACK для того же IP и MAC. Проверьте маску перед расчётом.','Selecting an ARP sender fills the prefix only with an unambiguous DHCP ACK for the same IP and MAC. Verify the mask before planning.')}</p>
    {status&&<p role="status">{labels[status]??status}</p>}
    {busy&&<p role="status" className="ui-status" data-tone="busy">{tr('Наблюдение ARP / DHCP; ожидаем результат драйвера…','Observing ARP / DHCP; waiting for driver result…')}</p>}
    {error&&<p role="alert" className="error">{error}</p>}
    {report&&<><p role="status">{tr('Кадров ARP / DHCP','ARP / DHCP frames')}: {report.frames} · {tr('Наблюдений','Observations')}: {report.observations.length} · {report.state==='cancelled'?tr('Отменено, данные частичные','Cancelled, partial data'):report.state==='limited'?tr('Достигнут лимит','Limit reached'):tr('Завершено','Completed')}</p>
      <div className="table-scroll"><table aria-label={tr('Наблюдаемые отправители ARP','Observed ARP senders')}><thead><tr><th>IPv4</th><th>MAC</th><th>{tr('Источник','Source')}</th><th>{tr('Действие','Action')}</th></tr></thead><tbody>{report.observations.map(row=><tr key={row.ip+'|'+row.mac}><td className="mono">{row.ip}</td><td className="mono">{row.mac}</td><td>ARP</td><td><button disabled={!ready||busy} onClick={()=>{const matches=report.dhcp.filter(d=>d.kind==='ack'&&d.ip===row.ip&&d.mac===row.mac);const prefixes=[...new Set(matches.map(d=>d.prefix))];const prefix=prefixes.length===1&&prefixes[0]>=8&&prefixes[0]<=30?prefixes[0]:undefined;chooseTarget(row.ip,prefix);}}>{tr('Выбрать цель','Select target')}</button></td></tr>)}</tbody></table></div>
      {report.dhcp.length>0&&<><h4>{tr('Подсети из ответов DHCP','Networks from DHCP replies')}</h4><p className="muted">{tr('OFFER — предложение, ACK — подтверждение аренды сервером. Ни то, ни другое не доказывает текущую доступность устройства.','OFFER is a proposal, ACK is a server acknowledgement. Neither proves current reachability.')}</p><div className="table-scroll"><table aria-label={tr('Наблюдаемая конфигурация DHCP','Observed DHCP configuration')}><thead><tr><th>{tr('Подсеть','Network')}</th><th>{tr('IP клиента','Client IP')}</th><th>{tr('Шлюз','Router')}</th><th>{tr('DHCP-сервер','DHCP server')}</th><th>{tr('Источник','Evidence')}</th></tr></thead><tbody>{report.dhcp.map((row,i)=><tr key={i}><td className="mono">{row.network}/{row.prefix}</td><td className="mono">{row.ip}</td><td className="mono">{row.router??'—'}</td><td className="mono">{row.server}</td><td>{row.kind.toUpperCase()}</td></tr>)}</tbody></table></div></>}
      {!report.observations.length&&<p className="muted">{tr('Нет наблюдаемых отправителей. Это не означает отсутствие устройств.','No observed senders. This does not prove devices are absent.')}</p>}
    </>}
  </div>;
}
