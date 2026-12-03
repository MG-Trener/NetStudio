import {useEffect,useRef,useState} from 'react';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {changedLines,nextMatch,replaceLiteral,detectLanguage,linePosition,EDITOR_LANGUAGES,type EditorLanguage} from './editor-model';
import {CodeEditor} from './code-editor';
import {EditorView} from '@codemirror/view';
type Document={path:string;text:string;version:string;newline:string;bom:boolean;permissions:string};
type Reply={state:'saved'|'failed'|'uncertain';document:Document|null;backup:string|null;temporary:string|null;message:string|null};
type Props={connectionId:string;requestedPath:string;busy:boolean;onBusy:(v:boolean)=>void;onDirty:(v:boolean)=>void;tr:(ru:string,en:string)=>string};
const LIMIT=512*1024;
export function RemoteEditor({connectionId,requestedPath,busy,onBusy,onDirty,tr}:Props){
  const [path,setPath]=useState(requestedPath);
  const [doc,setDoc]=useState<Document|null>(null);
  const [draft,setDraft]=useState('');
  const [query,setQuery]=useState('');
  const [replacement,setReplacement]=useState('');
  const [showDiff,setShowDiff]=useState(false);
  const [discard,setDiscard]=useState(false);
  const [saveMode,setSaveMode]=useState<'replace'|'copy'>('copy');
  const [destination,setDestination]=useState('');
  const [confirm,setConfirm]=useState(false);
  const [metadataAccepted,setMetadataAccepted]=useState(false);
  const [pending,setPending]=useState(false);
  const [reply,setReply]=useState<Reply|null>(null);
  const [error,setError]=useState('');
  const [uncertain,setUncertain]=useState(false);
  const view=useRef<EditorView|null>(null);
  const [editorGeneration,setEditorGeneration]=useState(0);
  const [language,setLanguage]=useState<EditorLanguage>('text');
  const [goto,setGoto]=useState('1');
  const [position,setPosition]=useState({line:1,column:1});
  const gate=useRef(false);
  const dirty=doc!==null&&draft!==doc.text;
  const draftBytes=new TextEncoder().encode(draft).length;
  const locked=busy||pending;
  const diff=showDiff&&doc?changedLines(doc.text,draft):null;
  const lineCount=draft.split('\n').length;
  useEffect(()=>{if(requestedPath)setPath(requestedPath);},[requestedPath]);
  useEffect(()=>{onDirty(dirty);},[dirty,onDirty]);
  function changed(value:string){setDraft(value);setConfirm(false);setDiscard(false);}
  function install(value:Document){
    setDoc(value);setDraft(value.text);setPath(value.path);setDestination(value.path+'.edited');
    setConfirm(false);setMetadataAccepted(false);setDiscard(false);setUncertain(false);
    setShowDiff(false);setLanguage(detectLanguage(value.path,value.text));setGoto('1');setEditorGeneration(v=>v+1);
  }
  async function run(action:()=>Promise<void>){
    if(gate.current||locked)return;
    gate.current=true;setPending(true);onBusy(true);setError('');
    try{await action();}catch(e){setError(errorText(e));}finally{gate.current=false;setPending(false);onBusy(false);}
  }
  async function open(){
    if(dirty&&!discard)return;
    await run(async()=>{
      const value=await invoke<Document>('sftp_editor_open',{connectionId,path:path.trim()});
      install(value);setReply(null);
    });
  }
  async function save(){
    if(!doc||!confirm||uncertain)return;
    await run(async()=>{
      const value=await invoke<Reply>('sftp_editor_save',{request:{connectionId,path:doc.path,version:doc.version,text:draft,
        destination:saveMode==='copy'?destination.trim():null,confirmed:confirm,metadataWarningAccepted:metadataAccepted}});
      setReply(value);setConfirm(false);
      if(value.state==='saved'&&value.document)install(value.document);
      else if(value.state==='uncertain')setUncertain(true);
    });
  }
  function select(from:number,to=from){
    const editor=view.current;
    if(!editor)return;
    editor.dispatch({selection:{anchor:from,head:to},effects:EditorView.scrollIntoView(from,{y:'center'})});
    editor.focus();
  }
  function findNext(){
    const editor=view.current;
    if(!editor||!query||locked)return;
    const found=nextMatch(editor.state.doc.toString(),query,editor.state.selection.main.to);
    if(found<0){setError(tr('Совпадений нет.','No matches.'));return;}
    setError('');select(found,found+query.length);
  }
  function replaceSelection(){
    const editor=view.current;
    if(!editor||!query||locked)return;
    const {from,to}=editor.state.selection.main;
    if(editor.state.sliceDoc(from,to)!==query){findNext();return;}
    editor.dispatch({changes:{from,to,insert:replacement},selection:{anchor:from+replacement.length},scrollIntoView:true});
    editor.focus();
  }
  function replaceAll(){
    const editor=view.current;
    if(!editor||!query||locked)return;
    const text=editor.state.doc.toString();
    const next=replaceLiteral(text,query,replacement);
    if(next!==text)editor.dispatch({changes:{from:0,to:text.length,insert:next}});
  }
  function goToLine(){
    const editor=view.current;
    if(!editor||locked)return;
    const offset=linePosition(editor.state.doc.toString(),Number(goto));
    if(offset===null){setError(tr('Укажите существующий номер строки.','Enter an existing line number.'));return;}
    setError('');select(offset);
  }
  const languageNames:Record<EditorLanguage,string>={text:tr('Обычный текст','Plain text'),sql:'SQL (PostgreSQL)',json:'JSON',xml:'XML',yaml:'YAML',shell:'Bash / Shell',ini:'INI / Config / systemd',hl7:'HL7 v2'};
  return <section className="editor-panel">
    <p className="muted">{tr('Редактор UTF-8, до 512 КиБ. LF/CRLF/CR и BOM сохраняются. Смешанные окончания строк и бинарные файлы не редактируются.','UTF-8 editor, up to 512 KiB. LF/CRLF/CR and BOM are preserved. Mixed line endings and binary files are not editable.')}</p>
    <form className="file-location" onSubmit={e=>{e.preventDefault();void open();}}>
      <label>{tr('Удалённый файл','Remote file')}</label><input value={path} maxLength={4096} disabled={locked} onChange={e=>{setPath(e.target.value);setDiscard(false);}} placeholder="/tmp/example.conf" required/>
      <button className="primary" disabled={locked||!path.trim()||(dirty&&!discard)}>{tr('Открыть / перечитать','Open / reload')}</button>
    </form>
    {dirty&&<label className="check"><input type="checkbox" checked={discard} disabled={locked} onChange={e=>setDiscard(e.target.checked)}/>{tr('Разрешить отбросить черновик при открытии другого файла или перечитывании.','Allow discarding draft when opening or reloading a file.')}</label>}
    {doc&&<>
      <div className="job-line"><strong className="mono">{doc.path}</strong><span>{dirty?tr('Есть несохранённые изменения','Unsaved changes'):tr('Без изменений','Unchanged')} · {doc.newline}{doc.bom?' · BOM':''} · {doc.permissions} · {draftBytes} B</span></div>
      <div className="editor-search"><input aria-label={tr('Найти','Find')} value={query} onChange={e=>setQuery(e.target.value)} placeholder={tr('Найти текст','Find text')}/><button disabled={!query||locked} onClick={findNext}>{tr('Далее','Next')}</button><input aria-label={tr('Заменить на','Replace with')} value={replacement} onChange={e=>setReplacement(e.target.value)} placeholder={tr('Заменить на','Replace with')}/><button disabled={!query||locked} onClick={replaceSelection}>{tr('Заменить','Replace')}</button><button disabled={!query||locked} onClick={replaceAll}>{tr('Заменить все','Replace all')}</button></div>
      <div className="editor-tools"><label>{tr('Синтаксис','Syntax')} <select value={language} disabled={locked} onChange={e=>setLanguage(e.target.value as EditorLanguage)}>{EDITOR_LANGUAGES.map(value=><option key={value} value={value}>{languageNames[value]}</option>)}</select></label><form onSubmit={e=>{e.preventDefault();goToLine();}}><label>{tr('Строка','Line')} <input type="number" min={1} max={lineCount} value={goto} disabled={locked} onChange={e=>setGoto(e.target.value)} required/></label><button disabled={locked}>{tr('Перейти','Go to')}</button></form><span className="muted" role="status">{tr('Стр.','Ln')} {position.line} · {tr('Столб.','Col')} {position.column} · {lineCount} {tr('строк','lines')}</span></div>
      <CodeEditor key={editorGeneration} viewRef={view} text={draft} language={language} locked={locked} label={tr('Текст файла','File text')} onChange={changed} onPosition={(line,column)=>setPosition({line,column})}/>
      {draftBytes>LIMIT&&<p className="error">{tr('Превышен лимит редактора.','Editor size limit exceeded.')}</p>}
      <div className="actions"><button onClick={()=>setShowDiff(v=>!v)}>{tr('Сравнить с оригиналом','Compare with original')}</button><button disabled={!dirty||locked} onClick={()=>{if(discard){changed(doc.text);setDiscard(false);setEditorGeneration(v=>v+1);}else setError(tr('Сначала подтвердите отбрасывание черновика.','Confirm draft discard first.'));}}>{tr('Отменить изменения','Discard changes')}</button></div>
      {diff&&<div className="editor-diff"><p className="muted">{tr('Изменённый блок начиная со строки','Changed block starting at line')} {diff.start} · −{diff.removed.length} / +{diff.added.length}</p><pre className="diff-removed">{diff.removed.slice(0,100).map(s=>'- '+s).join('\n').slice(0,24000)}</pre><pre className="diff-added">{diff.added.slice(0,100).map(s=>'+ '+s).join('\n').slice(0,24000)}</pre><small>{tr('Показаны первые 100 строк каждого блока, до 24 000 символов.','First 100 lines per block, up to 24,000 characters.')}</small></div>}
      <div className="transfer-plan">
        <label>{tr('Способ сохранения','Save mode')}<select value={saveMode} disabled={locked} onChange={e=>{setSaveMode(e.target.value as 'replace'|'copy');setConfirm(false);setMetadataAccepted(false);}}><option value="copy">{tr('Сохранить как новый файл','Save As new file')}</option><option value="replace">{tr('Заменить оригинал с резервной копией','Replace original with backup')}</option></select></label>
        {saveMode==='copy'?<label>{tr('Новый путь','New path')}<input value={destination} maxLength={4096} disabled={locked} onChange={e=>{setDestination(e.target.value);setConfirm(false);}}/></label>:<>
          <p className="error">{tr('Замена может изменить inode, ACL, расширенные атрибуты и связи жёстких ссылок. Сохранение обычных прав и владельца проверяется; атомарность и отсутствие гонки не гарантируются. Не используйте для критичных конфигов до проверки.','Replacement may change inode, ACLs, extended attributes and hard-link relationships. Basic permissions and ownership are checked; atomicity and race-free behavior are not guaranteed. Do not use for critical configs before validation.')}</p>
          <label className="check"><input type="checkbox" checked={metadataAccepted} disabled={locked} onChange={e=>{setMetadataAccepted(e.target.checked);setConfirm(false);}}/>{tr('Понимаю ограничения замены и метаданных.','I understand replacement and metadata limitations.')}</label></>}
        <label className="check"><input type="checkbox" checked={confirm} disabled={locked} onChange={e=>setConfirm(e.target.checked)}/>{tr('Подтверждаю запись на удалённом сервере.','Confirm writing to the remote server.')}</label>
        <button className="primary" disabled={locked||!confirm||uncertain||draftBytes>LIMIT||(saveMode==='replace'&&(!dirty||!metadataAccepted))||(saveMode==='copy'&&(!destination.trim()||destination.trim()===doc.path))} onClick={()=>void save()}>{tr('Сохранить','Save')}</button>
      </div>
    </>}
    {reply&&<div className="transfer-plan"><strong>{reply.state==='saved'?tr('Сохранение подтверждено чтением','Save verified by read-back'):reply.state==='uncertain'?tr('Результат записи не подтверждён. Проверьте файл перед повтором.','Write outcome uncertain. Inspect before retrying.'):tr('Сохранение не выполнено','Save failed')}</strong>{reply.message&&<p role="alert">{reply.message}</p>}{reply.backup&&<p>{tr('Путь резервной копии (при ошибке проверьте содержимое):','Backup path (verify content on failure):')} <code>{reply.backup}</code></p>}{reply.temporary&&<p>{tr('Возможный оставшийся временный файл:','Possible remaining temporary file:')} <code>{reply.temporary}</code></p>}</div>}
    {uncertain&&<p className="error">{tr('Повторная запись заблокирована до явного перечитывания. Скопируйте черновик при необходимости.','Repeat save blocked until explicit reload. Copy your draft if needed.')}</p>}
    {pending&&<p role="status">{tr('Операция редактора выполняется…','Editor operation in progress…')}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
  </section>;
}
