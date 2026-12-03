export type Cell=string|number|null;
export type Sort={column:number;direction:'asc'|'desc'};
const missing=(value:Cell)=>value===null||value==='';
export function sortedRows(rows:readonly (readonly Cell[])[],sort:Sort|null){
  if(!sort)return rows.map((cells,index)=>({cells,index}));
  const collator=new Intl.Collator(undefined,{numeric:true,sensitivity:'base'});
  return rows.map((cells,index)=>({cells,index})).sort((a,b)=>{
    const x=a.cells[sort.column]??null,y=b.cells[sort.column]??null;
    if(missing(x)||missing(y))return Number(missing(x))-Number(missing(y))||a.index-b.index;
    const c=typeof x==='number'&&typeof y==='number'?x-y:collator.compare(String(x),String(y));
    return (sort.direction==='asc'?c:-c)||a.index-b.index;
  });
}
// For table copying only: keep numeric values numeric, flatten embedded line
// breaks/tabs, and prevent untrusted text being interpreted as a formula.
export function tableTsv(headers:readonly string[],rows:readonly (readonly Cell[])[]):string{
  const field=(value:Cell)=>{
    if(value===null)return '';
    if(typeof value==='number')return String(value);
    const clean=value.replace(/[\t\r\n]/g,' ');
    return /^\s*[=+@-]/.test(clean)?"'"+clean:clean;
  };
  return [headers,...rows].map(row=>row.map(field).join('\t')).join('\r\n');
}
