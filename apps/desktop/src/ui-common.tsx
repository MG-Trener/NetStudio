import {useState,useRef,useEffect} from 'react';
import {sortedRows,tableTsv,type Cell,type Sort} from './result-table-model';
type Tr=(ru:string,en:string)=>string;

export function CopyTextButton({text,tr,label,disabled=false}:{text:string;tr:Tr;label?:string;disabled?:boolean}){
  const [status,setStatus]=useState<'idle'|'working'|'done'|'error'>('idle');
  const sequence=useRef(0);
  useEffect(()=>{sequence.current++;setStatus('idle');return()=>{sequence.current++;};},[text]);
  async function copy(){
    if(!text||status==='working'||disabled)return;
    const id=++sequence.current;setStatus('working');
    try{await navigator.clipboard.writeText(text);if(id===sequence.current)setStatus('done');}
    catch{if(id===sequence.current)setStatus('error');}
  }
  return <span className="copy-control"><button type="button" disabled={disabled||!text||status==='working'} title={tr('Копировать только показанные данные в локальный буфер обмена','Copy displayed data to local clipboard')} onClick={()=>void copy()}>{label??tr('Копировать','Copy')}</button><span role="status" className={status==='error'?'copy-failure':'muted'}>{status==='done'?tr('Скопировано','Copied'):status==='error'?tr('Буфер обмена недоступен','Clipboard unavailable'):''}</span></span>;
}
export function Pager({page,count,onChange,tr,busy=false}:{page:number;count:number;onChange:(n:number)=>void;tr:Tr;busy?:boolean}){
  return <nav className="result-pager" aria-label={tr('Страницы результатов','Result pages')}>
    <button type="button" title={tr('Первая страница','First page')} aria-label={tr('Первая страница','First page')} disabled={busy||page<=0} onClick={()=>onChange(0)}>«</button>
    <button type="button" title={tr('Предыдущая страница','Previous page')} aria-label={tr('Предыдущая страница','Previous page')} disabled={busy||page<=0} onClick={()=>onChange(page-1)}>‹</button>
    <span aria-live="polite">{page+1} / {Math.max(1,count)}</span>
    <button type="button" title={tr('Следующая страница','Next page')} aria-label={tr('Следующая страница','Next page')} disabled={busy||page+1>=count} onClick={()=>onChange(page+1)}>›</button>
    <button type="button" title={tr('Последняя страница','Last page')} aria-label={tr('Последняя страница','Last page')} disabled={busy||page+1>=count} onClick={()=>onChange(count-1)}>»</button>
  </nav>;
}
export function TaskProgress({value,total,tr,label}:{value:number;total:number|null;tr:Tr;label:string}){
  const maximum=total!==null&&Number.isFinite(total)&&total>0?total:null;
  const done=Number.isFinite(value)?Math.max(0,value):0;
  return <div className="task-progress"><progress aria-label={label} max={maximum??1} value={maximum===null?undefined:Math.min(done,maximum)}/><span className="muted">{maximum===null?tr('Объём неизвестен','Total unknown'):Math.floor(Math.min(done,maximum)*100/maximum)+'%'}</span></div>;
}
export function ResultTable({headers,rows,tr,label,scope='page',sortable=true,cellClass}:{headers:readonly string[];rows:readonly (readonly Cell[])[];tr:Tr;label:string;scope?:'page'|'all';sortable?:boolean;cellClass?:(row:number,column:number)=>string|undefined}){
  const [sort,setSort]=useState<Sort|null>(null);
  const [menu,setMenu]=useState<{x:number;y:number;cell:string;rowText:string}|null>(null);
  const menuRef=useRef<HTMLDivElement>(null);
  useEffect(()=>{
    if(!menu)return;
    const dismiss=(event:PointerEvent)=>{if(!menuRef.current?.contains(event.target as Node))setMenu(null);};
    const escape=(event:KeyboardEvent)=>{if(event.key==='Escape')setMenu(null);};
    window.addEventListener('pointerdown',dismiss);window.addEventListener('keydown',escape);
    return()=>{window.removeEventListener('pointerdown',dismiss);window.removeEventListener('keydown',escape);};
  },[menu]);
  const displayed=sortedRows(rows,sort);
  function toggle(column:number){
    setMenu(null);setSort(old=>old?.column!==column?{column,direction:'asc'}:old.direction==='asc'?{column,direction:'desc'}:null);
  }
  return <div className="result-table">
    <div className="result-tools"><CopyTextButton text={rows.length?tableTsv(headers,displayed.map(r=>r.cells)):''} tr={tr} label={scope==='page'?tr('Копировать страницу','Copy page'):tr('Копировать таблицу','Copy table')}/>{sortable&&<span className="muted">{scope==='page'?tr('Сортировка текущей страницы','Sort current page'):tr('Сортировка таблицы','Sort table')}</span>}</div>
    <div className="table-scroll"><table aria-label={label}><thead><tr>{headers.map((h,i)=><th key={i} aria-sort={sort?.column===i?(sort.direction==='asc'?'ascending':'descending'):'none'}>{sortable?<button type="button" className="sort-heading" title={tr('Сортировать по столбцу','Sort by column')+': '+h} onClick={()=>toggle(i)}>{h}{sort?.column===i?(sort.direction==='asc'?' ↑':' ↓'):''}</button>:h}</th>)}</tr></thead>
    <tbody>{displayed.map(({cells,index})=><tr key={index}>{cells.map((cell,i)=><td key={i} className={cellClass?.(index,i)} onContextMenu={e=>{if(window.getSelection()?.toString())return;e.preventDefault();setMenu({x:Math.max(0,Math.min(e.clientX,window.innerWidth-240)),y:Math.max(0,Math.min(e.clientY,window.innerHeight-150)),cell:String(cell??''),rowText:tableTsv(headers,[cells])});}}>{cell===null||cell===''?'—':cell}</td>)}</tr>)}</tbody></table>
    {!rows.length&&<p className="muted">{tr('Нет строк','No rows')}</p>}</div>
    {menu&&<div ref={menuRef} className="result-context-menu" style={{left:menu.x,top:menu.y}} role="group" aria-label={tr('Копирование результата','Copy result')}><CopyTextButton key={'cell:'+menu.cell} tr={tr} text={menu.cell} label={tr('Копировать ячейку','Copy cell')}/><CopyTextButton key={'row:'+menu.rowText} tr={tr} text={menu.rowText} label={tr('Копировать строку с заголовками','Copy row with headers')}/><button type="button" onClick={()=>setMenu(null)}>{tr('Закрыть','Close')}</button></div>}
  </div>;
}

