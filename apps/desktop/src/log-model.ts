export const MAX_LINES=2000;
export const MAX_CHARS=240000;
// Retain a bounded suffix, including a possible unfinished final line.
export function appendLog(previous:string,chunk:string,reset:boolean){
  const combined=(reset?'':previous)+chunk;
  const lines=combined.slice(-MAX_CHARS).split('\n');
  return lines.slice(-MAX_LINES).join('\n');
}
