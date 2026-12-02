export const panelIds = ['scan','ip','history','packet','remote','protocol','api','diagnostics','monitor','database','ping','whois','speed','netstat','pktmon','sftp','dns','trace'] as const;
export type PanelId = typeof panelIds[number];
export type Layout = {version:1; tabs:PanelId[]; selected:PanelId|null; maximized:boolean};
export const initialLayout = ():Layout => ({version:1,tabs:['scan','packet','remote','diagnostics'],selected:'scan',maximized:false});
const isPanel=(value:unknown):value is PanelId=>typeof value==='string' && (panelIds as readonly string[]).includes(value);
export function restoreLayout(raw:string|null):Layout {
  if(!raw)return initialLayout();
  try{
    const value:unknown=JSON.parse(raw);
    if(!value||typeof value!=='object'||!('version' in value)||value.version!==1||!('tabs' in value)||!Array.isArray(value.tabs)) return initialLayout();
    const tabs=[...new Set(value.tabs.filter(isPanel))];
    const selected='selected' in value && isPanel(value.selected) && tabs.includes(value.selected)?value.selected:tabs[0]??null;
    return {version:1,tabs,selected,maximized:!!selected&&'maximized' in value&&value.maximized===true};
  }catch{return initialLayout();}
}
export function openPanel(layout:Layout,id:PanelId):Layout{
  const tabs=layout.tabs.includes(id)?[...layout.tabs]:[...layout.tabs,id];
  // Ensure a selected tab appears in the four-panel viewport.
  const index=tabs.indexOf(id);
  if(index>=4){tabs.splice(index,1);tabs.splice(3,0,id);}
  return {...layout,tabs,selected:id};
}
export function closePanel(layout:Layout,id:PanelId):Layout{
  const tabs=layout.tabs.filter(tab=>tab!==id);
  const selected=layout.selected===id?tabs[Math.min(layout.tabs.indexOf(id),tabs.length-1)]??null:layout.selected;
  return {...layout,tabs,selected,maximized:!!selected&&layout.maximized};
}
export function movePanel(layout:Layout,id:PanelId,direction:-1|1):Layout{
  const tabs=[...layout.tabs],index=tabs.indexOf(id),next=index+direction;
  if(index<0||next<0||next>=tabs.length)return layout;
  [tabs[index],tabs[next]]=[tabs[next],tabs[index]];
  return {...layout,tabs};
}
export function visiblePanels(layout:Layout):PanelId[]{
  if(layout.maximized&&layout.selected)return [layout.selected];
  const visible=layout.tabs.slice(0,4);
  if(layout.selected&&!visible.includes(layout.selected))visible[visible.length-1]=layout.selected;
  return visible;
}
export const layoutKey='netstudio.layout.local.v1';
export function loadLayout():Layout{
  try{return restoreLayout(localStorage.getItem(layoutKey));}catch{return initialLayout();}
}
