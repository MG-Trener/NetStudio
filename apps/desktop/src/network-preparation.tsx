import {useState,useEffect,useRef} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';

type InputPlan={index:number;adapterName:string;target:string;subnet:string;candidates:string[];blockers:string[]};
type Preparation={id:string;createdAt:number;index:number;adapterName:string;adapterGuid:string;target:string;candidate:string;prefix:number;configHash:string;blockers:string[];before:{adapters:{index:number;dhcp:string|null;dns:string[]}[];addresses:{index:number;ip:string;prefix:number;state:string}[];routes:{index:number;destination:string;gateway:string;metric:number}[];truncated:boolean}};
type BaselineCheck={state:'matches_baseline'|'different'|'unknown';adapterIdentityMatches:boolean;candidateAbsent:boolean;addressesMatch:boolean;routesMatch:boolean;adapterSettingsMatch:boolean};
type Review={preparation:Preparation;state:string;configurationUnchanged:boolean;applyAvailable:boolean;watchdogAvailable:boolean;trialEligible:boolean;trialBlockers:string[];baselineCheck:BaselineCheck};
type Props={plan:InputPlan|null;ready:boolean;tr:(ru:string,en:string)=>string};
export function NetworkPreparation({plan,ready,tr}:Props){
  const [saved,setSaved]=useState<Preparation|null>(null);
  const [review,setReview]=useState<Review|null>(null);
  const [candidate,setCandidate]=useState('');
  const [replace,setReplace]=useState(false);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [loaded,setLoaded]=useState(false);
  const gate=useRef(false);
  const selected=plan?.candidates.includes(candidate)?candidate:plan?.candidates[0]??'';
  useEffect(()=>{setReplace(false);},[plan,selected]);
  useEffect(()=>{
    if(!ready)return;
    let stopped=false;
    invoke<Preparation|null>('network_preparation_get').then(p=>{if(!stopped){setSaved(p);setLoaded(true);}}).catch(e=>{if(!stopped)setError(errorText(e));});
    return()=>{stopped=true;};
  },[ready]);
  async function run(fn:()=>Promise<void>){
    if(gate.current)return;
    gate.current=true;setPending(true);setError('');
    try{await fn();}catch(e){setError(errorText(e));}finally{gate.current=false;setPending(false);}
  }
  async function prepare(){
    if(!plan||!selected||!loaded||(saved&&!replace))return;
    await run(async()=>{
      const p=await invoke<Preparation>('network_prepare',{request:{index:plan.index,target:plan.target,prefix:Number(plan.subnet.split('/')[1]),candidate:selected,confirmed:true}});
      setSaved(p);setReview(null);setReplace(false);
    });
  }
  async function recheck(){setReview(null);await run(async()=>{const result=await invoke<Review>('network_preparation_review');setSaved(result.preparation);setReview(result);});}
  async function discard(){if(!saved)return;await run(async()=>{const removed=await invoke<boolean>('network_preparation_discard',{id:saved.id});if(!removed)throw new Error('Preparation changed; reload saved proposal');setSaved(null);setReview(null);setReplace(false);});}
  const before=saved?.before.adapters.find(a=>a.index===saved.index);
  const labels:Record<string,string>={prepared:tr('План актуален по данным повторной проверки','Plan current on recheck'),expired:tr('Истёк срок плана — подготовьте новый','Plan expired — prepare again'),blocked:tr('Обнаружены препятствия для применения','Application blocked'),configuration_changed:tr('Сетевая конфигурация изменилась','Network configuration changed')};
  return <div className="adapt-section">
    <h3>{tr('Сохранение плана изменений','Save network change proposal')}</h3>
    <p className="muted">{tr('Сохраняется исходный снимок и выбранный дополнительный IP. Это подготовка, не применение и не гарантированная резервная копия для восстановления. Снимок содержит локальные сетевые сведения. План действителен для повторной проверки пять минут.','Stores the original inventory and chosen extra IP. This is preparation, not application or a guaranteed restorable backup. Inventory contains local network information. Review freshness is five minutes.')}</p>
    {plan&&plan.candidates.length>0&&<>
      <label>{tr('Предлагаемый дополнительный IP','Proposed extra IP')}<select value={selected} disabled={pending} onChange={e=>setCandidate(e.target.value)}>{plan.candidates.map(ip=><option key={ip} value={ip}>{ip}</option>)}</select></label>
      <div className="adapt-diff"><div>{tr('Не изменять существующие IP, DHCP, DNS и шлюз','Do not change existing IPs, DHCP, DNS or gateway')}</div><div className="mono">+ {selected}/{plan.subnet.split('/')[1]}</div></div>
      {plan.blockers.length>0&&<p className="error">{tr('Текущий план содержит ограничения. Сохранение не снимает запрет применения.','Current plan has blockers. Saving does not authorize application.')}</p>}
      {saved&&<label className="check"><input type="checkbox" checked={replace} disabled={pending} onChange={e=>setReplace(e.target.checked)}/>{tr('Заменить предыдущий сохранённый план.','Replace previous saved proposal.')}</label>}
      <button className="primary" disabled={!ready||!loaded||pending||!!saved&&!replace} onClick={()=>void prepare()}>{tr('Сохранить исходную конфигурацию и план','Save baseline and proposal')}</button>
    </>}
    {saved&&<>
      <h3>{tr('Сохранённый снимок (изменения не применены)','Saved inventory (no changes applied)')}</h3>
      <p className="muted">{new Date(saved.createdAt*1000).toLocaleString()} · {saved.adapterName} #{saved.index}</p>
      <div className="adapt-facts"><div><small>GUID</small><strong>{saved.adapterGuid}</strong></div><div><small>{tr('Цель','Target')}</small><strong>{saved.target}</strong></div><div><small>{tr('Дополнительный IP','Extra IP')}</small><strong>{saved.candidate}/{saved.prefix}</strong></div><div><small>DHCP</small><strong>{before?.dhcp??'—'}</strong></div><div><small>DNS</small><strong>{before?.dns.join(', ')||'—'}</strong></div></div>
      <div className="adapt-diff"><div><strong>{tr('Исходные адреса','Original addresses')}</strong><p className="mono">{saved.before.addresses.filter(a=>a.index===saved.index).map(a=>a.ip+'/'+a.prefix).join(', ')||'—'}</p></div><div><strong>{tr('Исходные маршруты','Original routes')}</strong><p className="mono">{saved.before.routes.filter(r=>r.index===saved.index).map(r=>r.destination+' → '+r.gateway).join('; ')||'—'}</p></div></div>
      {review&&<div className="adapt-section">
        <p role="status" className={review.state==='prepared'?'muted':'error'}>{labels[review.state]??review.state}</p>
        <h3>{tr('Проверка исходной конфигурации','Baseline verification')}</h3>
        <p className="muted">{tr('Сравнение с сохранённым снимком всех адаптеров. Это не подтверждение выполненного отката.','Comparison with saved inventory of all adapters. This does not confirm that rollback occurred.')}</p>
        <p role="status">{review.baselineCheck.state==='matches_baseline'?tr('Снимок совпадает','Inventory matches'):review.baselineCheck.state==='unknown'?tr('Недостаточно данных','Insufficient data'):tr('Обнаружены отличия','Differences detected')}</p>
        <div className="adapt-facts">{([
          [tr('Идентификатор адаптера','Adapter identity'),review.baselineCheck.adapterIdentityMatches],
          [tr('Дополнительный IP отсутствует','Extra IP absent'),review.baselineCheck.candidateAbsent],
          [tr('Исходные IP-адреса','Original IP addresses'),review.baselineCheck.addressesMatch],
          [tr('Маршруты и метрики','Routes and metrics'),review.baselineCheck.routesMatch],
          [tr('Адаптеры, DHCP, DNS','Adapters, DHCP, DNS'),review.baselineCheck.adapterSettingsMatch]
        ] as const).map(([label,ok])=><div key={label}><small>{label}</small><strong>{review.baselineCheck.state==='unknown'?tr('Неизвестно','Unknown'):ok?tr('Совпадает','Matches'):tr('Отличается','Differs')}</strong></div>)}</div>
        <h3>{tr('Готовность временного IP','Temporary IP readiness')}</h3>
        <p>{review.trialEligible?tr('Предварительные условия плана выполнены. Это не разрешение на изменение сети.','Proposal prerequisites met. This is not authorization to change the network.'):tr('Предварительные условия не выполнены.','Proposal prerequisites not met.')}</p>
        {review.trialBlockers.map(code=><p className="error" key={code}>{({proposal_not_current:tr('План устарел или содержит ограничения','Proposal expired or blocked'),trial_prefix_unsupported:tr('Временный режим рассчитан на /24–/30','Temporary mode requires /24–/30'),baseline_not_matched:tr('Исходный снимок не совпадает','Baseline mismatch'),
          trial_scope:tr('Неверный диапазон временного адреса','Invalid temporary IP scope'),
          trial_inventory:tr('Неполные или неоднозначные сетевые данные','Incomplete or ambiguous network data'),
          trial_identity:tr('Не подтверждён уникальный GUID физического адаптера','Unique physical adapter GUID not verified'),
          trial_link:tr('Сетевой адаптер не подключён','Adapter link is down'),
          trial_dhcp:tr('DHCP не отключён или состояние неизвестно','DHCP not disabled or unknown'),
          trial_uplink:tr('На адаптере есть маршрут по умолчанию','Adapter has default route'),
          trial_overlap:tr('Новая подсеть пересекается с существующим адресом или маршрутом','New subnet overlaps existing address or route'),
          trial_candidate_used:tr('IP уже присутствует в конфигурации, маршрутах, DNS или кэше соседей','IP already appears in configuration, routes, DNS or neighbor cache'),
          trial_target_local:tr('Адрес цели принадлежит локальному компьютеру','Target belongs to local computer')} as Record<string,string>)[code]??code}</p>)}
        <p className="muted">{tr('Предусмотренный срок временного адреса: 90 секунд. Независимый watchdog не подключён.','Planned temporary address lifetime: 90 seconds. Independent watchdog is not connected.')}</p>
        <button disabled>{tr('Добавить временный IP — пока недоступно','Add temporary IP — unavailable')}</button>
      </div>}
      <div className="actions"><button disabled={!ready||pending} onClick={()=>void recheck()}>{tr('Перепроверить конфигурацию','Recheck configuration')}</button><button disabled={!ready||pending} onClick={()=>void discard()}>{tr('Удалить сохранённый план','Discard saved proposal')}</button></div>
    </>}
    <p className="error">{tr('Применение, UAC и независимый watchdog пока не реализованы. Нет автоматического восстановления, и никакие настройки не изменяются.','Apply, UAC and independent watchdog are not implemented yet. No automatic recovery and no settings are changed.')}</p>
    {pending&&<p role="status">{tr('Подготовка…','Preparing…')}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
  </div>;
}
