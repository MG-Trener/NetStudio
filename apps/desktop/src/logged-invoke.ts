import {invoke as nativeInvoke,type InvokeArgs,type InvokeOptions} from '@tauri-apps/api/core';
const polls=new Set(['capture_import_append','job_get','subnet_ping_get','ping_get','trace_get','speed_get','ssh_status','sftp_transfer_get','ftp_transfer_progress','remote_search_get','discovery_get','ssh_terminal_exchange','remote_tail_read','remote_monitor_snapshot']);
const states=new Set(['running','completed','failed','cancelled','limited','closed','saved','uncertain','interrupted','cancelling','saving']);
const last=new Map<string,string>();
function signal(command:string,phase:string,elapsedMs:number,code='none'){void nativeInvoke('diagnostic_event',{input:{command,phase,elapsedMs,code}}).catch(()=>{});}
export function reportFrontend(code:'ui_error'|'unhandled_rejection'){signal('frontend','error',0,code);}
export async function invoke<T>(command:string,args?:InvokeArgs,options?:InvokeOptions):Promise<T>{
 if(command.startsWith('diagnostic_'))return nativeInvoke<T>(command,args,options);
 const start=performance.now(),poll=polls.has(command);
 if(!poll)signal(command,'start',0);
 try{
  const value=await nativeInvoke<T>(command,args,options);
  const state=typeof value==='object'&&value!==null&&'state' in value&&typeof value.state==='string'&&states.has(value.state)?value.state:'ok';
  if(!poll||last.get(command)!==state){signal(command,state,Math.round(performance.now()-start));last.set(command,state);}
  return value;
 }catch(error){
  const code=typeof error==='object'&&error!==null&&'code' in error&&typeof error.code==='string'?error.code:'other';
  if(!poll||last.get(command)!=='error:'+code){signal(command,'error',Math.round(performance.now()-start),code);last.set(command,'error:'+code);}
  throw error;
 }
}
