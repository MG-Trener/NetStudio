import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {CopyTextButton,Pager,TaskProgress} from './ui-common';
import {tableTsv} from './result-table-model';
import {errorText} from './ipc';
import {TcpStreamPanel} from './tcp-stream-panel';
import {hexRows,tcpFlags,type CapturePacket,type CaptureSummary,type CapturePage,type TcpStream} from './capture-model';
const MAX_ETL_BYTES=8*1024*1024;
const MAX_CAPTURE_BYTES=256*1024*1024;
const CHUNK_BYTES=256*1024;
type ImportProgress={id:string;received:number;parsed:number;packets:number;limited:boolean};
type Props={ready:boolean;tr:(ru:string,en:string)=>string};
function readFile(file:Blob):Promise<string>{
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
  const cancelImport=useRef(false);
  const [importProgress,setImportProgress]=useState<ImportProgress|null>(null);
  const [importPhase,setImportPhase]=useState<'reading'|'finishing'|null>(null);
  const [importNotice,setImportNotice]=useState('');
  const [file,setFile]=useState<File|null>(null);
  const [etlMode,setEtlMode]=useState<'packets'|'drops'>('packets');
  const [component,setComponent]=useState('');
  const [cleanupWarning,setCleanupWarning]=useState(false);
  const [capture,setCapture]=useState<CaptureSummary|null>(null);
  const [resultPage,setResultPage]=useState<CapturePage|null>(null);
  const [pagePending,setPagePending]=useState(false);
  const [packetNumber,setPacketNumber]=useState<number|null>(null);
  const [streamDetail,setStreamDetail]=useState<TcpStream|null>(null);
  const [selected,setSelected]=useState<CapturePacket|null>(null);
  const [selectedStream,setSelectedStream]=useState<number|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [protocol,setProtocol]=useState('');
  const [query,setQuery]=useState('');
  const [page,setPage]=useState(0);
  function resetView(){setImportProgress(null);setImportNotice('');setCapture(null);setResultPage(null);setPacketNumber(null);setStreamDetail(null);setSelected(null);setSelectedStream(null);}
  async function release(){
    await invoke('capture_clear');resetView();
  }
  async function clear(){
    if(running.current)return;
    running.current=true;setPending(true);
    try{await release();}catch(e){setError(errorText(e));return;}finally{running.current=false;setPending(false);}
    setCapture(null);setSelected(null);setSelectedStream(null);setError('');setFile(null);setCleanupWarning(false);setEtlMode('packets');setComponent('');
    setProtocol('');setQuery('');setPage(0);
    if(input.current)input.current.value='';
  }
  async function chooseFile(next:File|null){
    if(running.current)return;
    running.current=true;setPending(true);setError('');
    try{await release();setFile(next);setCleanupWarning(false);setEtlMode('packets');setComponent('');setPage(0);setQuery('');setProtocol('');}
    catch(e){setError(errorText(e));if(input.current)input.current.value='';}
    finally{running.current=false;setPending(false);}
  }
  const isEtl=!!file&&file.name.toLowerCase().endsWith('.etl');
  const componentValid=!component||(/^\d+$/.test(component)&&Number(component)>=1&&Number(component)<=4294967295);
  async function parse(){
    if(!ready||!file||running.current||(isEtl&&!componentValid))return;
    const limit=isEtl?MAX_ETL_BYTES:MAX_CAPTURE_BYTES;
    if(file.size>limit||file.size<4){setError(isEtl?tr('ETL: допустимо от 4 байт до 8 МиБ.','ETL: 4 bytes to 8 MiB allowed.'):tr('PCAP/PCAPNG: допустимо от 4 байт до 256 МиБ.','PCAP/PCAPNG: 4 bytes to 256 MiB allowed.'));return;}
    running.current=true;cancelImport.current=false;setPending(true);setError('');setCleanupWarning(false);resetView();setPage(0);setQuery('');setProtocol('');
    let importId:string|null=null;
    try{
      await release();
      if(isEtl){
        const data=await readFile(file);
        const result=await invoke<{capture:CaptureSummary;cleanupWarning:boolean}>('capture_convert_etl',{data,mode:etlMode,componentId:component?Number(component):null});
        setCapture(result.capture);setCleanupWarning(result.cleanupWarning);
      }else{
        setImportPhase('reading');
        importId=await invoke<string>('capture_import_begin',{size:file.size});
        let offset=0;
        while(offset<file.size&&!cancelImport.current){
          const end=Math.min(file.size,offset+CHUNK_BYTES);
          const data=await readFile(file.slice(offset,end));
          if(cancelImport.current)break;
          const value:ImportProgress=await invoke<ImportProgress>('capture_import_append',{id:importId,offset,data});
          if(value.id!==importId||value.received!==end)throw new Error(tr('Нарушена последовательность импорта.','Capture import sequence mismatch.'));
          setImportProgress(value);
          offset=value.received;
          if(value.limited)break;
        }
        if(cancelImport.current){
          await invoke('capture_import_abort',{id:importId});
          importId=null;setImportNotice(tr('Импорт отменён. Частичные данные удалены из рабочего кэша.','Import cancelled. Partial data removed from the working cache.'));
          setImportProgress(null);
        }else{
          setImportPhase('finishing');
          setCapture(await invoke<CaptureSummary>('capture_import_finish',{id:importId}));
          importId=null;
        }
      }
    }catch(e){
      setError(errorText(e));
      if(importId){try{await invoke('capture_import_abort',{id:importId});}catch{setImportNotice(tr('Не удалось подтвердить очистку. Закройте файл перед повтором.','Cleanup not confirmed. Close the file before retrying.'));}}
    }finally{running.current=false;setImportPhase(null);setPending(false);}
  }
  const captureId=capture?.id;
  useEffect(()=>{
    setResultPage(null);setPagePending(!!captureId);
    if(!captureId)return;
    let disposed=false;
    const timer=window.setTimeout(()=>{
      void invoke<CapturePage>('capture_page',{id:captureId,page,protocol,query}).then(value=>{
        if(!disposed&&value.id===captureId)setResultPage(value);
      }).catch(e=>{if(!disposed)setError(errorText(e));}).finally(()=>{if(!disposed)setPagePending(false);});
    },150);
    return()=>{disposed=true;window.clearTimeout(timer);};
  },[captureId,page,protocol,query]);
  useEffect(()=>{
    setSelected(null);
    if(!captureId||packetNumber===null)return;
    let disposed=false;
    void invoke<CapturePacket>('capture_packet',{id:captureId,number:packetNumber}).then(value=>{if(!disposed&&value.number===packetNumber)setSelected(value);}).catch(e=>{if(!disposed)setError(errorText(e));});
    return()=>{disposed=true;};
  },[captureId,packetNumber]);
  useEffect(()=>{
    setStreamDetail(null);
    if(!captureId||selectedStream===null)return;
    let disposed=false;
    void invoke<TcpStream>('capture_stream',{id:captureId,number:selectedStream}).then(value=>{if(!disposed&&value.id===selectedStream)setStreamDetail(value);}).catch(e=>{if(!disposed)setError(errorText(e));});
    return()=>{disposed=true;};
  },[captureId,selectedStream]);
  const rows=resultPage?.rows??[];
  const pageCount=resultPage?.pageCount??1;
  const currentPage=resultPage?.page??0;
  const protocols=capture?.protocols??[];
  const stateLabel=(state:string)=>({
    decoded:tr('Заголовок разобран','Header decoded'),truncated:tr('Усечён','Truncated'),
    malformed:tr('Некорректный заголовок','Malformed header'),fragment:tr('Фрагмент IP','IP fragment'),
    unsupported:tr('Не разобран','Unsupported')
  } as Record<string,string>)[state]??state;
  return <section className="panel">
    <h3>{tr('Анализ сохранённого захвата','Offline capture analysis')}</h3>
    <p className="muted">{tr('Для PCAP/PCAPNG: до 50 000 пакетов, 200 000 записей и 1 МиБ на отдельную запись. При достижении лимита показывается только разобранная часть.','PCAP/PCAPNG: up to 50,000 packets, 200,000 records and 1 MiB per record. If the limit is reached, only the parsed portion is shown.')}</p>
    <p className="muted">{tr('Откройте локальный PCAP, PCAPNG или ETL Pktmon, на анализ которого у вас есть разрешение. Данные не отправляются в сеть и не сохраняются в журнале NetStudio.','Open a local PCAP, PCAPNG or Pktmon ETL that you are authorized to analyze. Data is not sent over the network or stored in the NetStudio log.')}</p>
    <div className="form-row">
      <label>{tr('Файл PCAP/PCAPNG (до 256 МиБ), ETL (до 8 МиБ)','PCAP/PCAPNG (up to 256 MiB), ETL (up to 8 MiB)')}<input ref={input} type="file" accept=".pcap,.pcapng,.cap,.etl" disabled={pending} onChange={e=>void chooseFile(e.target.files?.[0]??null)}/></label>
      <button className="primary" disabled={!ready||!file||pending||(isEtl&&!componentValid)} onClick={()=>void parse()}>{pending?tr('Обработка…','Processing…'):isEtl?tr('Преобразовать и открыть','Convert and open'):tr('Открыть захват','Open capture')}</button>
      <button disabled={pending||(!file&&!capture)} onClick={()=>void clear()}>{tr('Закрыть файл','Close file')}</button>
    </div>
    {isEtl&&<><div className="form-row"><label>{tr('Режим конвертации','Conversion mode')}<select value={etlMode} disabled={pending} onChange={e=>{setEtlMode(e.target.value as 'packets'|'drops');}}><option value="packets">{tr('Обычные пакеты (без потерь)','Regular packets (excluding drops)')}</option><option value="drops">{tr('Только отброшенные пакеты','Dropped packets only')}</option></select></label><label>{tr('ID компонента (необязательно)','Component ID (optional)')}<input value={component} maxLength={10} inputMode="numeric" disabled={pending} onChange={e=>{setComponent(e.target.value);}}/></label></div><p className="muted">{tr('ETL и результат ограничены 8 МиБ. Исходный файл не меняется. PCAPNG не сохраняет все метаданные Pktmon о потерях и прохождении сетевого стека. Временные копии удаляются после обработки при возможности.','ETL and output are limited to 8 MiB. Original file is unchanged. PCAPNG does not preserve all Pktmon drop and network-stack metadata. Temporary copies are removed after processing when possible.')}</p></>}
    {importPhase&&<div className="adapt-section" role="status">
      <strong>{importPhase==='reading'?tr('Потоковое чтение захвата','Streaming capture import'):tr('Финальная реконструкция TCP','Final TCP reconstruction')}</strong>
      <TaskProgress total={file?.size??null} value={importProgress?.received??0} tr={tr} label={tr("Прогресс чтения файла","Capture import progress")}/>
      <p>{tr('Получено','Received')}: {((importProgress?.received??0)/1048576).toFixed(1)} / {((file?.size??0)/1048576).toFixed(1)} {tr('МиБ','MiB')} · {tr('Разобрано','Parsed')}: {((importProgress?.parsed??0)/1048576).toFixed(1)} {tr('МиБ','MiB')} · {tr('Пакетов','Packets')}: {importProgress?.packets??0}</p>
      {importPhase==='reading'&&<button disabled={cancelImport.current} onClick={()=>{cancelImport.current=true;setImportNotice(tr('Остановка после текущего блока…','Stopping after current chunk…'));}}>{tr('Отменить импорт','Cancel import')}</button>}
    </div>}
    {importNotice&&<p className="muted" role="status">{importNotice}</p>}
    {cleanupWarning&&<p className="error" role="alert">{tr('Не удалось подтвердить удаление временных файлов capture-convert-* в каталоге данных NetStudio. Проверьте вручную.','Temporary capture-convert-* cleanup in NetStudio app data was not confirmed. Inspect manually.')}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
    {capture&&<>
      <p><strong>{capture.format}</strong> · {tr('Пакетов','Packets')}: {capture.packetCount} · {tr('Разобрано байт','Bytes parsed')}: {capture.parsedBytes} / {capture.fileBytes}</p>
      {capture.limited&&<p className="error" role="status">{tr('Достигнут лимит анализа. Остаток файла не проверен.','Analysis limit reached. Remaining file data was not validated.')}</p>}
      {capture.skippedPacketBlocks>0&&<p className="muted">{tr('Пропущено устаревших блоков пакетов','Obsolete packet blocks skipped')}: {capture.skippedPacketBlocks}</p>}
      <div className="form-row">
        <label>{tr('Протокол','Protocol')}<select value={protocol} onChange={e=>{setProtocol(e.target.value);setPage(0);setPacketNumber(null);setSelected(null);setResultPage(null);}}><option value="">{tr('Все','All')}</option>{protocols.map(p=><option key={p} value={p}>{p}</option>)}</select></label>
        <label>{tr('IP, порт, номер, протокол','IP, port, number, protocol')}<input value={query} maxLength={128} onChange={e=>{setQuery(e.target.value);setPage(0);setPacketNumber(null);setSelected(null);setResultPage(null);}}/></label>
      </div>
      <p className="muted">{tr('Найдено','Matching')}: {pagePending?'…':resultPage?.matching??'—'} / {capture.packetCount}. {tr('Время — секунды Unix UTC.','Time is Unix UTC seconds.')}</p>
      <CopyTextButton tr={tr} label={tr("Копировать страницу пакетов","Copy packet page")} text={rows.length?tableTsv(["№",tr("Время","Time"),tr("Источник","Source"),tr("Назначение","Destination"),tr("Протокол","Protocol"),tr("Байт","Bytes"),tr("Состояние","State")],rows.map(p=>[p.number,p.timestamp,(p.source??"—")+(p.sourcePort!=null?" · "+p.sourcePort:""),(p.destination??"—")+(p.destinationPort!=null?" · "+p.destinationPort:""),p.protocol,p.capturedLength+"/"+p.originalLength,stateLabel(p.decodeState)])):""}/><div className="table-scroll"><table><thead><tr><th>№</th><th>{tr('Время','Time')}</th><th>{tr('Источник','Source')}</th><th>{tr('Назначение','Destination')}</th><th>{tr('Протокол','Protocol')}</th><th>{tr('Байт','Bytes')}</th><th>{tr('Состояние','State')}</th></tr></thead>
        <tbody>{rows.map(p=><tr key={p.number} className={selected?.number===p.number?'file-selected':''}><td><button className="remote-file" onClick={()=>{if(packetNumber!==p.number){setSelected(null);setPacketNumber(p.number);}}}>{p.number}</button></td><td className="mono">{p.timestamp??'—'}</td><td className="mono">{p.source??'—'}{p.sourcePort!=null?' · '+p.sourcePort:''}</td><td className="mono">{p.destination??'—'}{p.destinationPort!=null?' · '+p.destinationPort:''}</td><td>{p.protocol}</td><td>{p.capturedLength}/{p.originalLength}</td><td>{stateLabel(p.decodeState)}</td></tr>)}</tbody>
      </table></div>
      <Pager page={currentPage} count={pageCount} onChange={setPage} tr={tr} busy={pagePending}/>
      {selected&&<div className="transfer-plan"><h3>{tr('Пакет','Packet')} №{selected.number} · {selected.protocol}</h3>
        <p>{tr('Секция / интерфейс','Section / interface')}: {selected.section} / {selected.interface} · LinkType: {selected.linkType} · {stateLabel(selected.decodeState)}</p>
        {selected.tcpFlags!==null&&<p>TCP flags: {tcpFlags(selected.tcpFlags)}</p>}
        {selected.streamId!=null&&<button onClick={()=>setSelectedStream(selected.streamId??null)}>{tr('Просмотреть TCP-поток','Follow TCP stream')} #{selected.streamId}</button>}
        <p className="muted">{tr('HEX / ASCII: первые','HEX / ASCII: first')} {selected.preview.length} / {selected.capturedLength} {tr('захваченных байт','captured bytes')}. {tr('Содержимое не выполняется.','Contents are not executed.')}</p>
        <CopyTextButton tr={tr} label={tr("Копировать HEX / ASCII","Copy HEX / ASCII")} text={hexRows(selected.preview)}/><pre style={{overflow:'auto',maxHeight:'24rem',whiteSpace:'pre'}}>{hexRows(selected.preview)}</pre>
        <button onClick={()=>{setPacketNumber(null);setSelected(null);}}>{tr('Закрыть пакет','Close packet')}</button>
      </div>}
      <TcpStreamPanel key={selectedStream??0} data={capture.tcpStreams} detail={streamDetail} selectedId={selectedStream} onSelect={setSelectedStream} tr={tr}/>
    </>}
  </section>;
}
