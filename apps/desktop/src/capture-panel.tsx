import {useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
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
  const [capture,setCapture]=useState<Capture|null>(null);
  const [selected,setSelected]=useState<CapturePacket|null>(null);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [protocol,setProtocol]=useState('');
  const [query,setQuery]=useState('');
  const [page,setPage]=useState(0);
  function clear(){
    setCapture(null);setSelected(null);setError('');setFile(null);
    setProtocol('');setQuery('');setPage(0);
    if(input.current)input.current.value='';
  }
  async function parse(){
    if(!ready||!file||running.current)return;
    if(file.size>MAX_BYTES){setError(tr('Файл больше 8 МиБ.','File exceeds 8 MiB.'));return;}
    running.current=true;setPending(true);setError('');setCapture(null);setSelected(null);setPage(0);setQuery('');setProtocol('');
    try{const data=await readFile(file);setCapture(await invoke<Capture>('capture_parse',{data}));}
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
    <p className="muted">{tr('Откройте локальный PCAP или PCAPNG, на анализ которого у вас есть разрешение. Данные не отправляются в сеть и не сохраняются в журнале NetStudio.','Open a local PCAP or PCAPNG that you are authorized to analyze. Data is not sent over the network or stored in the NetStudio log.')}</p>
    <div className="form-row">
      <label>{tr('Файл захвата (до 8 МиБ)','Capture file (up to 8 MiB)')}<input ref={input} type="file" accept=".pcap,.pcapng,.cap" disabled={pending} onChange={e=>{setFile(e.target.files?.[0]??null);setCapture(null);setSelected(null);setError('');setPage(0);setQuery('');setProtocol('');}}/></label>
      <button className="primary" disabled={!ready||!file||pending} onClick={()=>void parse()}>{pending?tr('Чтение…','Reading…'):tr('Открыть захват','Open capture')}</button>
      <button disabled={pending||(!file&&!capture)} onClick={clear}>{tr('Закрыть файл','Close file')}</button>
    </div>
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
        <p className="muted">{tr('HEX / ASCII: первые','HEX / ASCII: first')} {selected.preview.length} / {selected.capturedLength} {tr('захваченных байт','captured bytes')}. {tr('Содержимое не выполняется.','Contents are not executed.')}</p>
        <pre style={{overflow:'auto',maxHeight:'24rem',whiteSpace:'pre'}}>{hexRows(selected.preview)}</pre>
        <button onClick={()=>setSelected(null)}>{tr('Закрыть пакет','Close packet')}</button>
      </div>}
    </>}
  </section>;
}
