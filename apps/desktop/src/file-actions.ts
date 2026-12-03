export type FileOperation='mkdir'|'move'|'delete';
export type SelectedRemote={name:string;kind:string;size:number|null;modified?:number|null};
export type Mutation={operation:FileOperation;source:string|null;destination:string|null;expectedKind:'file'|'directory'|null;expectedSize:number|null;expectedModified:number|null;confirmed:boolean;deleteConfirmation:string|null};
export const joinRemote=(parent:string,name:string)=>parent.replace(/\/+$/,'')+'/'+name;
export function makeMutation(operation:FileOperation,root:string,entry:SelectedRemote|null,side:'local'|'remote'='remote'):Mutation|null{
  const join=side==='local'?(base:string,name:string)=>base.replace(/[\\/]+$/,'')+'\\'+name:joinRemote;
  if(operation==='mkdir')return {operation,source:null,destination:join(root,'new-directory'),expectedKind:null,expectedSize:null,expectedModified:null,confirmed:false,deleteConfirmation:null};
  if(!entry||(entry.kind!=='file'&&entry.kind!=='directory')||entry.modified==null||(entry.kind==='file'&&entry.size===null))return null;
  const source=join(root,entry.name);
  return {operation,source,destination:operation==='move'?source:null,expectedKind:entry.kind,expectedSize:entry.size,expectedModified:entry.modified,confirmed:false,deleteConfirmation:operation==='delete'?'':null};
}
export type TransferPlan={direction:'upload'|'download'|'remote_copy';localPath:string;remotePath:string;remoteSource?:string;recursive?:boolean;resumable?:boolean;resumeFrom?:string};
export const MAX_QUEUE=32;
export function enqueue(queue:TransferPlan[],plan:TransferPlan):TransferPlan[]|null{
  if(queue.length>=MAX_QUEUE||plan.resumable||plan.resumeFrom)return null;
  // Reject colliding destination names even if the source differs.
  // Windows paths are compared case-insensitively; Debian paths retain case.
  const destination=(p:TransferPlan)=>p.direction==='download'?'local:'+p.localPath.replace(/\//g,'\\').toLowerCase():'remote:'+p.remotePath;
  if(queue.some(p=>destination(p)===destination(plan)))return null;
  return [...queue,{...plan}];
}
