// Pure recovery decisions, shared by the SSH views. Never replay input or mutations.
type SearchSnapshot={id:string;state:string};
export function searchTracking(snapshot:SearchSnapshot|null){
  const watch=!!snapshot&&['running','cancelling'].includes(snapshot.state);
  return {id:watch?snapshot.id:'',watch};
}
function errorCode(error:unknown){
  return typeof error==='object'&&error!==null&&'code' in error?error.code:undefined;
}
export const isDisconnected=(error:unknown)=>errorCode(error)==='disconnected';

// Best-effort close of an exact abandoned shell. Only an explicit busy reply
// proves that the prior attempt did not acquire the terminal lock.
export async function closeAbandonedShell(close:()=>Promise<unknown>,wait:(ms:number)=>Promise<void>=ms=>new Promise(resolve=>setTimeout(resolve,ms))):Promise<boolean>{
  for(let attempt=0;attempt<10;attempt++){
    try{await close();return true;}
    catch(error){
      if(isDisconnected(error))return true;
      if(errorCode(error)!=='busy'||attempt===9)return false;
      await wait(250);
    }
  }
  return false;
}
