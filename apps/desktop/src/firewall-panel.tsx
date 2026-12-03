import {useState,useRef} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';

type Profile={name:string;enabled:string;defaultInbound:string;defaultOutbound:string;allowLocalRules:string;allowInboundRules:string};
type Rule={id:string;name:string;enabled:string;direction:string;action:string;profile:string;sourceType:string;policySource:string;protocol:string;localPorts:string[];remotePorts:string[];localAddresses:string[];remoteAddresses:string[];filtersKnown:boolean};
type Inventory={profiles:Profile[];rules:Rule[];total:number;truncated:boolean;filtersIncomplete:boolean};
type RelatedRule={id:string;name:string;action:string;profile:string;protocol:string;localPorts:string[];evidence:'possible'|'unknown'};
type Plan={id:string;protocol:string;port:number;profile:string;remoteAddress:string;description:string;direction:string;action:string;blockers:string[];possibleBlocks:number;possibleAllows:number;unknownConditions:number;relatedRules:RelatedRule[];relatedTruncated:boolean;inventoryPartial:boolean;applyAvailable:boolean};
type Props={ready:boolean;tr:(ru:string,en:string)=>string};

function portMatches(values:string[],port:number){
  return values.some(value=>{
    if(value.toLowerCase()==='any')return true;
    if(/^\d+$/.test(value))return Number(value)===port;
    const match=/^(\d+)-(\d+)$/.exec(value);
    return !!match&&Number(match[1])<=port&&Number(match[2])>=port;
  });
}

