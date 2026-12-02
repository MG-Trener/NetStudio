import {useEffect,useRef,useState} from 'react';
import {RemotePanel,type Info} from './remote-panel';
import type {SshProfile} from './ssh-profiles';
import {invoke} from './logged-invoke';
import {errorText} from './ipc';
import {DEFAULT_TERMINAL,validTerminalSettings,type TerminalSettings} from './terminal-settings';
import {TerminalPreferences} from './terminal-preferences';
export type Launch={profileId:string;sequence:number};
type Props={visible:boolean;ready:boolean;tr:(ru:string,en:string)=>string;profiles:SshProfile[];launch:Launch|null;manageProfiles:()=>void;refreshProfiles:()=>Promise<void>};
type Tab={id:number;initialProfile:string;info:Info|null};
const MAX_TABS=8;
function SessionTab({tab,visible,ready,tr,profiles,manageProfiles,refreshProfiles,close,onConnectionChange,terminalSettings}:Omit<Props,'launch'>&{terminalSettings:TerminalSettings;tab:Tab;close:()=>void;onConnectionChange:(info:Info|null)=>void}){
  const [profileId,setProfileId]=useState(tab.initialProfile);
  return <RemotePanel visible={visible} ready={ready} tr={tr} profiles={profiles} profileId={profileId} chooseProfile={setProfileId} manageProfiles={manageProfiles} refreshProfiles={refreshProfiles} closeTab={close} onConnectionChange={onConnectionChange} terminalSettings={terminalSettings}/>;
}
export function RemoteWorkspace({visible,ready,tr,profiles,launch,manageProfiles,refreshProfiles}:Props){
  const [tabs,setTabs]=useState<Tab[]>([{id:1,initialProfile:launch?.profileId??'',info:null}]);
  const [selected,setSelected]=useState(1);
  const next=useRef(2);
  const lastLaunch=useRef(launch?.sequence??0);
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
    const value=[...tabsRef.current,{id,initialProfile:profileId,info:null}];
    tabsRef.current=value;setTabs(value);setSelected(id);setError('');
  }
  useEffect(()=>{
    if(launch&&launch.sequence!==lastLaunch.current){
      lastLaunch.current=launch.sequence;
      add(launch.profileId);
    }
  // The launch sequence is the explicit event; profile list refresh must not open tabs.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  },[launch?.sequence]);
  function close(id:number){
    const current=tabsRef.current;
    if(current.find(t=>t.id===id)?.info)return;
    const remaining=current.filter(t=>t.id!==id);
    tabsRef.current=remaining;setTabs(remaining);
    setSelected(prev=>prev===id?(remaining.at(-1)?.id??0):prev);
    setError('');
  }
  function connectionChanged(id:number,info:Info|null){
    const value=tabsRef.current.map(t=>t.id===id?{...t,info}:t);
    tabsRef.current=value;setTabs(value);
  }
  return <div className="remote-workspace">
    <div className="remote-tab-tools"><div className="remote-session-tabs" role="tablist" aria-label={tr('SSH-сеансы','SSH sessions')}>
      {tabs.map(tab=><button key={tab.id} role="tab" aria-selected={selected===tab.id} className={selected===tab.id?'selected':''} onClick={()=>setSelected(tab.id)} title={tab.info?tab.info.username+'@'+tab.info.host+':'+tab.info.port:undefined}><span className={'session-indicator'+(tab.info?' connected':'')}/>{tab.info?tab.info.username+'@'+tab.info.host+':'+tab.info.port:profiles.find(p=>p.id===tab.initialProfile)?.name??tr('Новое подключение','New connection')}</button>)}
    </div><div className="actions"><button className="primary" disabled={tabs.length>=MAX_TABS} onClick={()=>add()}>+ {tr('Подключение','Connection')}</button><button onClick={manageProfiles}>⚙ {tr('Настройки подключений','Connection settings')}</button><button disabled={!preferencesReady||preferencesPending} onClick={()=>setPreferencesOpen(v=>!v)}>⚙ {tr('Терминал','Terminal')}</button></div></div>
    {preferencesOpen&&<TerminalPreferences value={terminalSettings} pending={preferencesPending} onSave={saveTerminalPreferences} onClose={()=>setPreferencesOpen(false)} tr={tr}/>}
    {preferencesError&&<p className="error" role="alert">{preferencesError}</p>}
    {error&&<p className="error" role="alert">{error}</p>}
    {!tabs.length&&<p className="muted">{tr('Создайте подключение или выберите сохранённый профиль.','Create a connection or select a saved profile.')}</p>}
    {tabs.map(tab=><div key={tab.id} hidden={selected!==tab.id} className="remote-tab-content"><SessionTab tab={tab} visible={visible&&selected===tab.id} ready={ready} tr={tr} profiles={profiles} manageProfiles={manageProfiles} refreshProfiles={refreshProfiles} close={()=>close(tab.id)} onConnectionChange={info=>connectionChanged(tab.id,info)} terminalSettings={terminalSettings}/></div>)}
  </div>;
}
