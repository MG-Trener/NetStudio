import {describe,it,expect} from 'vitest';
import {observedKey,validEndpoint,knownKey,sshError} from './ssh-connect-model';
import type {SshProfile} from './ssh-profiles';
const profile:SshProfile={id:'fixture',name:'Debian',host:'192.168.50.3',port:2222,username:'tester',fingerprint:'SHA256:fixture',rememberPassword:false,authMethod:'password'};
describe('SSH connection form',()=>{
  it('uses fixed diagnostic messages for invalid key and rejected key authentication',()=>{
    const tr=(_ru:string,en:string)=>en;
    expect(sshError({code:'private_key',message:'synthetic secret'},tr,()=> 'fallback')).toContain('OpenSSH or PEM');
    expect(sshError({code:'key_authentication',message:'synthetic secret'},tr,()=> 'fallback')).not.toContain('synthetic secret');
  });
  it('reports a failed second transport without claiming a successful connection',()=>{
    const tr=(_ru:string,en:string)=>en;
    expect(sshError({code:'terminal_connect'},tr,()=> 'fallback')).toContain('No connection was created');
  });
  it('binds observed key to exact endpoint',()=>{
    const key={host:profile.host,port:profile.port,fingerprint:profile.fingerprint};
    expect(observedKey(key,' 192.168.50.3 ',2222)).toBe(profile.fingerprint);
    expect(observedKey(key,profile.host,22)).toBeNull();
    expect(observedKey(key,'192.168.50.4',2222)).toBeNull();
  });
  it('supports nonstandard port, refuses invalid input',()=>{
    expect(validEndpoint(profile.host,2222)).toBe(true);
    expect(validEndpoint(profile.host,0)).toBe(false);
    expect(validEndpoint(profile.host,65536)).toBe(false);
    expect(validEndpoint('',22)).toBe(false);
  });
  it('reuses a saved exact endpoint key without silently replacing it',()=>{
    expect(knownKey([profile],profile.host,2222)).toBe(profile.fingerprint);
    expect(knownKey([profile],profile.host,22)).toBeNull();
    expect(()=>knownKey([profile,{...profile,fingerprint:'different'}],profile.host,2222)).toThrow();
  });
});
