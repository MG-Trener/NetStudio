export type PingEvidence={status:'reply'|'timeout'|'no_reply'|'unreachable'|'error';rttMs:number|null};
export type DiscoveryRow={ip:string;mac:string|null;state:string;osCode:number|null;ping:PingEvidence|null};
export type DiscoverySource={ip:string;prefix:number};
export function scopeFor(source:DiscoverySource):string{
  const parts=source.ip.split('.');
  if(parts.length!==4||parts.some(p=>!/^\d{1,3}$/.test(p)||Number(p)>255)||!Number.isInteger(source.prefix)||source.prefix<8||source.prefix>30)return '';
  const [a,b]=parts.map(Number);
  if(!(a===10||(a===172&&b>=16&&b<=31)||(a===192&&b===168)))return '';
  const prefix=Math.max(24,source.prefix);
  const ip=parts.reduce((sum,p)=>sum*256+Number(p),0);
  const size=2**(32-prefix),network=Math.floor(ip/size)*size;
  return [24,16,8,0].map(shift=>(network>>>shift)&255).join('.')+'/'+prefix;
}
export function candidate(row:DiscoveryRow):boolean{
  return row.state==='not_confirmed'&&!row.mac&&row.osCode!==null
    &&(row.ping?.status==='timeout'||row.ping?.status==='no_reply');
}
export function observed(row:DiscoveryRow):boolean{
  return ['local_address','reserved_known','cached_neighbor','mac_observed','ping_reply'].includes(row.state);
}
export function ipOrder(left:string,right:string):number{
  const a=left.split('.').map(Number),b=right.split('.').map(Number);
  for(let i=0;i<4;i++){if(a[i]!==b[i])return a[i]-b[i];}
  return 0;
}
