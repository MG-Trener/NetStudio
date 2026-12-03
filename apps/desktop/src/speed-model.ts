export type SpeedSample={elapsedMicros:number;bytes:number};
// Adjacent cumulative samples, not UI poll timing; invalid intervals omitted.
export function speedSeries(samples:readonly SpeedSample[]){
  const points:{seconds:number;mbps:number}[]=[];
  for(let i=1;i<samples.length;i++){
    const a=samples[i-1],b=samples[i];
    const dt=b.elapsedMicros-a.elapsedMicros,db=b.bytes-a.bytes;
    if(![a.elapsedMicros,b.elapsedMicros,a.bytes,b.bytes].every(Number.isSafeInteger)||a.elapsedMicros<0||a.bytes<0||dt<=0||db<0)continue;
    points.push({seconds:b.elapsedMicros/1e6,mbps:db*8/dt});
  }
  return points;
}

// Mirror the UI-relevant Rust validation; backend remains authoritative.
export function lanAddress(value:string):'loopback'|'private'|null {
  const parts=value.trim().split('.');
  if(parts.length!==4||parts.some(p=>! /^(0|[1-9][0-9]{0,2})$/.test(p)||Number(p)>255))return null;
  const [a,b]=parts.map(Number);
  if(a===127)return 'loopback';
  if(a===10||a===172&&b>=16&&b<=31||a===192&&b===168)return 'private';
  return null;
}
export type SpeedFields={role:'client'|'server';target:string;peer:string;source:string;port:string;code:string};
export type SpeedIssue='target'|'peer'|'source'|'port'|'code';
export function speedIssues(fields:SpeedFields):SpeedIssue[]{
  const issues:SpeedIssue[]=[];
  const target=lanAddress(fields.target);
  if(!target)issues.push('target');
  if(!/^\d+$/.test(fields.port)||Number(fields.port)<1024||Number(fields.port)>65535)issues.push('port');
  if(fields.role==='server'){
    if(!lanAddress(fields.peer)||target&&lanAddress(fields.peer)!==target)issues.push('peer');
  }else{
    if(fields.source.trim()&&(!lanAddress(fields.source)||target&&lanAddress(fields.source)!==target))issues.push('source');
    if(!/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(fields.code.trim()))issues.push('code');
  }
  return issues;
}
