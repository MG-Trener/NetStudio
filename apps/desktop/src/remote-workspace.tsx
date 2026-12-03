import {useEffect,useRef,useState} from 'react';
import {RemotePanel,type Info} from './remote-panel';
import type {SshProfile} from './ssh-profiles';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {DEFAULT_TERMINAL,validTerminalSettings,type TerminalSettings} from './terminal-settings';
import {ProfilePanel} from './profile-panel';
import {TerminalPreferences} from './terminal-preferences';
type Props={visible:boolean;ready:boolean;tr:(ru:string,en:string)=>string;profiles:SshProfile[];refreshProfiles:()=>Promise<void>};
type Tab={id:number;initialProfile:string;info:Info|null;closeRequest:number};
const MAX_TABS=8;
function SessionTab({tab,visible,ready,tr,profiles,manageProfiles,refreshProfiles,close,onConnectionChange,terminalSettings}:Props&{manageProfiles:()=>void;terminalSettings:TerminalSettings;tab:Tab;close:()=>void;onConnectionChange:(info:Info|null)=>void}){
  const [profileId,setProfileId]=useState(tab.initialProfile);
  return <RemotePanel visible={visible} ready={ready} tr={tr} profiles={profiles} profileId={profileId} chooseProfile={setProfileId} manageProfiles={manageProfiles} refreshProfiles={refreshProfiles} closeTab={close} onConnectionChange={onConnectionChange} terminalSettings={terminalSettings} closeRequest={tab.closeRequest}/>;
}
export function RemoteWorkspace({visible,ready,tr,profiles,refreshProfiles}:Props){
  const [tabs,setTabs]=useState<Tab[]>([{id:1,initialProfile:'',info:null,closeRequest:0}]);
  const [selected,setSelected]=useState(1);
  const next=useRef(2);
  const [profilesOpen,setProfilesOpen]=useState(false);
  const manageProfiles=()=>setProfilesOpen(v=>!v);
  const tabsRef=useRef(tabs);
  tabsRef.current=tabs;
  const [error,setError]=useState('');
  const [terminalSettings,setTerminalSettings]=useState<TerminalSettings>(DEFAULT_TERMINAL);
  const [preferencesOpen,setPreferencesOpen]=useState(false);
  const [preferencesPending,setPreferencesPending]=useState(false);
  const [preferencesReady,setPreferencesReady]=useState(false);
  const [preferencesError,setPreferencesError]=useState('');
  const preferencesGate=useRef(false);
  useEffect(()=>{
    if(!ready)return;
    let disposed=false;
    invoke<TerminalSettings>('terminal_settings_get').then(value=>{
      if(!disposed){if(validTerminalSettings(value)){setTerminalSettings(value);setPreferencesReady(true);}else{setPreferencesError(tr('Некорректные настройки терминала; применены значения по умолчанию.','Invalid terminal preferences; defaults used.'));setPreferencesReady(true);}}
    }).catch(e=>{if(!disposed){setPreferencesError(errorText(e));setPreferencesReady(true);}});
    return()=>{disposed=true;};
  },[ready]);
  async function saveTerminalPreferences(value:TerminalSettings){
    if(!preferencesReady||preferencesGate.current||!validTerminalSettings(value))return false;
    preferencesGate.current=true;setPreferencesPending(true);setPreferencesError('');
    try{await invoke('terminal_settings_update',{settings:value});setTerminalSettings({...value});return true;}
    catch(e){setPreferencesError(errorText(e));return false;}
    finally{preferencesGate.current=false;setPreferencesPending(false);}
  }
  function add(profileId=''){
    if(tabsRef.current.length>=MAX_TABS){setError(tr('Достигнут лимит 8 вкладок. Закройте неиспользуемую вкладку.','Eight-tab limit reached. Close an unused tab.'));return;}
    const id=next.current++;
    const value=[...tabsRef.current,{id,initialProfile:profileId,info:null,closeRequest:0}];
    tabsRef.current=value;setTabs(value);setSelected(id);setError('');
  }
  function close(id:number){
    const current=tabsRef.current;
    if(current.find(t=>t.id===id)?.info)return;
    const remaining=current.filter(t=>t.id!==id);
    tabsRef.current=remaining;setTabs(remaining);
    setSelected(prev=>prev===id?(remaining.at(-1)?.id??0):prev);
    setError('');
  }
  function requestClose(id:number){
    const value=tabsRef.current.map(t=>t.id===id?{...t,closeRequest:t.closeRequest+1}:t);
    tabsRef.current=value;setTabs(value);setProfilesOpen(false);setSelected(id);
  }
  function connectionChanged(id:number,info:Info|null){
    const value=tabsRef.current.map(t=>t.id===id?{...t,info}:t);
    tabsRef.current=value;setTabs(value);
  }
  return <div className="remote-workspace">
    <div className="remote-tab-tools"><div className="remote-session-tabs" role="tablist" aria-label={tr('SSH-сеансы','SSH sessions')}>
      {tabs.map(tab=><div key={tab.id} className="session-tab"><button role="tab" aria-selected={selected===tab.id} className={selected===tab.id?'selected':''} onClick={()=>{setProfilesOpen(false);setSelected(tab.id);}} title={tab.info?tab.info.username+'@'+tab.info.host+':'+tab.info.port:undefined}><span className={'session-indicator'+(tab.info?' connected':'')}/>{tab.info?tab.info.username+'@'+tab.info.host+':'+tab.info.port:profiles.find(p=>p.id===tab.initialProfile)?.name??tr('Новое подключение','New connection')}</button><button type="button" className="session-close" aria-label={tr('Закрыть подключение','Close connection')+' '+(tab.info?tab.info.username+'@'+tab.info.host:tab.id)} title={tr('Отключиться и закрыть вкладку','Disconnect and close tab')} onClick={()=>requestClose(tab.id)}>×</button></div>)}
    </div><div className="actions"><button className="primary" disabled={tabs.length>=MAX_TABS} onClick={()=>{setProfilesOpen(false);add();}}>+ {tr('Подключение','Connection')}</button><button onClick={manageProfiles}>⚙ {tr('Настройки подключений','Connection settings')}</button><button disabled={!preferencesReady||preferencesPending} onClick={()=>setPreferencesOpen(v=>!v)}>⚙ {tr('Терминал','Terminal')}</button></div></div>
    {preferencesOpen&&<TerminalPreferences value={terminalSettings} pending={preferencesPending} onSave={saveTerminalPreferences} onClose={()=>setPreferencesOpen(false)} tr={tr}/>}
    {preferencesError&&<p className="error" role="alert">{preferencesError}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
    {!tabs.length&&<p className="muted">{tr('Создайте подключение или выберите сохранённый профиль.','Create a connection or select a saved profile.')}</p>}
    <div hidden={!profilesOpen}><ProfilePanel visible={visible&&profilesOpen} ready={ready} tr={tr} profiles={profiles} refresh={refreshProfiles} launch={id=>{setProfilesOpen(false);add(id);}}/></div>
    {tabs.map(tab=><div key={tab.id} hidden={profilesOpen||selected!==tab.id} className="remote-tab-content"><SessionTab tab={tab} visible={visible&&!profilesOpen&&selected===tab.id} ready={ready} tr={tr} profiles={profiles} manageProfiles={manageProfiles} refreshProfiles={refreshProfiles} close={()=>close(tab.id)} onConnectionChange={info=>connectionChanged(tab.id,info)} terminalSettings={terminalSettings}/></div>)}
  </div>;
}
