export function scanRate(completed:number,elapsedMs:number):number|null{
  if(!Number.isSafeInteger(completed)||completed<1||!Number.isFinite(elapsedMs)||elapsedMs<1000)return null;
  return completed*1000/elapsedMs;
}
export function scanEta(total:number,completed:number,elapsedMs:number):number|null{
  if(!Number.isSafeInteger(total)||total<1||!Number.isSafeInteger(completed)||completed<0||completed>total)return null;
  if(completed===total)return 0;
  if(completed<8||elapsedMs<5000)return null;
  const rate=scanRate(completed,elapsedMs);
  return rate===null?null:Math.ceil((total-completed)*1000/rate);
}
export function formatScanTime(ms:number):string{
  if(!Number.isFinite(ms)||ms<0)return '—';
  const seconds=Math.floor(ms/1000);
  const h=Math.floor(seconds/3600),m=Math.floor(seconds%3600/60),s=seconds%60;
  return h?String(h)+':'+String(m).padStart(2,'0')+':'+String(s).padStart(2,'0'):String(m)+':'+String(s).padStart(2,'0');
}
