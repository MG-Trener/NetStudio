import {readFileSync} from 'node:fs';
const root=new URL('../../../',import.meta.url);
const read=path=>readFileSync(new URL(path,root),'utf8');
const json=path=>JSON.parse(read(path)).version;
const expected=json('package.json');
const mismatches=[];
function check(label,value){if(value!==expected)mismatches.push(label+': '+String(value));}
if(typeof expected!=='string'||!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(expected))throw Error('Expected numeric SemVer X.Y.Z');
check('desktop npm',json('apps/desktop/package.json'));
check('Tauri',json('apps/desktop/src-tauri/tauri.conf.json'));
check('workspace',read('Cargo.toml').match(/\[workspace\.package\]\s*version\s*=\s*"([^"]+)"/)?.[1]);
check('UI',read('apps/desktop/src/app-version.ts').match(/APP_VERSION\s*=\s*'([^']+)'/)?.[1]);
const members=['application','core','desktop','net-helper','platform','storage'];
const lock=read('Cargo.lock');
for(const member of members){
 const versions=[...lock.matchAll(new RegExp('\\[\\[package\\]\\]\\s*name = "netstudio-'+member+'"\\s*version = "([^"]+)"','g'))];
 check('Cargo.lock netstudio-'+member,versions.length===1?versions[0][1]:'missing or duplicate');
}
if(!read('CHANGELOG.md').includes('## ['+expected+']'))mismatches.push('CHANGELOG missing version '+expected);
if(mismatches.length)throw Error('Version mismatch: '+mismatches.join('; '));
console.log('NetStudio '+expected+' - versions consistent');
