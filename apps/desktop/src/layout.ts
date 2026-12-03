export const panelIds = ['scan','ip','packet','remote','ftp','protocol','api','diagnostics','monitor','database','ping','whois','speed','netstat','pktmon','sftp','dns','trace','profiles','adapt','firewall','logs'] as const;
export type PanelId = typeof panelIds[number];
export type Layout={version:3;selected:PanelId|null};
const isPanel=(value:unknown):value is PanelId=>typeof value==='string'&&(panelIds as readonly string[]).includes(value);
export const initialLayout=():Layout=>({version:3,selected:null});
export function restoreLayout(raw:string|null):Layout{
  if(!raw)return initialLayout();
  try{
    const value:unknown=JSON.parse(raw);
    if(!value||typeof value!=='object'||!('version' in value)||![1,2,3].includes(Number(value.version)))return initialLayout();
    if('selected' in value&&isPanel(value.selected))return {version:3,selected:value.selected};
    return initialLayout();
  }catch{return initialLayout();}
}
export const openPanel=(layout:Layout,id:PanelId):Layout=>({...layout,selected:id});
export const visiblePanels=(layout:Layout):PanelId[]=>layout.selected?[layout.selected]:[];
export const layoutKey='netstudio.layout.local.v3';
// Opening the application never restores a previously launched tool.
export function loadLayout():Layout{return initialLayout();}
