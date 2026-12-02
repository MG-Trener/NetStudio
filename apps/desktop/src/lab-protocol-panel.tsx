import {useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import type {TcpStream} from './capture-model';

type Field={number:number;value:string;limited:boolean};
type Segment={name:string;fields:Field[];limited:boolean};
type Event={protocol:'HL7'|'ASTM';kind:string;offset:number;length:number;state:string;messageType:string|null;controlId:string|null;ackCode:string|null;ackId:string|null;frameNumber:number|null;terminator:string|null;checksumExpected:string|null;checksumObserved:string|null;astmPayloadPreview:string|null;segments:Segment[];detailLimited:boolean};
type Analysis={events:Event[];limited:boolean;discontinuities:number};
type AckCandidate={direction:'a_to_b'|'b_to_a';ackOffset:number;ackId:string;ackCode:string|null;candidateOffsets:number[]};
type PairAnalysis={aToB:Analysis;bToA:Analysis;acknowledgements:AckCandidate[]};
type Props={stream:TcpStream;tr:(ru:string,en:string)=>string};
export function LabProtocolPanel({stream,tr}:Props){
  const running=useRef(false);
  const [pending,setPending]=useState(false);
  const [error,setError]=useState('');
  const [result,setResult]=useState<PairAnalysis|null>(null);
  const [direction,setDirection]=useState<'aToB'|'bToA'>('aToB');
  const [filter,setFilter]=useState<'all'|'HL7'|'ASTM'>('all');
  const [selected,setSelected]=useState<number|null>(null);
  async function analyze(){
    if(running.current)return;
    running.current=true;setPending(true);setError('');setResult(null);setSelected(null);
    try{
      const request={aToB:{limited:stream.aToB.limited,ranges:stream.aToB.ranges},bToA:{limited:stream.bToA.limited,ranges:stream.bToA.ranges}};
      setResult(await invoke<PairAnalysis>('capture_lab_analyze',{request}));
    }catch(e){setError(errorText(e));}
    finally{setPending(false);running.current=false;}
  }
  const view=result?.[direction];
  const events=view?.events.filter(e=>filter==='all'||e.protocol===filter)??[];
  const event=events.find(e=>e.offset===selected);
  const status=(value:string)=>({
    complete:tr('Кадр разобран','Frame parsed'),incomplete:tr('Неполный кадр','Incomplete frame'),
    invalid_header:tr('Некорректный заголовок','Invalid header'),invalid_segment:tr('Некорректный сегмент','Invalid segment'),
    missing_header_fields:tr('Не хватает полей MSH','Missing MSH fields'),invalid_trailer:tr('Некорректный конец кадра','Invalid trailer'),
    checksum_mismatch:tr('Контрольная сумма не совпадает','Checksum mismatch'),invalid_checksum:tr('Некорректный формат суммы','Invalid checksum'),
    invalid_frame_number:tr('Некорректный номер кадра','Invalid frame number'),control_candidate:tr('Возможный управляющий байт','Possible control byte')
  } as Record<string,string>)[value]??value;
  return <section className="panel">
    <h3>HL7 / ASTM Protocol Analyzer</h3>
    <p className="muted">{tr('Анализ только непрерывных наблюдаемых диапазонов выбранного TCP-потока. Возможные кадры и управляющие байты определяются эвристически; это не клиническая валидация.','Analyze only contiguous observed ranges of the selected TCP stream. Candidate frames and control bytes are detected heuristically; this is not clinical validation.')}</p>
    <button className="primary" disabled={pending} onClick={()=>void analyze()}>{pending?tr('Анализ…','Analyzing…'):tr('Распознать HL7 и ASTM','Detect HL7 and ASTM')}</button>
    {error&&<p className="error" role="alert">{error}</p>}
    {result&&view&&<>
      <div className="actions"><button className={direction==='aToB'?'primary':''} onClick={()=>{setDirection('aToB');setSelected(null);}}>A → B</button><button className={direction==='bToA'?'primary':''} onClick={()=>{setDirection('bToA');setSelected(null);}}>B → A</button><label>{tr('Протокол','Protocol')}<select value={filter} onChange={e=>{setFilter(e.target.value as typeof filter);setSelected(null);}}><option value="all">{tr('Все','All')}</option><option value="HL7">HL7</option><option value="ASTM">ASTM</option></select></label></div>
      <p className="mono">{direction==='aToB'?stream.endpointA:stream.endpointB} → {direction==='aToB'?stream.endpointB:stream.endpointA}</p>
      <p>{tr('Найдено событий','Events found')}: {events.length} / {view.events.length} · {tr('Разрывы','Discontinuities')}: {view.discontinuities}</p>
      {(view.limited||stream.ambiguous||!stream[direction].synSeen)&&<p className="error">{tr('Диалог может быть неполным или иметь неоднозначные границы; выводы ограничены доступными байтами.','Conversation may be incomplete or ambiguous; conclusions are limited to available bytes.')}</p>}
      <div className="table-scroll"><table><thead><tr><th>{tr('Смещение','Offset')}</th><th>{tr('Протокол','Protocol')}</th><th>{tr('Тип','Type')}</th><th>{tr('Состояние','State')}</th><th>{tr('Байт','Bytes')}</th></tr></thead><tbody>{events.map(e=><tr key={e.offset}><td><button onClick={()=>setSelected(e.offset)}>{e.offset}</button></td><td>{e.protocol}</td><td>{e.messageType??e.kind}{e.frameNumber!=null?' #'+e.frameNumber:''}</td><td>{status(e.state)}</td><td>{e.length}</td></tr>)}</tbody></table></div>
      {!events.length&&<p className="muted">{tr('Кандидаты кадров не обнаружены. Это не исключает другой формат или неполный захват.','No candidate frames found. Other formats or incomplete captures are still possible.')}</p>}
      {event&&<div className="transfer-plan"><h4>{event.protocol} · {event.messageType??event.kind} · {event.offset}</h4>
        <p>{status(event.state)}</p>
        {event.controlId!=null&&<p>MSH-10: {event.controlId}</p>}
        {event.ackId!=null&&<p>MSA-1: {event.ackCode??'—'} · MSA-2: {event.ackId}</p>}
        {event.frameNumber!=null&&<p>{tr('Номер кадра','Frame number')}: {event.frameNumber} · {event.terminator??'—'}</p>}
        {event.checksumExpected!=null&&<p>{tr('Расчётная сумма','Calculated checksum')}: {event.checksumExpected} · {tr('Полученная','Observed')}: {event.checksumObserved??'—'}</p>}
        {event.astmPayloadPreview!=null&&<><p className="muted">{tr('Фрагмент содержимого кадра (без склейки записей)','Frame payload preview (records not joined)')}</p><pre style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere'}}>{event.astmPayloadPreview}</pre></>}
        {event.detailLimited&&<p className="error">{tr('Подробности ограничены по числу сегментов, полей или длине поля.','Details limited by segment count, field count or field length.')}</p>}
        {event.segments.map((s,i)=><details key={i}><summary>{s.name} · #{i+1}{s.limited?' · '+tr('сокращено','limited'):''}</summary><div className="table-scroll"><table><thead><tr><th>{tr('Поле','Field')}</th><th>{tr('Значение','Value')}</th></tr></thead><tbody>{s.fields.map(f=><tr key={f.number}><td>{s.name}-{f.number}</td><td style={{whiteSpace:'pre-wrap',overflowWrap:'anywhere'}}>{f.value}{f.limited?' …':''}</td></tr>)}</tbody></table></div></details>)}
        <button onClick={()=>setSelected(null)}>{tr('Закрыть подробности','Close details')}</button>
      </div>}
      <h4>{tr('Кандидаты подтверждений HL7','HL7 acknowledgement candidates')}</h4>
      <p className="muted">{tr('Сопоставление MSA-2 с MSH-10 противоположного направления. Совпадение ID не доказывает порядок или успешную доставку.','Compare MSA-2 against MSH-10 in the opposite direction. Matching IDs do not prove ordering or delivery.')}</p>
      {result.acknowledgements.map((a,i)=><p key={i}>{a.direction==='a_to_b'?'A → B':'B → A'} · @{a.ackOffset} · {a.ackCode??'—'} · {a.ackId} · {a.candidateOffsets.length===1?tr('Один кандидат','One candidate'):a.candidateOffsets.length>1?tr('Неоднозначно','Ambiguous'):tr('Нет кандидата','No candidate')}{a.candidateOffsets.length?' · '+a.candidateOffsets.join(', '):''}</p>)}
    </>}
  </section>;
}
