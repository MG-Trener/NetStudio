import {CopyTextButton,Pager} from './ui-common';
import {useState} from 'react';
import {LabProtocolPanel} from './lab-protocol-panel';
import {hexRows,streamText,type CaptureSummary,type TcpStream} from './capture-model';
type Props={data:CaptureSummary['tcpStreams'];detail:TcpStream|null;selectedId:number|null;onSelect:(id:number|null)=>void;tr:(ru:string,en:string)=>string};
const PAGE=256;
export function TcpStreamPanel({data,detail,selectedId,onSelect,tr}:Props){
  const [direction,setDirection]=useState<'aToB'|'bToA'>('aToB');
  const [format,setFormat]=useState<'text'|'hex'>('text');
  const [rangeIndex,setRangeIndex]=useState(0);
  const [page,setPage]=useState(0);
  const stream=detail?.id===selectedId?detail:null;
  const view=stream?.[direction];
  const index=Math.min(rangeIndex,Math.max(0,(view?.ranges.length??0)-1));
  const range=view?.ranges[index];
  const pages=Math.max(1,Math.ceil((range?.bytes.length??0)/PAGE));
  const current=Math.min(page,pages-1);
  const bytes=range?.bytes.slice(current*PAGE,(current+1)*PAGE)??[];
  const choose=(id:number|null)=>{onSelect(id);setDirection('aToB');setRangeIndex(0);setPage(0);};
  const selectDirection=(value:'aToB'|'bToA')=>{setDirection(value);setRangeIndex(0);setPage(0);};
  const kind=(value:string)=>value==='data'?tr('Данные','Data'):value==='gap'?tr('Пропуск','Gap'):tr('Конфликт','Conflict');
  return <section className="panel">
    <h3>TCP Stream Analyzer</h3>
    <p className="muted">{tr('Восстановление по порядковым номерам TCP отдельно для каждого направления и интерфейса. Не является гарантированно полным диалогом. A и B — условные стороны, не клиент и сервер.','Sequence-based reconstruction per direction and interface. Not a guaranteed complete conversation. A and B are labels, not client and server.')}</p>
    <p>{tr('Потоков','Streams')}: {data.streams.length} · {tr('Пропущено TCP-пакетов','Skipped TCP packets')}: {data.skippedTcpPackets}</p>
    {data.limited&&<p className="error" role="status">{tr('Реконструкция неполная. Ограничения: до 128 потоков, 32 КиБ на направление, 256 КиБ суммарного диапазона. При потоковом импорте TCP реконструируется только из первых 2000 пакетов и не более 8 МиБ исходных TCP-данных.','Reconstruction incomplete. Limits: 128 streams, 32 KiB per direction, 256 KiB total span. Streaming import reconstructs TCP only from the first 2,000 packets and up to 8 MiB of source TCP data.')}</p>}
    <label>{tr('Соединение','Connection')}<select value={selectedId??''} onChange={e=>choose(e.target.value?Number(e.target.value):null)}><option value="">{tr('Выберите поток','Select stream')}</option>{data.streams.map(s=><option key={s.id} value={s.id}>#{s.id} · {s.endpointA} ↔ {s.endpointB} · {s.section}/{s.interface}</option>)}</select></label>
    {selectedId!==null&&!stream&&<p className="muted">{tr('Данные потока ещё не получены.','Stream data not loaded yet.')}</p>}
    {stream&&view&&<>
      <div className="actions">
        <button className={direction==='aToB'?'primary':''} onClick={()=>selectDirection('aToB')}>A → B</button>
        <button className={direction==='bToA'?'primary':''} onClick={()=>selectDirection('bToA')}>B → A</button>
      </div>
      <p className="mono">{direction==='aToB'?stream.endpointA:stream.endpointB} → {direction==='aToB'?stream.endpointB:stream.endpointA}</p>
      <p>{tr('Пакетов','Packets')}: {view.packets} · {tr('Достоверно наблюдаемых байт без конфликта','Non-conflicting observed bytes')}: {view.observedBytes} · {tr('Совпадающих повторных байт','Matching repeated bytes')}: {view.duplicateBytes}</p>
      <p>{tr('Пропущено байт','Missing bytes')}: {view.gapBytes} · {tr('Конфликтов байт','Conflicting bytes')}: {view.conflictBytes} · SYN: {view.synSeen?tr('есть','seen'):tr('не виден','not seen')} · FIN: {stream.finBoth?tr('обе стороны','both sides'):tr('неполное завершение','incomplete closure')} · RST: {stream.resetSeen?tr('есть','seen'):tr('не виден','not seen')}</p>
      {(!view.synSeen||view.limited||stream.ambiguous)&&<p className="error">{tr('Начало, границы соединения или полный диапазон не подтверждены.','Beginning, connection boundaries or full span are not confirmed.')}</p>}
      <p className="muted">{tr('Повторы не обязательно означают ретрансляцию: захват может содержать дубликаты. Пропуски не доказывают потерю в сети.','Repeated bytes do not necessarily mean retransmission; the capture may contain duplicates. Gaps do not prove network loss.')}</p>
      {view.ranges.length>0?<><label>{tr('Диапазон данных','Data range')}<select value={index} onChange={e=>{setRangeIndex(Number(e.target.value));setPage(0);}}>{view.ranges.map((r,i)=><option key={i} value={i}>{kind(r.kind)} · {r.offset} – {r.offset+r.length-1} ({r.length})</option>)}</select></label>
      {range?.kind==='data'?<>
        <div className="actions"><button className={format==='text'?'primary':''} onClick={()=>setFormat('text')}>{tr('Текст / управляющие байты','Text / control bytes')}</button><button className={format==='hex'?'primary':''} onClick={()=>setFormat('hex')}>HEX</button></div>
        <p className="muted">{tr('Смещение в направлении','Direction offset')}: {range.offset+current*PAGE} · {tr('Байт на странице','Page bytes')}: {bytes.length}</p>
        <CopyTextButton tr={tr} label={tr("Копировать показанный фрагмент","Copy displayed fragment")} text={format==='hex'?hexRows(bytes):streamText(bytes)}/><pre style={{whiteSpace:format==='hex'?'pre':'pre-wrap',overflowWrap:'anywhere',overflow:'auto',maxHeight:'24rem'}}>{format==='hex'?hexRows(bytes):streamText(bytes)}</pre>
        <Pager page={current} count={pages} onChange={setPage} tr={tr}/>
      </>:<p className="error">{tr('Данные отсутствуют или противоречат друг другу. Диапазон не заполнен искусственными байтами.','Data is missing or conflicting. No artificial bytes are inserted.')}</p>}
      </>:<p className="muted">{tr('Нет доступных данных этого направления.','No available data in this direction.')}</p>}
      <LabProtocolPanel key={stream.id} stream={stream} tr={tr}/>
    </>}
  </section>;
}
