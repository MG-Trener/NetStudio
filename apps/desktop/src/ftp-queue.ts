export type TransferPlan=({action:'download';path:string;destination:string}|{action:'upload_local';source:string;expectedSize:number;expectedModified:number})&{expectedDirectory:string;transferId:string};
export type TransferProgress={id:string;state:string;bytes:number;total:number|null;elapsedMs:number;cleanupWarning:boolean};
export const MAX_FTP_QUEUE=32;
export function enqueueTransfer(queue:TransferPlan[],plan:TransferPlan):TransferPlan[]|null{
  if(queue.length>=MAX_FTP_QUEUE||!plan.expectedDirectory||queue.some(p=>p.expectedDirectory!==plan.expectedDirectory))return null;
  if(queue.some(p=>p.action==='download'&&plan.action==='download'?p.destination.replace(/\//g,'\\').toLowerCase()===plan.destination.replace(/\//g,'\\').toLowerCase():p.action==='upload_local'&&plan.action==='upload_local'&&p.source===plan.source))return null;
  return [...queue,plan];
}
export function transferMetrics(progress:TransferProgress){
  const speed=progress.elapsedMs>0?progress.bytes*1000/progress.elapsedMs:0;
  const percent=progress.total===null?null:progress.total===0?(progress.state==='completed'?100:0):Math.min(100,progress.bytes/progress.total*100);
  const eta=progress.state==='running'&&progress.total!==null&&speed>0?Math.ceil(Math.max(0,progress.total-progress.bytes)/speed):null;
  return {speed,percent,eta};
}
