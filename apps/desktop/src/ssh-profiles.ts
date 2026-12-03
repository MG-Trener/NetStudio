import {invoke} from './logged-invoke';
export type SshProfile={id:string;name:string;host:string;port:number;username:string;fingerprint:string;rememberPassword:boolean;authMethod:'password'|'key'};
export type NewProfile={name:string;host:string;port:number;username:string;fingerprint:string;verified:boolean;rememberPassword:boolean;authMethod?:'password'|'key';password:string|null};
export type PasswordMode='keep'|'replace'|'remove';
export const profileApi={
  list:()=>invoke<SshProfile[]>('ssh_profiles_list'),
  create:(request:NewProfile)=>invoke<SshProfile>('ssh_profile_create',{request}),
  update:(id:string,label:string,mode:PasswordMode,authMethod:'password'|'key',password:string|null)=>invoke<SshProfile>('ssh_profile_update',{id,label,mode,authMethod,password}),
  remove:(id:string)=>invoke<void>('ssh_profile_delete',{id})
};
