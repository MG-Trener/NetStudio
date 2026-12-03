export type ServiceAction='start'|'stop'|'restart';
export type ServiceStatus={id:string;loadState:string;activeState:string;subState:string;unitFileState:string|null};
export type ServiceInventory={loaded:string[];installed:string[];truncated:boolean};
export type ServiceRow={unit:string;load:string;active:string;sub:string;boot:string;description:string};
export function validUnit(unit:string):boolean{
  return unit.length<=200&&/^[A-Za-z0-9_:@][A-Za-z0-9_.:@-]*\.service$/.test(unit)
    &&/[A-Za-z0-9]/.test(unit.slice(0,-8))&&!unit.endsWith('@.service');
}
export function serviceRows(value:ServiceInventory):ServiceRow[]{
  const map=new Map<string,ServiceRow>();
  for(const line of value.installed){
    const [unit,boot]=line.trim().split(/\s+/);
    if(validUnit(unit))map.set(unit,{unit,load:'—',active:'—',sub:'—',boot:boot??'—',description:''});
  }
  for(const line of value.loaded){
    const [unit,load,active,sub,...description]=line.trim().split(/\s+/);
    if(!validUnit(unit)||!load||!active||!sub)continue;
    map.set(unit,{unit,load,active,sub,boot:map.get(unit)?.boot??'—',description:description.join(' ')});
  }
  return [...map.values()].sort((a,b)=>a.unit.localeCompare(b.unit));
}
export function confirmation(action:ServiceAction,unit:string):string{return action+' '+unit;}
