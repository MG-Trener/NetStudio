import type {SshProfile} from './ssh-profiles';

export type HostKey={host:string;port:number;fingerprint:string};
export function observedKey(key:HostKey|null,host:string,port:number):string|null{
  return key&&key.host===host.trim()&&key.port===port?key.fingerprint:null;
}
export function validEndpoint(host:string,port:number):boolean{
  return !!host.trim()&&Number.isInteger(port)&&port>=1&&port<=65535;
}
export function knownKey(profiles:SshProfile[],host:string,port:number):string|null{
  const pins=[...new Set(profiles.filter(p=>p.host===host.trim()&&p.port===port).map(p=>p.fingerprint))];
  if(pins.length>1)throw new Error('Conflicting saved server keys. Select the correct saved profile.');
  return pins[0]??null;
}
export function sshError(error:unknown,tr:(ru:string,en:string)=>string,fallback:(e:unknown)=>string){
  const code=typeof error==='object'&&error!==null&&'code' in error?error.code:null;
  switch(code){
    case 'connect_refused':return tr('Сервер отклонил TCP-соединение. Проверьте порт SSH и слушающий сервис.','TCP connection refused. Check SSH port and listening service.');
    case 'connect_timeout':return tr('Истекло время TCP-подключения. Проверьте IP, порт, маршрутизацию и Firewall.','TCP connection timed out. Check IP, port, routing and firewall.');
    case 'connect':return tr('Не удалось установить TCP-соединение. Проверьте IP и порт сервера.','Cannot establish TCP connection. Check server IP and port.');
    case 'ssh':return tr('TCP подключён, но не удалось установить SSH-сеанс. Проверьте SSH-сервис и поддерживаемые алгоритмы.','TCP connected, but SSH negotiation failed. Check SSH service and supported algorithms.');
    case 'authentication':return tr('Сервер отклонил авторизацию. Проверьте логин, пароль и разрешена ли парольная авторизация SSH.','Server rejected authentication. Check username, password and SSH password authentication policy.');
    case 'private_key':return tr('Некорректный или неподдерживаемый файл приватного ключа. Выберите ключ OpenSSH или PEM размером до 64 КиБ.','Invalid or unsupported private key file. Choose an OpenSSH or PEM private key up to 64 KiB.');
    case 'key_authentication':return tr('Вход по SSH-ключу не выполнен. Проверьте парольную фразу, формат ключа и наличие соответствующего публичного ключа на сервере.','SSH key authentication failed. Check the passphrase, key format and matching public key on the server.');
    case 'host_key_mismatch':return tr('Ключ сервера изменился. Подключение остановлено до независимой проверки нового ключа.','Server key changed. Connection blocked until independent verification of the new key.');
    case 'terminal_connect':return tr('Не удалось открыть отдельное SSH-соединение для терминала. Подключение не создано. Проверьте ограничения параллельных SSH-соединений на сервере.','Could not open the independent SSH terminal connection. No connection was created. Check server limits on concurrent SSH connections.');
    case 'sftp':return tr('SSH авторизация прошла, но подсистема SFTP недоступна. Проверьте настройки SFTP на сервере.','SSH authentication succeeded, but SFTP subsystem is unavailable. Check server SFTP configuration.');
    case 'credential':return tr('Не удалось использовать диспетчер учётных данных Windows. Проверьте сохранённый пароль или введите его вручную.','Windows Credential Manager failed. Check saved password or enter it manually.');
    default:return fallback(error);
  }
}
