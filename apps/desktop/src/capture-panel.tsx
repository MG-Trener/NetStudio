import {useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {TcpStreamPanel} from './tcp-stream-panel';
import {captureFilter,hexRows,tcpFlags,type CapturePacket,type Capture} from './capture-model';
const MAX_BYTES=8*1024*1024;
const PAGE_SIZE=100;
type Props={ready:boolean;tr:(ru:string,en:string)=>string};
function readFile(file:File):Promise<string>{
  return new Promise((resolve,reject)=>{
    const reader=new FileReader();
    reader.onerror=()=>reject(new Error('File read failed'));
    reader.onabort=()=>reject(new Error('File read cancelled'));
    reader.onload=()=>{
      if(typeof reader.result!=='string'){reject(new Error('Invalid file data'));return;}
      const marker=reader.result.indexOf(',');
      if(marker<0){reject(new Error('Invalid file encoding'));return;}
      resolve(reader.result.slice(marker+1));
    };
    reader.readAsDataURL(file);
  });
}
export function CapturePanel({ready,tr}:Props){
  const input=useRef<HTMLInputElement|null>(null);
  const running=useRef(false);
  const [file,setFile]=useState<File|null>(null);
  const [etlMode,setEtlMode]=useState<'packets'|'drops'>('packets');
  const [component,setComponent]=useState('');
  const [cleanupWarning,setCleanupWarning]=useState(false);
  const [capture,setCapture]=useState<Capture|null>(null);
  const [selected,setSelected]=useState<CapturePacket|null>(null);
  const [selectedStream,setSelectedStream]=useState<number|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [protocol,setProtocol]=useState('');
  const [query,setQuery]=useState('');
  const [page,setPage]=useState(0);
  function clear(){
    setCapture(null);setSelected(null);setSelectedStream(null);setError('');setFile(null);setCleanupWarning(false);setEtlMode('packets');setComponent('');
    setProtocol('');setQuery('');setPage(0);
    if(input.current)input.current.value='';
  }
  const isEtl=!!file&&file.name.toLowerCase().endsWith('.etl');
  const componentValid=!component||(/^\d+$/.test(component)&&Number(component)>=1&&Number(component)<=4294967295);
  async function parse(){
    if(!ready||!file||running.current||(isEtl&&!componentValid))return;
    if(file.size>MAX_BYTES){setError(tr('Файл больше 8 МиБ.','File exceeds 8 MiB.'));return;}
    running.current=true;setPending(true);setError('');setCleanupWarning(false);setCapture(null);setSelected(null);setSelectedStream(null);setPage(0);setQuery('');setProtocol('');
    try{const data=await readFile(file);if(isEtl){const result=await invoke<{capture:Capture;cleanupWarning:boolean}>('capture_convert_etl',{data,mode:etlMode,componentId:component?Number(component):null});setCapture(result.capture);setCleanupWarning(result.cleanupWarning);}else{setCapture(await invoke<Capture>('capture_parse',{data}));}}
    catch(e){setError(errorText(e));}
    finally{running.current=false;setPending(false);}
  }
  const rows=capture?captureFilter(capture.packets,protocol,query):[];
  const pageCount=Math.max(1,Math.ceil(rows.length/PAGE_SIZE));
  const currentPage=Math.min(page,pageCount-1);
  const protocols=[...new Set(capture?.packets.map(p=>p.protocol)??[])].sort();
  const stateLabel=(state:string)=>({
    decoded:tr('Заголовок разобран','Header decoded'),truncated:tr('Усечён','Truncated'),
    malformed:tr('Некорректный заголовок','Malformed header'),fragment:tr('Фрагмент IP','IP fragment'),
    unsupported:tr('Не разобран','Unsupported')
  } as Record<string,string>)[state]??state;
  return <section className="panel">
    <h3>{tr('Анализ сохранённого захвата','Offline capture analysis')}</h3>
    <p className="muted">{tr('Откройте локальный PCAP, PCAPNG или ETL Pktmon, на анализ которого у вас есть разрешение. Данные не отправляются в сеть и не сохраняются в журнале NetStudio.','Open a local PCAP, PCAPNG or Pktmon ETL that you are authorized to analyze. Data is not sent over the network or stored in the NetStudio log.')}</p>
    <div className="form-row">
      <label>{tr('Файл захвата (до 8 МиБ)','Capture file (up to 8 MiB)')}<input ref={input} type="file" accept=".pcap,.pcapng,.cap,.etl" disabled={pending} onChange={e=>{setFile(e.target.files?.[0]??null);setCleanupWarning(false);setEtlMode('packets');setComponent('');setCapture(null);setSelected(null);setSelectedStream(null);setError('');setPage(0);setQuery('');setProtocol('');}}/></label>
      <button className="primary" disabled={!ready||!file||pending||(isEtl&&!componentValid)} onClick={()=>void parse()}>{pending?tr('Обработка…','Processing…'):isEtl?tr('Преобразовать и открыть','Convert and open'):tr('Открыть захват','Open capture')}</button>
      <button disabled={pending||(!file&&!capture)} onClick={clear}>{tr('Закрыть файл','Close file')}</button>
    </div>
    {isEtl&&<><div className="form-row"><label>{tr('Режим конвертации','Conversion mode')}<select value={etlMode} disabled={pending} onChange={e=>{setEtlMode(e.target.value as 'packets'|'drops');setCapture(null);setSelected(null);setSelectedStream(null);}}><option value="packets">{tr('Обычные пакеты (без потерь)','Regular packets (excluding drops)')}</option><option value="drops">{tr('Только отброшенные пакеты','Dropped packets only')}</option></select></label><label>{tr('ID компонента (необязательно)','Component ID (optional)')}<input value={component} maxLength={10} inputMode="numeric" disabled={pending} onChange={e=>{setComponent(e.target.value);setCapture(null);setSelected(null);setSelectedStream(null);}}/></label></div><p className="muted">{tr('ETL и результат ограничены 8 МиБ. Исходный файл не меняется. PCAPNG не сохраняет все метаданные Pktmon о потерях и прохождении сетевого стека. Временные копии удаляются после обработки при возможности.','ETL and output are limited to 8 MiB. Original file is unchanged. PCAPNG does not preserve all Pktmon drop and network-stack metadata. Temporary copies are removed after processing when possible.')}</p></>}
    {cleanupWarning&&<p className="error" role="alert">{tr('Не удалось подтвердить удаление временных файлов capture-convert-* в каталоге данных NetStudio. Проверьте вручную.','Temporary capture-convert-* cleanup in NetStudio app data was not confirmed. Inspect manually.')}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
    {capture&&<>
      <p><strong>{capture.format}</strong> · {tr('Пакетов','Packets')}: {capture.packets.length} · {tr('Разобрано байт','Bytes parsed')}: {capture.parsedBytes} / {capture.fileBytes}</p>
      {capture.limited&&<p className="error" role="status">{tr('Достигнут лимит анализа. Остаток файла не проверен.','Analysis limit reached. Remaining file data was not validated.')}</p>}
      {capture.skippedPacketBlocks>0&&<p className="muted">{tr('Пропущено устаревших блоков пакетов','Obsolete packet blocks skipped')}: {capture.skippedPacketBlocks}</p>}
      <div className="form-row">
        <label>{tr('Протокол','Protocol')}<select value={protocol} onChange={e=>{setProtocol(e.target.value);setPage(0);setSelected(null);}}><option value="">{tr('Все','All')}</option>{protocols.map(p=><option key={p} value={p}>{p}</option>)}</select></label>
        <label>{tr('IP, порт, номер, протокол','IP, port, number, protocol')}<input value={query} maxLength={128} onChange={e=>{setQuery(e.target.value);setPage(0);setSelected(null);}}/></label>
      </div>
      <p className="muted">{tr('Найдено','Matching')}: {rows.length} / {capture.packets.length}. {tr('Время — секунды Unix UTC.','Time is Unix UTC seconds.')}</p>
      <div className="table-scroll"><table><thead><tr><th>№</th><th>{tr('Время','Time')}</th><th>{tr('Источник','Source')}</th><th>{tr('Назначение','Destination')}</th><th>{tr('Протокол','Protocol')}</th><th>{tr('Байт','Bytes')}</th><th>{tr('Состояние','State')}</th></tr></thead>
        <tbody>{rows.slice(currentPage*PAGE_SIZE,(currentPage+1)*PAGE_SIZE).map(p=><tr key={p.number} className={selected?.number===p.number?'file-selected':''}><td><button className="remote-file" onClick={()=>setSelected(p)}>{p.number}</button></td><td className="mono">{p.timestamp??'—'}</td><td className="mono">{p.source??'—'}{p.sourcePort!=null?' · '+p.sourcePort:''}</td><td className="mono">{p.destination??'—'}{p.destinationPort!=null?' · '+p.destinationPort:''}</td><td>{p.protocol}</td><td>{p.capturedLength}/{p.originalLength}</td><td>{stateLabel(p.decodeState)}</td></tr>)}</tbody>
      </table></div>
      <div className="actions"><button disabled={currentPage===0} onClick={()=>setPage(currentPage-1)}>←</button><span>{currentPage+1} / {pageCount}</span><button disabled={currentPage+1>=pageCount} onClick={()=>setPage(currentPage+1)}>→</button></div>
      {selected&&<div className="transfer-plan"><h3>{tr('Пакет','Packet')} №{selected.number} · {selected.protocol}</h3>
        <p>{tr('Секция / интерфейс','Section / interface')}: {selected.section} / {selected.interface} · LinkType: {selected.linkType} · {stateLabel(selected.decodeState)}</p>
        {selected.tcpFlags!==null&&<p>TCP flags: {tcpFlags(selected.tcpFlags)}</p>}
        {selected.streamId!=null&&<button onClick={()=>setSelectedStream(selected.streamId??null)}>{tr('Просмотреть TCP-поток','Follow TCP stream')} #{selected.streamId}</button>
        <p className="muted">{tr('HEX / ASCII: первые','HEX / ASCII: first')} {selected.preview.length} / {selected.capturedLength} {tr('захваченных байт','captured bytes')}. {tr('Содержимое не выполняется.','Contents are not executed.')}</p>
        <pre style={{overflow:'auto',maxHeight:'24rem',whiteSpace:'pre'}}>{hexRows(selected.preview)}</pre>
        <button onClick={()=>setSelected(null)}>{tr('Закрыть пакет','Close packet')}</button>
      </div>}
      <TcpStreamPanel key={selectedStream??0} data={capture.tcpStreams} selectedId={selectedStream} onSelect={setSelectedStream} tr={tr}/>
    </>}
  </section>;
}
