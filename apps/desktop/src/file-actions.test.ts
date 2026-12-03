import {describe,it,expect} from 'vitest';
import {makeMutation,enqueue,MAX_QUEUE,type TransferPlan} from './file-actions';
describe('file operation plans',()=>{
  it('uses selected listing path and resets confirmation',()=>{
    expect(makeMutation('delete','/tmp',{name:'a.txt',kind:'file',size:3,modified:100})).toEqual({operation:'delete',source:'/tmp/a.txt',destination:null,expectedKind:'file',expectedSize:3,expectedModified:100,confirmed:false,deleteConfirmation:''});
    expect(makeMutation('mkdir','/',null)?.destination).toBe('/new-directory');
  });
  it('uses Windows paths for local mutation',()=>{
    expect(makeMutation('mkdir','C:\\',null,'local')?.destination).toBe('C:\\new-directory');
    expect(makeMutation('delete','C:\\Temp',{name:'a.txt',kind:'file',size:3,modified:100},'local')?.source).toBe('C:\\Temp\\a.txt');
  });
  it('rejects conflicting remote destinations',()=>{
    const p:TransferPlan={direction:'remote_copy',localPath:'',remotePath:'/tmp/b',remoteSource:'/tmp/a'};
    expect(enqueue([p],p)).toBeNull();
    expect(enqueue([p],{...p,remoteSource:'/tmp/c'})).toBeNull();
    expect(enqueue([p],{...p,remoteSource:'/tmp/c',remotePath:'/tmp/d'})).toHaveLength(2);
  });
  it('rejects Windows destination collisions regardless of source',()=>{
    const plan:TransferPlan={direction:'download',localPath:'C:\\Lab\\A.txt',remotePath:'/first'};
    expect(enqueue([plan],{...plan,localPath:'c:/lab/a.txt',remotePath:'/second'})).toBeNull();
  });
  it('refuses symlinks and missing metadata',()=>{
    expect(makeMutation('delete','/tmp',{name:'a',kind:'symlink',size:0,modified:1})).toBeNull();
    expect(makeMutation('move','/tmp',{name:'a',kind:'file',size:1})).toBeNull();
  });
  it('caps queue and rejects duplicates without mutating input',()=>{
    const p:TransferPlan={direction:'upload',localPath:'C:\\temp\\a',remotePath:'/tmp/a'};
    expect(enqueue([p],p)).toBeNull();
    expect(enqueue(Array.from({length:MAX_QUEUE},(_,i)=>({...p,remotePath:'/tmp/'+i})),p)).toBeNull();
    const first:TransferPlan[]=[];
    expect(enqueue(first,p)).toEqual([p]);
    expect(first).toEqual([]);
  });
});

describe('recursive transfer queue',()=>{
  it('preserves explicit recursive selection and rejects duplicate directory plans',()=>{
    const plan={direction:'upload' as const,localPath:'C:\\test',remotePath:'/tmp/test',recursive:true};
    expect(enqueue([],plan)).toEqual([plan]);
    expect(enqueue([plan],{...plan})).toBeNull();
  });
});

describe('manual download resume',()=>{
  it('refuses queue insertion for resumable plans',()=>{
    const plan:TransferPlan={direction:'download',localPath:'C:\\fixture\\file',remotePath:'/tmp/file',resumable:true};
    expect(enqueue([],plan)).toBeNull();
    expect(enqueue([],{...plan,resumeFrom:'.netstudio-resume-fixture.part'})).toBeNull();
    expect(enqueue([],{...plan,resumable:false})).not.toBeNull();
  });
});
