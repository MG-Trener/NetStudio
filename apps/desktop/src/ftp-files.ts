export type LocalEntry={name:string;path:string;kind:string;size:number|null;modified:number|null};
export type LocalListing={path:string;parent:string|null;rows:LocalEntry[];truncated:boolean;skipped:number};
export const FTP_FILE_LIMIT=1024*1024*1024;
export function safeDownloadName(name:string):boolean{
  if(!name||name==='.'||name==='..'||/[<>:"/\\|?*\x00-\x1f\x7f]/.test(name)||/[. ]$/.test(name))return false;
  const stem=name.split('.')[0].trimEnd().toUpperCase();
  return !/^(CON|PRN|AUX|NUL|CONIN\$|CONOUT\$|(?:COM|LPT)[1-9¹²³])$/.test(stem);
}
export function downloadPath(directory:string,name:string):string|null{
  if(!safeDownloadName(name)||!directory)return null;
  const result=directory.replace(/[\\/]+$/,'')+'\\'+name;
  return result.length<=4096?result:null;
}
export function uploadable(row:LocalEntry|null):row is LocalEntry&{size:number;modified:number}{
  return !!row&&row.kind==='file'&&row.size!==null&&Number.isSafeInteger(row.size)&&row.size>=0&&row.size<=FTP_FILE_LIMIT&&row.modified!==null&&Number.isSafeInteger(row.modified)&&row.modified>=0;
}
export function fileSize(n:number|null){
  return n===null?'—':n<1024?n+' B':n<1048576?(n/1024).toFixed(1)+' KiB':(n/1048576).toFixed(2)+' MiB';
}
