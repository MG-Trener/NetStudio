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
