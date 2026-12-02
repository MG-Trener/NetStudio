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
