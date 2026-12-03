import { invoke } from './logged-invoke';

export type Settings = {locale:'ru'|'en';theme:'system'|'light'|'dark'};
export type Capability = {os:string;arch:string;tcpConnect:boolean;capture:string;privilegedChanges:string};
export type Calculation = {family:number;prefix:number;network:string;netmask:string|null;broadcast:string|null;first:string;last:string;address_count:string;usable_count:string|null};
export type Probe = {endpoint:string;state:'open'|'refused'|'timeout'|'unreachable'|'unknown';elapsed_ms:number};
export type ScanMode = 'gentle'|'standard'|'fast';
export type Job = {id:string;state:string;total:number;completed:number;counts:Record<Probe['state'],number>;results:Probe[];page:number;page_count:number;only_open:boolean;history_saved:boolean;elapsed_ms:number;mode:ScanMode};
export type History = {id:string;state:string;updatedAt:string;snapshot:{total:number;results:Probe[]}};
export type ScanRequest = {hosts:string[];ports:number[];timeoutMs:number;mode:ScanMode;authorized:boolean};
export const active = (job: Job|null) => !!job && ['running','cancelling','saving'].includes(job.state);
export const api = {
  calculate:(input:string)=>invoke<Calculation>('ip_calculate',{input}),
  capabilities:()=>invoke<Capability>('capability_get'),
  start:(request:ScanRequest)=>invoke<string>('port_scan_start',{request}),
  current:(page:number,onlyOpen:boolean)=>invoke<Job|null>('job_get',{page,onlyOpen}),
  cancel:(id:string)=>invoke<void>('job_cancel',{id}),
  history:()=>invoke<History[]>('job_list'),
  settings:()=>invoke<Settings>('settings_get'),
  saveSettings:(settings:Settings)=>invoke<void>('settings_update',{settings}),
};
export function errorText(error:unknown):string {
  if(typeof error==='object' && error!==null && 'message' in error && typeof error.message==='string') return error.message;
  return typeof error==='string'?error:'IPC error';
}
