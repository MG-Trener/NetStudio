import {useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {CapturePanel} from './capture-panel';
import {CapturePlanPanel} from './capture-plan-panel';
type QueryResult={state:string;output:string|null};
type Inventory={availability:string;captureMode:string;capabilityHints:{startMentioned:boolean;stopMentioned:boolean;filterMentioned:boolean;convertMentioned:boolean;nativeVerified:boolean};help:QueryResult;status:QueryResult;filters:QueryResult;components:QueryResult;counters:QueryResult};
type Props={ready:boolean;tr:(ru:string,en:string)=>string};
export function PktmonPanel({ready,tr}:Props){
  const [data,setData]=useState<Inventory|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const running=useRef(false);
  async function refresh(){
    if(!ready||running.current)return;
    running.current=true;setPending(true);setError('');setData(null);
    try{setData(await invoke<Inventory>('pktmon_inventory'));}
    catch(e){setError(errorText(e));}
    finally{running.current=false;setPending(false);}
  }
  const label=(state:string)=>({
    present:tr('Обнаружен','Present'),not_found:tr('Не найден','Not found'),
    unsupported:tr('ОС не поддерживается','Unsupported OS'),unknown:tr('Не удалось определить','Unknown'),
    ok:tr('Получено','Read'),timeout:tr('Истекло время ожидания','Timed out'),
    output_limit:tr('Превышен лимит вывода','Output limit'),invalid_output:tr('Неподдерживаемая кодировка','Unsupported encoding'),
    diagnostics_failed:tr('Команда не выполнена: проверьте права и версию Windows','Command failed: check permissions and Windows version')
  } as Record<string,string>)[state]??tr('Нет подтверждённых данных','No verified data');
  const rows=data?[
    {title:tr('Состояние захвата','Capture status'),result:data.status},
    {title:tr('Настроенные фильтры','Configured filters'),result:data.filters},
    {title:tr('Сетевые компоненты','Network components'),result:data.components},
    {title:tr('Счётчики пакетов и потерь','Packet and drop counters'),result:data.counters},
    {title:tr('Справка установленной версии','Installed command help'),result:data.help}
  ]:[];
  return <section className="panel">
    <h2>{tr('Анализ пакетов — Pktmon','Packet Analyzer — Pktmon')}</h2>
    <p className="muted">{tr('Штатный Packet Monitor Windows. Npcap не требуется. Доступен просмотр локальных файлов захвата и чтение системной информации.','Native Windows Packet Monitor. Npcap is not required. Local capture files and read-only system inventory are available.')}</p>
    <div className="actions"><button className="primary" disabled={!ready||pending} onClick={()=>void refresh()}>{pending?tr('Проверка…','Checking…'):tr('Проверить Pktmon','Check Pktmon')}</button></div>
    {pending&&<p role="status">{tr('Чтение справки, состояния, фильтров, компонентов и счётчиков. Захват не запускается.','Reading help, status, filters, components and counters. No capture is started.')}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
    {data&&<><p><strong>Pktmon:</strong> {label(data.availability)} · {tr('Захват недоступен в текущей реализации','Capture unavailable in this implementation')}</p>
      <p className="muted">{tr('Вывод команд показан в исходном виде. Ошибка чтения не означает, что захват остановлен или фильтров нет.','Command output is displayed as received. Read failure does not mean capture is stopped or filters are empty.')}</p>
      <div className="adapt-facts">{([
        ['start',data.capabilityHints.startMentioned],['stop',data.capabilityHints.stopMentioned],
        ['filter',data.capabilityHints.filterMentioned],['etl2pcap',data.capabilityHints.convertMentioned]
      ] as const).map(([name,mentioned])=><div key={name}><small>{name}</small><strong>{mentioned?tr('Упоминается в справке','Mentioned in help'):tr('Не подтверждено','Unconfirmed')}</strong></div>)}</div>
      <p className="muted">{tr('Наличие названия команды в справке не подтверждает её синтаксис, права или возможность безопасного запуска.','A command name in help does not verify syntax, permissions or safe capture.')}</p>
      {rows.map((row,i)=><details key={i} open={i===0||undefined}><summary>{row.title} — {label(row.result.state)}</summary>{row.result.output!==null?<pre style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere',maxHeight:'24rem',overflow:'auto'}}>{row.result.output||tr('Пустой вывод','Empty output')}</pre>:<p className="muted">{label(row.result.state)}</p>}</details>)}
    </>}
    <h3>{tr('Захват и анализ','Capture and analysis')}</h3>
    <p className="muted">{tr('Запуск записи ETL ещё не подключён. Сохранённый ETL можно преобразовать и открыть ниже. NetStudio не изменяет существующие фильтры, не останавливает чужой захват и не запрашивает повышение прав.','ETL recording is not connected yet. Existing ETL can be converted and opened below. NetStudio does not change existing filters, stop another capture or request elevation.')}</p>
    <CapturePlanPanel ready={ready} tr={tr}/>
    <CapturePanel ready={ready} tr={tr}/>
  </section>;
}
