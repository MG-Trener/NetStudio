import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {CopyTextButton} from './ui-common';
import {errorText} from './ipc';
import {confirmation,serviceRows,type ServiceAction,type ServiceInventory,type ServiceStatus} from './service-model';
type Props={connectionId:string;visible:boolean;busy:boolean;onBusy:(v:boolean)=>void;tr:(ru:string,en:string)=>string};
type Reply={state:'queued'|'uncertain';message:string};
export function RemoteServices({connectionId,visible,busy,onBusy,tr}:Props){
  const [inventory,setInventory]=useState<ServiceInventory|null>(null);
  const [query,setQuery]=useState('');
  const [filter,setFilter]=useState('all');
  const [selected,setSelected]=useState('');
  const [menu,setMenu]=useState<{unit:string;x:number;y:number}|null>(null);
  const [status,setStatus]=useState<ServiceStatus|null>(null);
  const [journal,setJournal]=useState<string|null>(null);
  const [action,setAction]=useState<ServiceAction|null>(null);
  const [typed,setTyped]=useState('');
  const [reply,setReply]=useState<Reply|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const gate=useRef(false);
  const alive=useRef(false);
  useEffect(()=>{alive.current=true;return()=>{alive.current=false;};},[]);
  useEffect(()=>{if(!visible){setAction(null);setTyped('');setMenu(null);}},[visible]);
  useEffect(()=>{
    if(!menu)return;
    const close=(e:PointerEvent)=>{if(!(e.target instanceof Element)||!e.target.closest('.service-context'))setMenu(null);};
    const key=(e:KeyboardEvent)=>{if(e.key==='Escape')setMenu(null);};
    window.addEventListener('pointerdown',close);window.addEventListener('keydown',key);
    return()=>{window.removeEventListener('pointerdown',close);window.removeEventListener('keydown',key);};
  },[menu]);
  async function run(task:()=>Promise<void>){
    if(!visible||busy||gate.current)return;
    gate.current=true;setPending(true);setError('');onBusy(true);
    try{await task();}catch(e){if(alive.current)setError(errorText(e));}
    finally{gate.current=false;if(alive.current){setPending(false);onBusy(false);}}
  }
  const locked=busy||pending||!visible;
  function select(unit:string){setSelected(unit);setStatus(null);setJournal(null);setReply(null);setAction(null);setTyped('');}
  async function refresh(){await run(async()=>{setStatus(null);setJournal(null);setAction(null);setTyped('');const next=await invoke<ServiceInventory>('remote_services_list',{connectionId});setInventory(next);if(!serviceRows(next).some(row=>row.unit===selected))setSelected('');});}
  async function details(unit=selected,requested:ServiceAction|null=null){
    if(!unit||locked)return;
    select(unit);setMenu(null);
    await run(async()=>{
      const value=await invoke<ServiceStatus>('remote_service_status',{connectionId,unit});
      setStatus(value);
      if(requested&&value.id===unit&&value.loadState==='loaded')setAction(requested);
    });
  }
  function context(unit:string,x:number,y:number){
    if(locked)return;
    select(unit);setMenu({unit,x:Math.max(0,Math.min(x,window.innerWidth-190)),y:Math.max(0,Math.min(y,window.innerHeight-170))});
  }
  async function readJournal(){if(!selected)return;await run(async()=>{setJournal(null);setJournal(await invoke<string>('remote_service_journal',{connectionId,unit:selected}));});}
  async function execute(){
    if(!action||!status||status.id!==selected||status.loadState!=='loaded'||typed!==confirmation(action,selected))return;
    const request={connectionId,unit:selected,action,expectedActive:status.activeState,expectedSub:status.subState,confirmation:typed};
    await run(async()=>{setStatus(null);setAction(null);setTyped('');setReply(null);setReply(await invoke<Reply>('remote_service_action',{request}));});
  }
  const rows=inventory?serviceRows(inventory).filter(row=>(filter==='all'||row.active===filter)&&[row.unit,row.description,row.boot].join(' ').toLowerCase().includes(query.toLowerCase())):[];
  const actionLabels:Record<ServiceAction,string>={start:tr('Запустить','Start'),stop:tr('Остановить','Stop'),restart:tr('Перезапустить','Restart')};
  return <section className="remote-services remote-monitor">
    <p className="muted">{tr('Правый клик по сервису — статус, перезапуск, остановка или запуск. Используются права текущего пользователя, без sudo.','Right-click a service for status, restart, stop or start. Current-user permissions, no sudo.')}</p>
    <div className="actions"><button className="primary" disabled={locked} onClick={()=>void refresh()}>{pending?tr('Выполняется…','Working…'):tr('Обновить список','Refresh list')}</button><input aria-label={tr('Поиск сервиса','Find service')} placeholder={tr('Поиск по имени или описанию','Search name or description')} value={query} onChange={e=>setQuery(e.target.value)}/><select aria-label={tr('Состояние','State')} value={filter} onChange={e=>setFilter(e.target.value)}><option value="all">{tr('Все','All')}</option><option value="active">active</option><option value="inactive">inactive</option><option value="failed">failed</option><option value="—">{tr('Не загружены / неизвестно','Not loaded / unknown')}</option></select></div>
    {inventory?.truncated&&<p className="muted">{tr('Список ограничен; показаны не все сервисы.','Inventory limit reached; not all services are shown.')}</p>}
    {inventory&&<div className="table-scroll"><table><thead><tr><th>{tr('Сервис','Service')}</th><th>Load</th><th>Active</th><th>Sub</th><th>{tr('Автозагрузка','Boot state')}</th><th>{tr('Описание','Description')}</th></tr></thead><tbody>{rows.map(row=><tr key={row.unit} className={selected===row.unit?'file-selected':''} onContextMenu={e=>{e.preventDefault();context(row.unit,e.clientX,e.clientY);}}><td><button className="remote-file" disabled={locked} onClick={()=>select(row.unit)} onKeyDown={e=>{if(e.key==='ContextMenu'||(e.shiftKey&&e.key==='F10')){e.preventDefault();const box=e.currentTarget.getBoundingClientRect();context(row.unit,box.left,box.bottom);}}}>{row.unit}</button></td><td>{row.load}</td><td>{row.active}</td><td>{row.sub}</td><td>{row.boot}</td><td>{row.description}</td></tr>)}</tbody></table>{!rows.length&&<p className="muted">{tr('Нет совпадений.','No matches.')}</p>}</div>}
    {menu&&visible&&<div className="service-context result-context-menu" style={{left:menu.x,top:menu.y}} aria-label={tr('Действия сервиса','Service actions')}><button disabled={locked} onClick={()=>void details(menu.unit)}>{tr('Показать статус','Show status')}</button>{(['restart','stop','start'] as const).map(value=><button key={value} disabled={locked} onClick={()=>void details(menu.unit,value)}>{actionLabels[value]}</button>)}</div>}
    {selected&&<section className="monitor-section"><h3>{selected}</h3><div className="actions"><button disabled={locked} onClick={()=>void details()}>{tr('Проверить статус','Check status')}</button><button disabled={locked} onClick={()=>void readJournal()}>{tr('Последние 100 записей журнала','Last 100 journal entries')}</button></div>
    {status&&<><dl className="results"><div><dt>Id</dt><dd>{status.id}</dd></div><div><dt>Load</dt><dd>{status.loadState}</dd></div><div><dt>Active / Sub</dt><dd>{status.activeState} / {status.subState}</dd></div><div><dt>{tr('Автозагрузка','Boot state')}</dt><dd>{status.unitFileState??'—'}</dd></div></dl>
    <div className="actions">{(['start','stop','restart'] as const).map(value=><button key={value} disabled={locked||status.id!==selected||status.loadState!=='loaded'} onClick={()=>{setAction(value);setTyped('');setReply(null);}}>{actionLabels[value]}</button>)}</div></>}
    {action&&status&&<div className="transfer-plan"><p className="error">{tr('Операция изменяет состояние сервера. Остановка или перезапуск могут прервать работу ЛИС, базы данных или SSH, включая зависимые сервисы.','This changes server state. Stop/restart may interrupt LIS, database or SSH access, including dependent services.')}</p><label>{tr('Для подтверждения введите точно','Type exactly to confirm')}: <code>{confirmation(action,selected)}</code><input value={typed} maxLength={220} disabled={locked} onChange={e=>setTyped(e.target.value)}/></label><div className="actions"><button className="primary" disabled={locked||typed!==confirmation(action,selected)} onClick={()=>void execute()}>{actionLabels[action]}</button><button disabled={locked} onClick={()=>{setAction(null);setTyped('');}}>{tr('Отмена','Cancel')}</button></div></div>}
    {reply&&<p role="status">{reply.state==='queued'?tr('Запрос принят systemd, но завершение не подтверждено. Проверьте статус.','Systemd accepted the job; completion is not verified. Check status.'):tr('Результат не подтверждён. Проверьте статус перед повтором.','Outcome uncertain. Check status before retrying.')}</p>}
    {journal!==null&&<><p className="muted">{tr('Журнал может содержать конфиденциальные данные. Не отправляйте его без проверки.','Journal may contain confidential information. Review before sharing.')}</p><CopyTextButton tr={tr} text={journal} label={tr('Копировать журнал','Copy journal')}/><pre>{journal||tr('Нет доступных записей.','No accessible entries.')}</pre><button disabled={locked} onClick={()=>setJournal(null)}>{tr('Очистить просмотр','Clear view')}</button></>}
    </section>}
    {error&&<p className="error" role="alert">{error}</p>}
  </section>;
}
