export type PingStatus='reply'|'timeout'|'unreachable'|'no_reply'|'error';
export type PingSample={sequence:number;result:{status:PingStatus;rttMs:number|null}};
export type PingSnapshot={id:string;target:string;state:string;count:number|null;completed:number;replies:number;errors:number;samples:PingSample[]};
export type PingRequest={target:string;count:number|null;intervalMs:number;timeoutMs:number;authorized:boolean};
export const pingActive=(job:PingSnapshot|null)=>!!job&&['running','cancelling'].includes(job.state);
export function pingStats(samples:PingSample[]){
  const values=samples.flatMap(s=>s.result.status==='reply'&&s.result.rttMs!==null?[s.result.rttMs]:[]);
  const deltas:number[]=[];
  for(let i=1;i<samples.length;i++){
    const a=samples[i-1],b=samples[i];
    if(a.sequence+1===b.sequence&&a.result.status==='reply'&&b.result.status==='reply'&&a.result.rttMs!==null&&b.result.rttMs!==null) deltas.push(Math.abs(a.result.rttMs-b.result.rttMs));
  }
  const avg=(a:number[])=>a.length?a.reduce((sum,n)=>sum+n,0)/a.length:null;
  return {min:values.length?Math.min(...values):null,max:values.length?Math.max(...values):null,avg:avg(values),jitter:avg(deltas)};
}
export function packetLoss(job:PingSnapshot):number|null{
  const attempted=job.completed-job.errors;
  return attempted>0?100*(attempted-job.replies)/attempted:null;
}
