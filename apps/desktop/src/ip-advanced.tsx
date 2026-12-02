import {useState} from 'react';
import {invoke} from '@tauri-apps/api/core';
import {errorText} from './ipc';
type Props={cidr:string;ready:boolean;tr:(ru:string,en:string)=>string};
type Compare={sameFamily:boolean;overlaps:boolean;firstContainsSecond:boolean;secondContainsFirst:boolean};
type Subnets={total:string;items:string[];truncated:boolean};
type Result={kind:'compare';value:Compare}|{kind:'contains';value:boolean}|{kind:'split';value:Subnets};
export function IpAdvanced({cidr,ready,tr}:Props){
  const [operation,setOperation]=useState<Result['kind']>('compare');
  const [other,setOther]=useState('');
  const [prefix,setPrefix]=useState('26');
  const [result,setResult]=useState<Result|null>(null);
  const [error,setError]=useState('');
  const [pending,setPending]=useState(false);
  const yes=(value:boolean)=>value?tr('Да','Yes'):tr('Нет','No');
  async function run(){
    setPending(true);setResult(null);setError('');
    try{
      if(operation==='compare')setResult({kind:'compare',value:await invoke<Compare>('ip_compare',{first:cidr,second:other.trim()})});
      else if(operation==='contains')setResult({kind:'contains',value:await invoke<boolean>('ip_contains',{cidr,address:other.trim()})});
      else {
        const value=Number(prefix);
        if(!/^\d{1,3}$/.test(prefix)||!Number.isInteger(value)||value>128)throw new Error(tr('Некорректный префикс','Invalid prefix'));
        setResult({kind:'split',value:await invoke<Subnets>('ip_split',{cidr,prefix:value})});
      }
    }catch(e){setError(errorText(e));}finally{setPending(false);}
  }
  return <div className="advanced-ip"><h2>{tr('Операции с подсетями','Subnet operations')}</h2>
    <form className="scan-form" onSubmit={e=>{e.preventDefault();void run();}}>
      <label>{tr('Операция','Operation')}<select disabled={pending} value={operation} onChange={e=>{setOperation(e.target.value as Result['kind']);setResult(null);setOther('');setError('');}}>
        <option value="compare">{tr('Сравнить подсети','Compare subnets')}</option><option value="contains">{tr('Проверить принадлежность IP','Check IP membership')}</option><option value="split">{tr('Разбить подсеть','Split subnet')}</option>
      </select></label>
      {operation==='split'?<label>{tr('Новый префикс','New prefix')}<input inputMode="numeric" value={prefix} required maxLength={3} disabled={pending} onChange={e=>{setPrefix(e.target.value);setResult(null);}}/></label>:<label>{operation==='compare'?tr('Вторая подсеть','Second subnet'):tr('Проверяемый IP','IP to check')}<input value={other} required maxLength={128} disabled={pending} spellCheck={false} placeholder={operation==='compare'?'192.168.50.128/25':'192.168.50.20'} onChange={e=>{setOther(e.target.value);setResult(null);}}/></label>}
      <button className="primary" disabled={!ready||pending}>{tr('Выполнить','Run')}</button>
    </form>
    {error&&<p className="error" role="alert">{error}</p>}
    {result?.kind==='compare'&&<dl className="results">{Object.entries({[tr('Одинаковая версия IP','Same IP family')]:result.value.sameFamily,[tr('Пересекаются','Overlap')]:result.value.overlaps,[tr('Первая включает вторую','First contains second')]:result.value.firstContainsSecond,[tr('Вторая включает первую','Second contains first')]:result.value.secondContainsFirst}).map(([key,value])=><div key={key}><dt>{key}</dt><dd>{yes(value)}</dd></div>)}</dl>}
    {result?.kind==='contains'&&<p role="status">{tr('IP принадлежит подсети:','IP belongs to subnet:')} <strong>{yes(result.value)}</strong></p>}
    {result?.kind==='split'&&<><p>{tr('Всего подсетей:','Total subnets:')} <strong className="mono">{result.value.total}</strong></p>{result.value.truncated&&<p className="muted">{tr('Показаны только первые 256 подсетей.','Only the first 256 subnets are shown.')}</p>}<div className="table-scroll"><table><thead><tr><th>#</th><th>CIDR</th></tr></thead><tbody>{result.value.items.map((item,i)=><tr key={item}><td>{i+1}</td><td className="mono">{item}</td></tr>)}</tbody></table></div></>}
  </div>;
}
