import {useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
type Report={observations:{ip:string;mac:string}[];frames:number;state:string};
type Props={ready:boolean;index:number|null;tr:(ru:string,en:string)=>string;chooseTarget:(ip:string)=>void};
export function NpcapPanel({ready,index,tr,chooseTarget}:Props){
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
    if(gate.current||!ready||index===null)return;
    const id=crypto.randomUUID();
    active.current=id;gate.current=true;setBusy(true);setStopping(false);setReport(null);setError('');
    try{setReport(await invoke<Report>('npcap_observe',{index,id,authorized:true}));}
    catch(e){setError(errorText(e));}
    finally{active.current=null;gate.current=false;setBusy(false);setStopping(false);}
  }
  async function stop(){
    if(!active.current||stopping)return;
    setStopping(true);
    try{await invoke('npcap_cancel',{id:active.current});}
    catch(e){setError(errorText(e));setStopping(false);}
  }
  return <div className="adapt-section">
    <h3>{tr('Обнаружение неизвестной сети — Npcap','Unknown network discovery — Npcap')}</h3>
    <p className="muted">{tr('На выбранном физическом адаптере наблюдаются ARP-кадры до 10 секунд. Пакеты не отправляются, IP компьютера не изменяется. Устройства без трафика могут не обнаружиться. Маска по ARP неизвестна.','Observe ARP frames on the selected physical adapter for up to 10 seconds. No packets sent or IP configuration changed. Silent devices may not be found. ARP does not reveal subnet masks.')}</p>
    <div className="actions"><button disabled={!ready||checking||busy} onClick={()=>void check()}>{checking?tr('Проверка…','Checking…'):tr('Проверить Npcap','Check Npcap')}</button><button className="primary" disabled={!ready||index===null||checking||busy} onClick={()=>void observe()}>{tr('Слушать выбранный адаптер','Listen on selected adapter')}</button><button disabled={!busy||stopping} onClick={()=>void stop()}>{stopping?tr('Остановка…','Stopping…'):tr('Остановить','Stop')}</button></div>
    {status&&<p role="status">{labels[status]??status}</p>}
    {busy&&<p role="status" className="ui-status" data-tone="busy">{tr('Наблюдение ARP; ожидаем результат драйвера…','Observing ARP; waiting for driver result…')}</p>}
    {error&&<p role="alert" className="error">{error}</p>}
    {report&&<><p role="status">{tr('Кадров ARP','ARP frames')}: {report.frames} · {tr('Наблюдений','Observations')}: {report.observations.length} · {report.state==='cancelled'?tr('Отменено, данные частичные','Cancelled, partial data'):report.state==='limited'?tr('Достигнут лимит','Limit reached'):tr('Завершено','Completed')}</p>
      <div className="table-scroll"><table aria-label={tr('Наблюдаемые отправители ARP','Observed ARP senders')}><thead><tr><th>IPv4</th><th>MAC</th><th>{tr('Источник','Source')}</th><th>{tr('Действие','Action')}</th></tr></thead><tbody>{report.observations.map(row=><tr key={row.ip+'|'+row.mac}><td className="mono">{row.ip}</td><td className="mono">{row.mac}</td><td>ARP</td><td><button disabled={!ready||busy} onClick={()=>chooseTarget(row.ip)}>{tr('Выбрать цель','Select target')}</button></td></tr>)}</tbody></table></div>
      {!report.observations.length&&<p className="muted">{tr('Нет наблюдаемых отправителей. Это не означает отсутствие устройств.','No observed senders. This does not prove devices are absent.')}</p>}
    </>}
  </div>;
}
