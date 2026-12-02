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

export const EDITOR_LANGUAGES=['text','sql','json','xml','yaml','shell','ini','hl7'] as const;
export type EditorLanguage=typeof EDITOR_LANGUAGES[number];
export function detectLanguage(path:string,text:string):EditorLanguage{
  const name=path.split('/').at(-1)?.toLowerCase()??'';
  if(name.endsWith('.hl7')||name.endsWith('.hl7v2')||/^MSH\|/.test(text.trimStart()))return 'hl7';
  if(name.endsWith('.sql'))return 'sql';
  if(name.endsWith('.json'))return 'json';
  if(/\.(xml|xsd|xsl|xslt|svg)$/.test(name))return 'xml';
  if(/\.(yaml|yml)$/.test(name))return 'yaml';
  if(/\.(sh|bash)$/.test(name)||['.bashrc','.profile','.bash_profile'].includes(name)||/^#![^\n]*\b(?:bash|sh|dash)\b/.test(text))return 'shell';
  if(/\.(ini|conf|cfg|properties|service|socket|timer|mount|env)$/.test(name)||['.env','sshd_config','ssh_config','fstab','hosts'].includes(name))return 'ini';
  return 'text';
}
export function linePosition(text:string,line:number):number|null{
  if(!Number.isSafeInteger(line)||line<1)return null;
  let offset=0;
  for(let i=1;i<line;i++){
    const next=text.indexOf('\n',offset);
    if(next<0)return null;
    offset=next+1;
  }
  return offset;
}
