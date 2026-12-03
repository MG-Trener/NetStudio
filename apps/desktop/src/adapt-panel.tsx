import {useState,useRef} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {DiscoveryPanel} from './discovery-panel';
import {NetworkPreparation} from './network-preparation';
import {NpcapPanel} from './npcap-panel';

type Adapter={index:number;guid:string;name:string;description:string;status:string;mac:string;physical:boolean;dhcp:string|null;dns:string[]};
type Address={index:number;ip:string;prefix:number;state:string};
type Neighbor={index:number;ip:string;mac:string;state:string};
type Route={index:number;destination:string;gateway:string;metric:number};
type Inventory={adapters:Adapter[];addresses:Address[];neighbors:Neighbor[];routes:Route[];truncated:boolean};
type Plan={index:number;adapterName:string;target:string;subnet:string;mask:string;existing:string[];candidates:string[];confidence:string;blockers:string[];observedTarget:boolean;alreadyOnSubnet:boolean;applyAvailable:boolean;inspectedCandidates:number};
type Props={ready:boolean;tr:(ru:string,en:string)=>string};

export function AdaptPanel({ready,tr}:Props){
  const [snapshot,setSnapshot]=useState<Inventory|null>(null);
  const [timestamp,setTimestamp]=useState('');
  const [index,setIndex]=useState<number|null>(null);
  const [physicalOnly,setPhysicalOnly]=useState(true);
  const [target,setTarget]=useState('');
  const [prefix,setPrefix]=useState('');
  const [plan,setPlan]=useState<Plan|null>(null);
  const [planTime,setPlanTime]=useState('');
  const [pending,setPending]=useState(false);
  const [npcapBusy,setNpcapBusy]=useState(false);
  const [error,setError]=useState('');
  const [filter,setFilter]=useState('');
  const [page,setPage]=useState(0);
  const gate=useRef(false);
  const adapter=snapshot?.adapters.find(a=>a.index===index);
  const addresses=snapshot?.addresses.filter(a=>a.index===index)??[];
  const routes=snapshot?.routes.filter(a=>a.index===index)??[];
  const neighbors=(snapshot?.neighbors.filter(a=>a.index===index)??[]).filter(n=>[n.ip,n.mac,n.state].some(v=>v.toLowerCase().includes(filter.toLowerCase())));
  const lastPage=Math.max(0,Math.ceil(neighbors.length/100)-1);
  const shownPage=Math.min(page,lastPage);
  const physical=snapshot?.adapters.filter(a=>a.physical)??[];
  const options=physicalOnly?physical:snapshot?.adapters??[];
  function clearPlan(){setPlan(null);setError('');}
  async function run(fn:()=>Promise<void>){
    if(gate.current||npcapBusy)return;
    gate.current=true;setPending(true);setError('');
    try{await fn();}catch(e){setError(errorText(e));}finally{gate.current=false;setPending(false);}
  }
  async function refresh(){
    clearPlan();
    await run(async()=>{
      const value=await invoke<Inventory>('adapt_inventory');
      setSnapshot(value);setTimestamp(new Date().toLocaleString());setPage(0);
      setIndex(current=>value.adapters.some(a=>a.index===current)?current:value.adapters.find(a=>a.physical&&a.status.toLowerCase()==='up')?.index??value.adapters.find(a=>a.physical)?.index??null);
    });
  }
  async function calculate(){
    if(npcapBusy||snapshot?.truncated||index===null||!adapter?.physical||!target.trim()||!prefix)return;
    clearPlan();
    await run(async()=>{
      const value=await invoke<Plan>('adapt_plan',{request:{index,target:target.trim(),prefix:Number(prefix)}});
      setPlan(value);setPlanTime(new Date().toLocaleString());
    });
  }
  const labels:Record<string,string>={
    inventory_truncated:tr('Неполный снимок: подбор адресов заблокирован.','Incomplete inventory: candidates blocked.'),
    link_not_up:tr('Адаптер не в состоянии Up.','Adapter link is not Up.'),
    dhcp_enabled_or_unknown:tr('DHCP включён или состояние неизвестно. Изменение адреса может нарушить DHCP.','DHCP enabled or unknown. Address changes may disrupt DHCP.'),
    default_route:tr('На адаптере есть маршрут по умолчанию IPv4 или IPv6.','Adapter has an IPv4 or IPv6 default route.'),
    target_on_existing_subnet:tr('Цель находится в одной из настроенных подсетей выбранного адаптера. Изменение IP может не требоваться.','Target is in an existing selected-adapter subnet. An IP change may not be necessary.'),
    overlapping_interface:tr('Подсеть пересекается с адресами другого интерфейса.','Subnet overlaps addresses on another interface.'),
    overlapping_route:tr('Подсеть пересекается с маршрутом через другой интерфейс.','Subnet overlaps a route on another interface.')
  };
  return <section className="panel adapt-panel">
    <h2>{tr('Адаптация сети','Network adaptation')}</h2>
    <p className="muted">{tr('Читает конфигурацию Windows и кэш соседей. Активная проверка запускается кнопкой на выбранном адаптере. ARP помогает обнаруживать устройства, которые не отвечают на Ping. Не изменяет адаптер, DHCP, шлюз, DNS или маршруты.','Reads Windows configuration and neighbor cache. Active discovery starts on the selected adapter by button. ARP may find devices that do not answer Ping. No adapter, DHCP, gateway, DNS or route changes.')}</p>
    <div className="actions"><button className="primary" disabled={!ready||pending||npcapBusy} onClick={()=>void refresh()}>{tr('Получить конфигурацию','Read configuration')}</button><label className="check"><input type="checkbox" checked={physicalOnly} disabled={pending||npcapBusy} onChange={e=>{setPhysicalOnly(e.target.checked);if(e.target.checked&&adapter&&!adapter.physical)setIndex(null);clearPlan();}}/>{tr('Только физические адаптеры','Physical adapters only')}</label>{timestamp&&<span className="muted">{timestamp}</span>}</div>
    {snapshot?.truncated&&<p className="error">{tr('Часть сведений недоступна или достигнут лимит. Подбор и активная ARP-проверка заблокированы до полного снимка.','Some inventory categories are unavailable or capped. Address planning and active ARP require a complete snapshot.')}</p>}
    {snapshot&&<div className="adapt-section">
      <label>{tr('Сетевой адаптер','Network adapter')}<select value={index??''} disabled={pending||npcapBusy} onChange={e=>{setIndex(e.target.value?Number(e.target.value):null);setPage(0);setFilter('');clearPlan();}}><option value="">{tr('Выберите адаптер','Select adapter')}</option>{options.map(a=><option key={a.index} value={a.index}>{a.name} · {a.status} · #{a.index}</option>)}</select></label>
      {!options.length&&<p className="muted">{tr('Нет доступных адаптеров в этой выборке.','No adapters in this selection.')}</p>}
      {adapter&&<>
        <div className="adapt-facts"><div><small>{tr('Описание','Description')}</small><strong>{adapter.description||'—'}</strong></div><div><small>MAC</small><strong>{adapter.mac||'—'}</strong></div><div><small>{tr('Состояние','State')}</small><strong>{adapter.status}</strong></div><div><small>DHCP IPv4</small><strong>{adapter.dhcp??tr('Неизвестно','Unknown')}</strong></div><div><small>DNS</small><strong>{adapter.dns.join(', ')||'—'}</strong></div><div><small>{tr('Тип','Type')}</small><strong>{adapter.physical?tr('Физический','Physical'):tr('Другой / виртуальный','Other / virtual')}</strong></div></div>
        <h3>{tr('IP-адреса интерфейса','Interface addresses')}</h3>
        <div className="table-scroll adapt-table"><table><thead><tr><th>IP / {tr('Префикс','Prefix')}</th><th>{tr('Состояние','State')}</th></tr></thead><tbody>{addresses.map((a,i)=><tr key={i}><td className="mono">{a.ip}/{a.prefix}</td><td>{a.state}</td></tr>)}</tbody></table>{!addresses.length&&<p className="muted">{tr('Адресов нет в снимке.','No addresses in snapshot.')}</p>}</div>
        <h3>{tr('Маршруты','Routes')}</h3>
        <div className="table-scroll adapt-table"><table><thead><tr><th>{tr('Подсеть','Destination')}</th><th>{tr('Шлюз','Gateway')}</th><th>{tr('Метрика маршрута','Route metric')}</th></tr></thead><tbody>{routes.map((route,i)=><tr key={i}><td className="mono">{route.destination}</td><td className="mono">{route.gateway}</td><td>{route.metric}</td></tr>)}</tbody></table></div>
        <h3>{tr('Наблюдаемые соседи ARP / NDP','Observed ARP / NDP neighbors')}</h3>
        <p className="muted">{tr('Источник: кэш Windows. Наличие записи не подтверждает доступность сейчас, отсутствие записи не подтверждает свободный IP. Маска сети по одному MAC или IP не определяется.','Source: Windows neighbor cache. Entries do not prove current reachability; absence does not prove a free IP. A single MAC or IP does not reveal subnet mask.')}</p>
        <input value={filter} onChange={e=>{setFilter(e.target.value);setPage(0);}} placeholder={tr('Фильтр IP, MAC, состояния','Filter IP, MAC, state')} aria-label={tr('Фильтр соседей','Neighbor filter')}/>
        <div className="table-scroll adapt-table"><table><thead><tr><th>IP</th><th>MAC</th><th>{tr('Состояние','State')}</th><th/></tr></thead><tbody>{neighbors.slice(shownPage*100,(shownPage+1)*100).map((n,i)=><tr key={i}><td className="mono">{n.ip}</td><td className="mono">{n.mac||'—'}</td><td>{n.state}</td><td>{!n.ip.includes(':')&&adapter.physical&&<button disabled={pending||npcapBusy} onClick={()=>{setTarget(n.ip);setPrefix('');clearPlan();}}>{tr('Выбрать цель','Select target')}</button>}</td></tr>)}</tbody></table></div>
        <div className="actions"><button disabled={shownPage===0} onClick={()=>setPage(shownPage-1)}>←</button><span>{shownPage+1} / {lastPage+1} · {neighbors.length}</span><button disabled={shownPage===lastPage} onClick={()=>setPage(shownPage+1)}>→</button></div>
      </>}
    </div>}
    <NpcapPanel key={adapter?.guid??'none'} ready={ready&&!pending&&!snapshot?.truncated} index={adapter?.physical?index:null} adapterGuid={adapter?.physical?adapter.guid:null} tr={tr} onBusy={setNpcapBusy} chooseTarget={(ip,observedPrefix)=>{setTarget(ip);setPrefix(observedPrefix===undefined?'':String(observedPrefix));clearPlan();}}/>
    <DiscoveryPanel index={adapter?.physical?index:null} sources={adapter?.physical?addresses.filter(a=>!a.ip.includes(':')&&a.state.toLowerCase()==='preferred').map(a=>({ip:a.ip,prefix:a.prefix})):[]} candidateOptions={plan?.candidates??[]} ready={ready&&!pending&&!npcapBusy&&!snapshot?.truncated} tr={tr} chooseTarget={ip=>{setTarget(ip);setPrefix('');clearPlan();}}/>
    {adapter?.physical&&<form className="scan-form adapt-section" onSubmit={e=>{e.preventDefault();void calculate();}}>
      <h3>{tr('План дополнительного IPv4-адреса','Additional IPv4 address plan')}</h3>
      <p className="muted">{tr('Укажите известный адрес устройства и фактическую маску из его настроек. В этом срезе — частные IPv4-подсети /8–/30. Новый снимок считывается перед расчётом.','Enter the known device address and actual prefix from its settings. This slice supports private IPv4 /8–/30. Planning reads a fresh inventory.')}</p>
      <div className="remote-fields"><label>{tr('IP устройства','Device IP')}<input value={target} disabled={pending||npcapBusy} required maxLength={15} placeholder="192.168.50.3" onChange={e=>{setTarget(e.target.value);clearPlan();}}/></label><label>{tr('Префикс','Prefix')}<input type="number" min={8} max={30} value={prefix} disabled={pending||npcapBusy} required placeholder="24" onChange={e=>{setPrefix(e.target.value);clearPlan();}}/></label><button className="primary" disabled={!ready||pending||npcapBusy||!target.trim()||!prefix}>{tr('Рассчитать план','Calculate plan')}</button></div>
    </form>}
    {plan&&<div className="adapt-section">
      <h3>{tr('Предварительный план (без применения)','Proposed plan (not applied)')}</h3>
      <p className="muted">{planTime} · {plan.adapterName} #{plan.index} · {tr('Маска введена вручную, не проверена','Manual prefix, unverified')}</p>
      <div className="adapt-facts"><div><small>{tr('Цель','Target')}</small><strong>{plan.target}</strong></div><div><small>{tr('Подсеть','Subnet')}</small><strong>{plan.subnet}</strong></div><div><small>{tr('Маска','Mask')}</small><strong>{plan.mask}</strong></div><div><small>{tr('Цель в кэше выбранного адаптера','Target in selected adapter cache')}</small><strong>{plan.observedTarget?tr('Да','Yes'):tr('Не подтверждено','Not confirmed')}</strong></div></div>
      <h3>{tr('Текущие адреса → предлагаемые кандидаты','Current addresses → suggested candidates')}</h3>
      <div className="adapt-diff"><div><strong>{tr('Оставить без изменения','Keep unchanged')}</strong><p className="mono">{plan.existing.join(', ')||'—'}</p></div><div><strong>{tr('Не наблюдались в снимке','Not observed in snapshot')}</strong><p className="mono">{plan.candidates.join(', ')||'—'}</p><small>{tr('Рассмотрено адресов','Addresses considered')}: {plan.inspectedCandidates}</small></div></div>
      {plan.blockers.length>0&&<div className="adapt-warnings">{plan.blockers.map(b=><p key={b}>{labels[b]??b}</p>)}</div>}
      <p className="error">{tr('Кандидаты можно отдельно проверить в уже настроенной локальной подсети. Отсутствие MAC не доказывает отсутствие конфликта. Автоматическое применение заблокировано до реализации независимого отката.','Candidates can be checked separately within an existing on-link subnet. Absence of a MAC does not prove vacancy. Automatic apply is blocked until independent rollback is implemented.')}</p>
      <button disabled>{tr('Применить — пока недоступно','Apply — not available yet')}</button>
    </div>}
    <NetworkPreparation plan={plan} ready={ready&&!pending&&!npcapBusy} tr={tr}/>
    {pending&&<p role="status" className="muted">{tr('Чтение конфигурации…','Reading configuration…')}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
  </section>;
}