// Common task feedback. Only a backend snapshot can establish completion.
export function TaskNotice({tr,pending=false,stopping=false,recovering=false,state}:{tr:Tr;pending?:boolean;stopping?:boolean;recovering?:boolean;state?:string}){
  const busy=pending||stopping||recovering||['running','cancelling','saving'].includes(state??'');
  const text=recovering?tr('Состояние уточняется. Показанные данные могут быть предыдущим снимком.','Reconciling state. Displayed data may be a previous snapshot.'):
    stopping||state==='cancelling'?tr('Запрошена остановка. Ожидаем подтверждения.','Stop requested. Awaiting confirmation.'):
    pending?tr('Запрос обрабатывается.','Processing request.'):
    state==='running'?tr('Задание выполняется.','Task is running.'):
    state==='saving'?tr('Сохранение результата.','Saving result.'):
    state==='completed'?tr('Задание завершено. См. результаты.','Task finished. See results.'):
    state==='cancelled'?tr('Задание отменено. Результаты могут быть неполными.','Task cancelled. Results may be partial.'):
    state==='failed'||state==='interrupted'?tr('Задание не завершено успешно.','Task did not finish successfully.'):
    state?tr('Состояние:','State:')+' '+state:tr('Готово к запуску после заполнения параметров.','Ready to start after entering parameters.');
  const tone=recovering||state==='failed'||state==='interrupted'||state==='cancelled'?'warning':busy?'busy':'neutral';
  return <div className="ui-status task-notice" role="status" data-tone={tone}>{busy&&<progress aria-label={tr('Обработка задания','Task processing')}/>}<span>{text}</span></div>;
}
