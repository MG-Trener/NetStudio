export type DiagnosticView='interfaces'|'connections'|'routes'|'neighbors';
export type DiagnosticRows=
  |{kind:'interfaces';rows:{name:string;index:number;mac:string|null;state:string|null;mtu:number|null;addresses:string[];gateways:string[];dns:string[]}[]}
  |{kind:'connections';rows:{protocol:string;local:string;remote:string|null;state:string;owner:string|null}[]}
  |{kind:'routes';rows:{destination:string;gateway:string|null;interface:string|null;metric:number|null}[]}
  |{kind:'neighbors';rows:{ip:string;mac:string|null;interface:string|null;state:string|null}[]};
export type DiagnosticSnapshot={source:string;truncated:boolean;data:DiagnosticRows};
export type Cell=string|number|null;
export function tableRows(data:DiagnosticRows):Cell[][]{
  switch(data.kind){
    case 'interfaces':return data.rows.map(r=>[r.name,r.index,r.state,r.mac,r.mtu,r.addresses.join(', '),r.gateways.join(', '),r.dns.join(', ')]);
    case 'connections':return data.rows.map(r=>[r.protocol,r.local,r.remote,r.state,r.owner]);
    case 'routes':return data.rows.map(r=>[r.destination,r.gateway,r.interface,r.metric]);
    case 'neighbors':return data.rows.map(r=>[r.ip,r.mac,r.interface,r.state]);
  }
}
export function filterRows(data:DiagnosticRows,query:string,listeningOnly:boolean):Cell[][]{
  const needle=query.trim().toLowerCase();
  return tableRows(data).filter(row=>{
    if(listeningOnly&&data.kind==='connections'&&!(row[0]==='TCP'&&String(row[3]).toUpperCase()==='LISTEN'))return false;
    return !needle||row.some(value=>String(value??'').toLowerCase().includes(needle));
  });
}
