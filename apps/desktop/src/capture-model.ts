export type CapturePacket={
  number:number;timestamp:string|null;section:number;interface:number;linkType:number;
  capturedLength:number;originalLength:number;protocol:string;source:string|null;destination:string|null;
  sourcePort:number|null;destinationPort:number|null;tcpFlags:number|null;decodeState:string;preview:number[];
};
export type Capture={format:string;fileBytes:number;parsedBytes:number;limited:boolean;skippedPacketBlocks:number;packets:CapturePacket[]};
export function captureFilter(packets:CapturePacket[],protocol:string,query:string){
  const q=query.trim().toLowerCase();
  return packets.filter(p=>(!protocol||p.protocol===protocol)&&(!q||[p.number,p.source,p.destination,p.sourcePort,p.destinationPort,p.protocol].some(v=>v!==null&&String(v).toLowerCase().includes(q))));
}
export function hexRows(bytes:number[]){
  const lines:string[]=[];
  for(let i=0;i<Math.min(bytes.length,256);i+=16){
    const row=bytes.slice(i,i+16);
    const offset=i.toString(16).padStart(4,'0');
    const hex=row.map(v=>v.toString(16).padStart(2,'0')).join(' ').padEnd(47,' ');
    const ascii=row.map(v=>v>=32&&v<=126?String.fromCharCode(v):'.').join('');
    lines.push(offset+'  '+hex+'  '+ascii);
  }
  return lines.join('\n');
}
export function tcpFlags(flags:number){
  const names=['FIN','SYN','RST','PSH','ACK','URG','ECE','CWR'];
  return names.filter((_,i)=>(flags&(1<<i))!==0).join(' · ')||'—';
}
