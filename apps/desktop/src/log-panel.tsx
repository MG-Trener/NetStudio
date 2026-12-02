import {useState,useEffect} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
type Status={enabled:boolean;path:string;build:string;failed:boolean};
export function LogPanel({ready,tr}:{ready:boolean;tr:(ru:string,en:string)=>string}){
 const [status,setStatus]=useState<Status|null>(null),[report,setReport]=useState(''),[error,setError]=useState(''),[confirm,setConfirm]=useState(false),[busy,setBusy]=useState(false);
 async function refresh(){setStatus(await invoke<Status>('diagnostic_status'));}
 useEffect(()=>{if(ready)invoke<Status>('diagnostic_status').then(setStatus).catch(e=>setError(errorText(e)));},[ready]);
 async function run(fn:()=>Promise<void>){setBusy(true);setError('');try{await fn();}catch(e){setError(errorText(e));}finally{setBusy(false);}}
 function download(){const url=URL.createObjectURL(new Blob([report],{type:'application/x-ndjson'}));const a=document.createElement('a');a.href=url;a.download='NetStudio-diagnostics.jsonl';a.click();window.setTimeout(()=>URL.revokeObjectURL(url),1000);}
 return <section className="panel adapt-panel"><h2>{tr('Диагностический отчёт','Diagnostic report')}</h2><p>{tr('В тестовой сборке журнал включён при запуске. Только названия IPC, состояния, время, версия и категории ошибок. Без аргументов, ответов, паролей, IP, путей и медицинских данных.','Preview logging starts enabled. Only IPC names, states, timing, version and error categories. No arguments, responses, passwords, IPs, paths or medical data.')}</p>
 {status&&<><p>Build: <code>{status.build}</code></p><p className="mono">{status.path}</p>{status.failed&&<p className="error">{tr('Запись журнала могла завершиться ошибкой.','Log writes may have failed.')}</p>}<label className="check"><input type="checkbox" checked={status.enabled} disabled={busy} onChange={e=>{const enabled=e.target.checked;void run(async()=>{await invoke('diagnostic_enable',{enabled});await refresh();});}}/>{tr('Логирование в текущем сеансе','Logging in this session')}</label></>}
 <div className="actions"><button disabled={!ready||busy} onClick={()=>void run(async()=>{setReport(await invoke<string>('diagnostic_report'));await refresh();})}>{tr('Сформировать отчёт','Generate report')}</button><button disabled={!report} onClick={download}>{tr('Скачать JSONL','Download JSONL')}</button><button disabled={!report} onClick={()=>void run(async()=>{await navigator.clipboard.writeText(report);})}>{tr('Копировать','Copy')}</button></div>
 <label className="check"><input type="checkbox" checked={confirm} onChange={e=>setConfirm(e.target.checked)}/>{tr('Подтверждаю очистку журналов','Confirm clearing logs')}</label><button disabled={!confirm||busy} onClick={()=>void run(async()=>{await invoke('diagnostic_clear');setReport('');setConfirm(false);await refresh();})}>{tr('Очистить','Clear')}</button>
 {report&&<textarea readOnly rows={15} value={report} aria-label="JSONL report"/>}{error&&<p className="error" role="alert">{error}</p>}<p className="muted">{tr('Если экспорт не работает, приложите netstudio-diagnostics*.jsonl из указанного каталога.','If export fails, attach netstudio-diagnostics*.jsonl from the shown folder.')}</p></section>;
}
