export const panelIds = ['scan','ip','history','packet','remote','protocol','api','diagnostics','monitor','database','ping','whois','speed','netstat','pktmon','sftp','dns','trace'] as const;
export type PanelId = typeof panelIds[number];
export type Layout={version:2;selected:PanelId};
const isPanel=(value:unknown):value is PanelId=>typeof value==='string'&&(panelIds as readonly string[]).includes(value);
export const initialLayout=():Layout=>({version:2,selected:'scan'});
export function restoreLayout(raw:string|null):Layout{
  if(!raw)return initialLayout();
  try{
    const value:unknown=JSON.parse(raw);
    if(!value||typeof value!=='object'||!('version' in value)||![1,2].includes(Number(value.version)))return initialLayout();
    if('selected' in value&&isPanel(value.selected))return {version:2,selected:value.selected};
    return initialLayout();
  }catch{return initialLayout();}
}
export const openPanel=(layout:Layout,id:PanelId):Layout=>({...layout,selected:id});
export const visiblePanels=(layout:Layout):PanelId[]=>[layout.selected];
export const layoutKey='netstudio.layout.local.v2';
export function loadLayout():Layout{
  try{return restoreLayout(localStorage.getItem(layoutKey)??localStorage.getItem('netstudio.layout.local.v1'));}
  catch{return initialLayout();}
}
