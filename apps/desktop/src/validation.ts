export const MAX_SCAN_ENDPOINTS=65535;
export function parsePorts(input:string):number[] {
  const result = new Set<number>();
  const chunks = input.trim().split(/[\s,;]+/);
  for(const chunk of chunks){
    if(!/^\d{1,5}(-\d{1,5})?$/.test(chunk)) throw new Error('Invalid port / range');
    const [first,end] = chunk.split('-').map(Number);
    const last=end??first;
    if(first<1||last>65535||last<first||last-first+1>MAX_SCAN_ENDPOINTS) throw new Error('Port range must contain 1–65535 valid ports');
    for(let p=first;p<=last;p++){
      result.add(p);
      if(result.size>MAX_SCAN_ENDPOINTS) throw new Error('Maximum 65535 ports');
    }
  }
  return [...result];
}
export function parseHosts(input:string):string[] {
  const hosts=[...new Set(input.trim().split(/[\s,;]+/).filter(Boolean))];
  if(!hosts.length||hosts.length>256) throw new Error('Select 1–256 IP addresses');
  return hosts; // authoritative IP parsing and scope checks are in Rust
}

// Count the union of ranges without expanding 65k ports on each keystroke.
export function scanPreview(hosts:string,ports:string):
  {hosts:number;ports:number;total:number;issue:null|'limit'}|{issue:'hosts'|'ports'} {
  let hostCount:number;
  try{hostCount=parseHosts(hosts).length;}catch{return {issue:'hosts'};}
  const ranges:[number,number][]=[];
  for(const chunk of ports.trim().split(/[\s,;]+/)){
    if(!/^\d{1,5}(-\d{1,5})?$/.test(chunk))return {issue:'ports'};
    const [first,end]=chunk.split('-').map(Number);
    const last=end??first;
    if(first<1||last>65535||last<first)return {issue:'ports'};
    ranges.push([first,last]);
  }
  ranges.sort((a,b)=>a[0]-b[0]);
  let count=0,last=0;
  for(const [first,end] of ranges){
    if(end>last){count+=end-Math.max(first,last+1)+1;last=end;}
  }
  const total=hostCount*count;
  return {hosts:hostCount,ports:count,total,issue:total>MAX_SCAN_ENDPOINTS?'limit':null};
}
// The Rust backend normalizes a host/prefix to its network. Preview exactly
// that range; it is not a discovery result or evidence of occupancy.
export function subnetPreview(input:string):{network:string;first:string;last:string;total:number}|null{
  const match=/^((?:\d{1,3}\.){3}\d{1,3})\/(2[4-9]|30)$/.exec(input.trim());
  if(!match)return null;
  const pieces=match[1].split('.');
  if(pieces.some(p=>! /^(0|[1-9][0-9]{0,2})$/.test(p)||Number(p)>255))return null;
  const [a,b,c,d]=pieces.map(Number);
  if(!(a===10||a===172&&b>=16&&b<=31||a===192&&b===168))return null;
  const prefix=Number(match[2]),size=2**(32-prefix);
  const base=Math.floor(d/size)*size;
  const address=(last:number)=>[a,b,c,last].join('.');
  return {network:address(base)+'/'+prefix,first:address(base+1),last:address(base+size-2),total:size-2};
}
