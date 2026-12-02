import {useEffect,useRef,type RefObject} from 'react';
import {minimalSetup} from 'codemirror';
import {Compartment,EditorState,Transaction,type Extension} from '@codemirror/state';
import {EditorView,lineNumbers,highlightActiveLine,highlightActiveLineGutter} from '@codemirror/view';
import {StreamLanguage,bracketMatching,syntaxHighlighting} from '@codemirror/language';
import {classHighlighter} from '@lezer/highlight';
import {sql,PostgreSQL} from '@codemirror/lang-sql';
import {json} from '@codemirror/lang-json';
import {xml} from '@codemirror/lang-xml';
import {yaml} from '@codemirror/lang-yaml';
import {shell} from '@codemirror/legacy-modes/mode/shell';
import {properties} from '@codemirror/legacy-modes/mode/properties';
import type {EditorLanguage} from './editor-model';

const hl7=StreamLanguage.define({
  token(stream){
    if(stream.sol()&&stream.match(/^[A-Z][A-Z0-9]{2}(?=\||$)/))return 'keyword';
    if(stream.match(/^[|^~&]/))return 'operator';
    if(stream.match(/^\\[^\\\r\n]*\\/))return 'string';
    if(stream.match(/^[0-9]+(?:\.[0-9]+)?(?=[|^~&]|$)/))return 'number';
    stream.next();
    return null;
  }
});
const languages:Record<EditorLanguage,Extension>={
  text:[],sql:sql({dialect:PostgreSQL}),json:json(),xml:xml(),yaml:yaml(),
  shell:StreamLanguage.define(shell),ini:StreamLanguage.define(properties),hl7
};
const palette=EditorView.theme({
  '&':{height:'100%',color:'var(--fg)',backgroundColor:'var(--bg)',fontSize:'13px'},
  '.cm-scroller':{fontFamily:'Consolas, "Cascadia Mono", monospace',lineHeight:'20px',overflow:'auto'},
  '.cm-content':{caretColor:'var(--fg)',padding:'8px 0'},
  '.cm-gutters':{backgroundColor:'var(--panel)',color:'var(--muted)',borderRight:'1px solid var(--line)'},
  '.cm-activeLine, .cm-activeLineGutter':{backgroundColor:'var(--selected)'},
  '.cm-cursor':{borderLeftColor:'var(--fg)'},
  '&.cm-focused .cm-selectionBackground, .cm-selectionBackground':{backgroundColor:'var(--selected)'},
  '&.cm-focused':{outline:'1px solid var(--accent)'}
});
type Props={
  viewRef:RefObject<EditorView|null>;
  text:string;
  language:EditorLanguage;
  locked:boolean;
  label:string;
  onChange:(text:string)=>void;
  onPosition:(line:number,column:number)=>void;
};
function editability(locked:boolean):Extension{
  return [EditorState.readOnly.of(locked),EditorView.editable.of(!locked)];
}
export function CodeEditor(props:Props){
  const host=useRef<HTMLDivElement>(null);
  const latest=useRef(props);
  latest.current=props;
  const {viewRef,text,language,locked,label}=props;
  const config=useRef({language:new Compartment(),locked:new Compartment(),label:new Compartment()}).current;
  useEffect(()=>{
    if(!host.current)return;
    const initial=latest.current;
    const view=new EditorView({
      parent:host.current,
      state:EditorState.create({
        doc:initial.text,
        extensions:[
          minimalSetup,lineNumbers(),highlightActiveLine(),highlightActiveLineGutter(),
          bracketMatching(),syntaxHighlighting(classHighlighter),palette,
          EditorState.tabSize.of(4),
          config.language.of(languages[initial.language]),
          config.locked.of(editability(initial.locked)),
          config.label.of(EditorView.contentAttributes.of({'aria-label':initial.label})),
          EditorView.updateListener.of(update=>{
            if(update.docChanged&&!update.transactions.some(t=>t.annotation(Transaction.userEvent)==='netstudio.external')){
              latest.current.onChange(update.state.doc.toString());
            }
            if(update.docChanged||update.selectionSet){
              const head=update.state.selection.main.head;
              const line=update.state.doc.lineAt(head);
              latest.current.onPosition(line.number,head-line.from+1);
            }
          })
        ]
      })
    });
    viewRef.current=view;
    latest.current.onPosition(1,1);
    return()=>{if(viewRef.current===view)viewRef.current=null;view.destroy();};
  },[config,viewRef]);
  useEffect(()=>{
    const view=viewRef.current;
    if(view&&view.state.doc.toString()!==text){
      view.dispatch({changes:{from:0,to:view.state.doc.length,insert:text},annotations:[Transaction.userEvent.of('netstudio.external'),Transaction.addToHistory.of(false)]});
    }
  },[text,viewRef]);
  useEffect(()=>{viewRef.current?.dispatch({effects:config.language.reconfigure(languages[language])});},[config,language,viewRef]);
  useEffect(()=>{viewRef.current?.dispatch({effects:config.locked.reconfigure(editability(locked))});},[config,locked,viewRef]);
  useEffect(()=>{viewRef.current?.dispatch({effects:config.label.reconfigure(EditorView.contentAttributes.of({'aria-label':label}))});},[config,label,viewRef]);
  return <div className="editor-code-host" ref={host}/>;
}
