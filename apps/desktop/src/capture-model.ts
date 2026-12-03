export type CapturePacket={
  number:number;timestamp:string|null;section:number;interface:number;linkType:number;
  capturedLength:number;originalLength:number;protocol:string;source:string|null;destination:string|null;
  sourcePort:number|null;destinationPort:number|null;tcpFlags:number|null;streamId?:number|null;decodeState:string;preview:number[];
};
export type Capture={format:string;fileBytes:number;parsedBytes:number;limited:boolean;skippedPacketBlocks:number;packets:CapturePacket[];tcpStreams:TcpStreams};
export type CaptureRow=Omit<CapturePacket,'preview'>;
export type StreamSummary=Pick<TcpStream,'id'|'section'|'interface'|'endpointA'|'endpointB'>;
export type CaptureSummary=Omit<Capture,'packets'|'tcpStreams'>&{id:string;packetCount:number;protocols:string[];tcpStreams:Omit<TcpStreams,'streams'>&{streams:StreamSummary[]}};
export type CapturePage={id:string;page:number;pageCount:number;matching:number;rows:CaptureRow[]};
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

export type StreamRange={offset:number;length:number;kind:'data'|'gap'|'conflict';bytes:number[]};
export type StreamDirection={packets:number;synSeen:boolean;observedBytes:number;duplicateBytes:number;conflictBytes:number;gapBytes:number;limited:boolean;ranges:StreamRange[]};
export type TcpStream={id:number;section:number;interface:number;endpointA:string;endpointB:string;aToB:StreamDirection;bToA:StreamDirection;resetSeen:boolean;finBoth:boolean;ambiguous:boolean};
export type TcpStreams={limited:boolean;skippedTcpPackets:number;streams:TcpStream[]};
export function streamText(bytes:number[]){
  // Explicit markers make MLLP/ASTM control characters visible.
  const controls:Record<number,string>={2:'<STX>',3:'<ETX>',4:'<EOT>',5:'<ENQ>',6:'<ACK>',10:'<LF>\n',11:'<VT>',13:'<CR>\n',21:'<NAK>',23:'<ETB>',28:'<FS>'};
  return bytes.map(v=>controls[v]??(v>=32&&v<=126?String.fromCharCode(v):'\\x'+v.toString(16).padStart(2,'0'))).join('');
}
