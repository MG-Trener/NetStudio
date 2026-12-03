export type CpuCounters={total:number;idle:number};
export type MonitorSnapshot={
  os:string|null;kernel:string|null;uptimeSeconds:number|null;
  cpu:CpuCounters|null;load:[number,number,number]|null;
  memory:{totalKib:number;availableKib:number;swapTotalKib:number;swapFreeKib:number}|null;
  disks:string[];interfaces:string[];ports:string[];processes:string[];memoryProcesses:string[];
  logicalCpus:{id:number;counters:CpuCounters}[];logicalCpusLimited:boolean;topology:{sockets:number;cores:number;logical:number}|null;
};
export function cpuPercent(previous:CpuCounters|null,current:CpuCounters|null):number|null{
  if(!previous||!current||![previous.total,previous.idle,current.total,current.idle].every(Number.isSafeInteger))return null;
  const total=current.total-previous.total,idle=current.idle-previous.idle;
  if(total<=0||idle<0||idle>total)return null;
  return (total-idle)*100/total;
}
export function usage(total:number,available:number):number|null{
  if(!Number.isFinite(total)||!Number.isFinite(available)||total<=0||available<0||available>total)return null;
  return 100*(total-available)/total;
}
export function kib(value:number):string{
  if(!Number.isFinite(value)||value<0)return '—';
  return value>=1048576?(value/1048576).toFixed(2)+' GiB':value>=1024?(value/1024).toFixed(1)+' MiB':Math.round(value)+' KiB';
}
export function uptime(seconds:number|null):string{
  if(seconds===null||!Number.isFinite(seconds)||seconds<0)return '—';
  const minutes=Math.floor(seconds/60);
  return Math.floor(minutes/1440)+'d '+Math.floor(minutes%1440/60)+'h '+minutes%60+'m';
}

export type DiskRow={device:string;sizeKib:number;usedKib:number;availableKib:number;percent:number;mount:string};
export function diskRow(line:string):DiskRow|null{
  const match=line.match(/^(\S+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)%\s+(.+)$/);
  if(!match)return null;
  const [sizeKib,usedKib,availableKib,percent]=match.slice(2,6).map(Number);
  if(![sizeKib,usedKib,availableKib,percent].every(Number.isSafeInteger)||sizeKib<=0||percent<0)return null;
  return {device:match[1],sizeKib,usedKib,availableKib,percent,mount:match[6]};
}

export type ProcessRow={pid:number;lastCpu:number;cpu:number;ram:number;rssKib:number;name:string};
export function processRow(line:string):ProcessRow|null{
  const match=line.trim().match(/^(\d+)\s+(\d+)\s+(\d+(?:\.\d+)?)\s+(\d+(?:\.\d+)?)\s+(\d+)\s+(.+)$/);
  if(!match)return null;
  const [pid,lastCpu,cpu,ram,rssKib]=match.slice(1,6).map(Number);
  if(![pid,lastCpu,rssKib].every(Number.isSafeInteger)||pid<1||!Number.isFinite(cpu)||!Number.isFinite(ram)||ram>100)return null;
  return {pid,lastCpu,cpu,ram,rssKib,name:match[6]};
}
export function dockerOverlay(row:DiskRow):boolean{
  return row.device==='overlay'&&/^\/var\/lib\/docker\/overlay2\/[^/]+\/merged\/?$/.test(row.mount);
}