export function FirewallPanel({ready,tr}:Props){
  const [snapshot,setSnapshot]=useState<Inventory|null>(null);
  const [timestamp,setTimestamp]=useState('');
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [query,setQuery]=useState('');
  const [direction,setDirection]=useState('');
  const [action,setAction]=useState('');
  const [enabled,setEnabled]=useState('');
  const [portFilter,setPortFilter]=useState('');
  const [page,setPage]=useState(0);
  const [selected,setSelected]=useState<number|null>(null);
  const [protocol,setProtocol]=useState<'tcp'|'udp'>('tcp');
  const [port,setPort]=useState('');
  const [profile,setProfile]=useState<'domain'|'private'|'public'>('private');
  const [scope,setScope]=useState('LocalSubnet');
  const [description,setDescription]=useState('');
  const [plan,setPlan]=useState<Plan|null>(null);
  const [planTime,setPlanTime]=useState('');
  const gate=useRef(false);
  async function run(fn:()=>Promise<void>){
    if(gate.current)return;
    gate.current=true;setPending(true);setError('');
    try{await fn();}catch(e){setError(errorText(e));}finally{gate.current=false;setPending(false);}
  }
  async function refresh(){
    setPlan(null);
    await run(async()=>{
      const value=await invoke<Inventory>('firewall_inventory');
      setSnapshot(value);setTimestamp(new Date().toLocaleString());setPage(0);setSelected(null);
    });
  }
  function clearPlan(){setPlan(null);setError('');}
  async function prepare(){
    if(!port||!Number.isInteger(Number(port))||Number(port)<1||Number(port)>65535||!description.trim()||!scope.trim())return;
    clearPlan();
    await run(async()=>{
      const result=await invoke<Plan>('firewall_plan',{request:{protocol,port:Number(port),profile,remoteAddress:scope.trim(),description:description.trim()}});
      setPlan(result);setPlanTime(new Date().toLocaleString());
    });
  }
  const q=query.toLocaleLowerCase();
  const validPort=portFilter===''||(/^\d{1,5}$/.test(portFilter)&&Number(portFilter)>=1&&Number(portFilter)<=65535);
  const rows=(snapshot?.rules??[]).map((rule,index)=>({rule,index})).filter(({rule:r})=>
    (!direction||r.direction.toLowerCase()===direction)&&(!action||r.action.toLowerCase()===action)&&(!enabled||r.enabled.toLowerCase()===enabled)&&
    (!q||[r.id,r.name,r.profile,r.protocol,r.sourceType,r.policySource,...r.localAddresses,...r.remoteAddresses].some(v=>v.toLocaleLowerCase().includes(q)))&&
    (!portFilter||validPort&&(!r.filtersKnown||portMatches(r.localPorts,Number(portFilter))||portMatches(r.remotePorts,Number(portFilter))))
  );
  const last=Math.max(0,Math.ceil(rows.length/100)-1),current=Math.min(page,last);
  const detail=selected===null?null:snapshot?.rules[selected];
  const blockers:Record<string,string>={
    inventory_partial:tr('Снимок неполный или условия правил неизвестны.','Inventory incomplete or rule conditions unknown.'),
    profile_ambiguous:tr('Получено несколько записей выбранного профиля.','Multiple records for the selected profile.'),
    local_rules_unknown:tr('Разрешение локальных правил не подтверждено.','Local rule permission is unconfirmed.'),
    inbound_rules_unknown:tr('Разрешение входящих правил не подтверждено.','Inbound rule permission is unconfirmed.'),
    profile_unknown:tr('Профиль не найден.','Profile not found.'),
    profile_disabled_or_unknown:tr('Профиль отключён или состояние неизвестно.','Profile disabled or unknown.'),
    local_rules_disallowed:tr('Политика не разрешает локальные правила.','Policy disallows local rules.'),
    inbound_rules_disallowed:tr('Политика не разрешает входящие правила.','Policy disallows inbound rules.'),
    review_block_rules:tr('Есть потенциально применимые блокирующие правила. Проверьте их условия.','Potentially applicable block rules require review.'),
    review_unknown_rules:tr('Часть условий потенциально применимых правил неизвестна.','Some potentially applicable rule conditions are unknown.')
  };
  const translate=(value:string)=>value.split(',').map(part=>{const key=part.trim().toLowerCase();const words:Record<string,string>={domain:tr('Доменная','Domain'),private:tr('Частная','Private'),public:tr('Общедоступная','Public'),inbound:tr('Входящие','Inbound'),outbound:tr('Исходящие','Outbound'),allow:tr('Разрешить','Allow'),block:tr('Блокировать','Block'),true:tr('Да','Yes'),false:tr('Нет','No'),any:tr('Любой','Any'),local:tr('Локальный','Local'),unknown:tr('Неизвестно','Unknown'),notconfigured:tr('Не задано','Not configured')};return words[key]??part.trim();}).join(', ');
  const portLabel=(r:Rule,values:string[])=>r.filtersKnown?values.join(', ')||'—':tr('Неизвестно','Unknown');
  return <section className="panel adapt-panel firewall-panel">
    <h2>{tr('Брандмауэр Windows','Windows Firewall Manager')}</h2>
    <p className="muted">{tr('Действующая политика ActiveStore. Только чтение и предварительный план; разрешающее правило не создаёт слушающий сервис и не гарантирует доступность порта.','ActiveStore policy. Read-only inventory and proposal; an allow rule does not create a listener or guarantee port reachability.')}</p>
    <div className="actions"><button className="primary" disabled={!ready||pending} onClick={()=>void refresh()}>{tr('Обновить правила и профили','Read Firewall')}</button>{timestamp&&<span className="muted">{timestamp}</span>}</div>
    <form className="adapt-section" onSubmit={e=>{e.preventDefault();void prepare();}}>
      <h3>{tr('Разрешить порт — предварительный план','Single-port allow rule proposal')}</h3>
      <p className="muted">{tr('Входящее правило, один профиль и ограниченный источник. Не выполняет изменения.','Inbound rule, one profile and restricted source. No changes performed.')}</p>
      <div className="remote-fields"><label>{tr('Протокол','Protocol')}<select value={protocol} disabled={pending} onChange={e=>{setProtocol(e.target.value as 'tcp'|'udp');clearPlan();}}><option value="tcp">TCP</option><option value="udp">UDP</option></select></label><label>{tr('Локальный порт','Local port')}<input type="number" min={1} max={65535} required value={port} disabled={pending} onChange={e=>{setPort(e.target.value);clearPlan();}}/></label><label>{tr('Профиль','Profile')}<select value={profile} disabled={pending} onChange={e=>{setProfile(e.target.value as 'domain'|'private'|'public');clearPlan();}}><option value="private">{tr('Частная','Private')}</option><option value="domain">{tr('Доменная','Domain')}</option><option value="public">{tr('Общедоступная','Public')}</option></select></label></div>
      <label>{tr('Источник: LocalSubnet или частный IPv4 /24–/32','Source: LocalSubnet or private IPv4 /24–/32')}<input value={scope} maxLength={32} required disabled={pending} onChange={e=>{setScope(e.target.value);clearPlan();}}/></label>
      <label>{tr('Назначение правила','Rule description')}<input value={description} maxLength={128} required disabled={pending} onChange={e=>{setDescription(e.target.value);clearPlan();}} placeholder={tr('Например: интеграция анализатора','For example: analyzer integration')}/></label>
      <button className="primary" disabled={!ready||pending||!port||!scope.trim()||!description.trim()}>{tr('Проверить правило','Prepare proposal')}</button>
    </form>
    {plan&&<div className="adapt-section"><h3>{tr('Предлагаемое правило (не применено)','Proposed rule (not applied)')}</h3><p className="muted">{planTime} · {plan.id}</p>
      <div className="adapt-facts"><div><small>{tr('Действие','Action')}</small><strong>{tr('Разрешить · Входящие','Allow · Inbound')}</strong></div><div><small>{tr('Протокол / порт','Protocol / port')}</small><strong>{plan.protocol.toUpperCase()} / {plan.port}</strong></div><div><small>{tr('Профиль','Profile')}</small><strong>{translate(plan.profile)}</strong></div><div><small>{tr('Источник','Source')}</small><strong>{plan.remoteAddress}</strong></div></div>
      <p>{plan.description}</p>
      <h3>{tr('Проверка существующих правил для выбранного порта','Existing rules for selected port')}</h3>
      <div className="adapt-facts"><div><small>{tr('Возможные разрешения','Possible allows')}</small><strong>{plan.possibleAllows}</strong></div><div><small>{tr('Возможные блокировки','Possible blocks')}</small><strong>{plan.possibleBlocks}</strong></div><div><small>{tr('Неизвестные условия','Unknown conditions')}</small><strong>{plan.unknownConditions}</strong></div></div>
      <p className="muted">{tr('Сравниваются направление, профиль, протокол и локальный порт. Адреса, программы, сервисы и приоритет политики могут изменить результат. Счётчики не доказывают доступность порта и могут пересекаться.','Compares direction, profile, protocol and local port. Addresses, applications, services and policy precedence may affect the outcome. Counts are not reachability evidence and may overlap.')}</p>
      {plan.relatedRules.length>0&&<div className="table-scroll"><table><thead><tr><th>{tr('Правило','Rule')}</th><th>{tr('Действие','Action')}</th><th>{tr('Профиль','Profile')}</th><th>{tr('Протокол / порт','Protocol / port')}</th><th>{tr('Совпадение','Match')}</th></tr></thead><tbody>{plan.relatedRules.map((r,i)=><tr key={i}><td title={r.id}>{r.name||r.id}</td><td>{translate(r.action)}</td><td>{translate(r.profile)}</td><td>{r.protocol||'—'} / {r.localPorts.join(', ')||'—'}</td><td>{r.evidence==='unknown'?tr('Неизвестно','Unknown'):tr('Возможно','Possible')}</td></tr>)}</tbody></table></div>}
      {plan.relatedTruncated&&<p className="muted">{tr('Показаны первые 100 потенциально применимых правил.','Showing first 100 potentially applicable rules.')}</p>}
      {!plan.relatedRules.length&&<p>{tr('В полученном снимке подходящих правил не найдено.','No matching rules found in the retrieved snapshot.')}</p>}
      {plan.blockers.length>0&&<div className="adapt-warnings">{plan.blockers.map(b=><p key={b}>{blockers[b]??b}</p>)}</div>}
      <p className="error">{tr('Применение и отключение Firewall недоступны до проверки привилегированного helper и отката.','Apply and Firewall disabling unavailable until privileged helper and rollback are verified.')}</p><button disabled>{tr('Применить — недоступно','Apply — unavailable')}</button>
    </div>}
    {snapshot&&<>
      <div className="adapt-section"><h3>{tr('Профили брандмауэра','Firewall profiles')}</h3>
        <div className="adapt-facts">{snapshot.profiles.map(p=><div key={translate(p.name)}><strong>{translate(p.name)}</strong><p>{tr('Включён','Enabled')}: {translate(p.enabled)}</p><small>{tr('Входящие по умолчанию','Default inbound')}: {translate(p.defaultInbound)}</small><small>{tr('Исходящие по умолчанию','Default outbound')}: {translate(p.defaultOutbound)}</small><small>{tr('Локальные правила','Local rules')}: {translate(p.allowLocalRules)}</small><small>{tr('Входящие правила','Inbound rules')}: {translate(p.allowInboundRules)}</small></div>)}</div>
        {!snapshot.profiles.length&&<p className="error">{tr('Профили не получены.','Profiles unavailable.')}</p>}
        <p className="muted">{tr('Это настройки профилей, а не определение того, какой профиль сейчас привязан к конкретному адаптеру.','These are profile settings, not identification of the active profile on a particular adapter.')}</p>
      </div>
      <div className="adapt-section"><h3>{tr('Правила действующей политики','Active policy rules')} · {snapshot.rules.length}/{snapshot.total}</h3>
        {(snapshot.truncated||snapshot.filtersIncomplete)&&<p className="error">{tr('Снимок ограничен или часть условий правил неизвестна. Не считайте его полным.','Inventory is limited or some rule conditions are unknown. Do not treat it as exhaustive.')}</p>}
        <div className="editor-search">
          <input aria-label={tr('Поиск правил','Search rules')} placeholder={tr('Имя, ID, профиль, адрес','Name, ID, profile, address')} value={query} onChange={e=>{setQuery(e.target.value);setPage(0);}}/>
          <input aria-label={tr('Фильтр порта','Port filter')} placeholder={tr('Порт','Port')} value={portFilter} maxLength={5} onChange={e=>{setPortFilter(e.target.value);setPage(0);}}/>
          <select aria-label={tr('Направление','Direction')} value={direction} onChange={e=>{setDirection(e.target.value);setPage(0);}}><option value="">{tr('Все направления','All directions')}</option><option value="inbound">{tr('Входящие','Inbound')}</option><option value="outbound">{tr('Исходящие','Outbound')}</option></select>
          <select aria-label={tr('Действие','Action')} value={action} onChange={e=>{setAction(e.target.value);setPage(0);}}><option value="">{tr('Все действия','All actions')}</option><option value="allow">{tr('Разрешить','Allow')}</option><option value="block">{tr('Блокировать','Block')}</option></select>
          <select aria-label={tr('Состояние','State')} value={enabled} onChange={e=>{setEnabled(e.target.value);setPage(0);}}><option value="">{tr('Все состояния','All states')}</option><option value="true">{tr('Включено','Enabled')}</option><option value="false">{tr('Отключено','Disabled')}</option></select>
        </div>
        {!validPort&&<p className="error">{tr('Укажите порт от 1 до 65535.','Enter a port from 1 to 65535.')}</p>}
        <p className="muted">{tr('Фильтр порта учитывает числовые значения, диапазоны и Any; неизвестные условия остаются в выборке. Специальные динамические обозначения могут не совпасть.','Port filter covers numeric values, ranges and Any; unknown conditions remain visible. Special dynamic tokens may not match.')}</p>
        <div className="table-scroll firewall-rules"><table><thead><tr><th>{tr('Правило','Rule')}</th><th>{tr('Состояние','Enabled')}</th><th>{tr('Направление','Direction')}</th><th>{tr('Действие','Action')}</th><th>{tr('Профиль','Profile')}</th><th>{tr('Протокол / локальные порты','Protocol / local ports')}</th><th>{tr('Источник политики','Policy source')}</th></tr></thead><tbody>{rows.slice(current*100,(current+1)*100).map(({rule:r,index})=><tr key={index}><td><button className="remote-file" onClick={()=>setSelected(index)}>{r.name||r.id}</button></td><td>{translate(r.enabled)}</td><td>{translate(r.direction)}</td><td>{translate(r.action)}</td><td>{translate(r.profile)}</td><td>{r.protocol||'—'} · {portLabel(r,r.localPorts)}</td><td>{translate(r.sourceType)||'—'}</td></tr>)}</tbody></table></div>
        <div className="actions"><button disabled={current===0} onClick={()=>setPage(current-1)}>←</button><span>{current+1}/{last+1} · {rows.length}</span><button disabled={current===last} onClick={()=>setPage(current+1)}>→</button></div>
        {detail&&<div className="transfer-plan"><div className="job-line"><strong>{detail.name}</strong><button onClick={()=>setSelected(null)}>×</button></div><p className="mono">ID: {detail.id}</p><p>{tr('Источник политики','Policy source')}: {translate(detail.sourceType)} · {detail.policySource||'—'}</p><p>{tr('Локальные порты','Local ports')}: {portLabel(detail,detail.localPorts)}</p><p>{tr('Удалённые порты','Remote ports')}: {portLabel(detail,detail.remotePorts)}</p><p>{tr('Локальные адреса','Local addresses')}: {portLabel(detail,detail.localAddresses)}</p><p>{tr('Удалённые адреса','Remote addresses')}: {portLabel(detail,detail.remoteAddresses)}</p><p className="muted">{tr('Другие условия (программа, сервис, интерфейс, IPsec) пока не отображаются. Правило не изменяется.','Other conditions (application, service, interface, IPsec) are not shown yet. Rule is not modified.')}</p></div>}
      </div>
    </>}
    {pending&&<p role="status">{tr('Чтение действующей политики…','Reading active policy…')}</p>}
    {error&&<p role="alert" className="error">{error}</p>}
  </section>;
}
