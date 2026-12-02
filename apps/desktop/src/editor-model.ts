export function changedLines(original:string,draft:string){
  const a=original.split('\n'),b=draft.split('\n');
  let prefix=0;
  while(prefix<a.length&&prefix<b.length&&a[prefix]===b[prefix])prefix++;
  let suffix=0;
  while(suffix<a.length-prefix&&suffix<b.length-prefix&&a[a.length-1-suffix]===b[b.length-1-suffix])suffix++;
  return {start:prefix+1,removed:a.slice(prefix,a.length-suffix),added:b.slice(prefix,b.length-suffix)};
}
export function replaceLiteral(text:string,query:string,replacement:string){
  if(!query)return text;
  return text.split(query).join(replacement);
}
export function nextMatch(text:string,query:string,from:number){
  if(!query)return -1;
  const index=text.indexOf(query,from);
  return index>=0?index:text.indexOf(query);
}
