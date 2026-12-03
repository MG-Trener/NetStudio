import type {PanelId} from './layout';
export const panels:Record<PanelId,{en:string;ru:string;symbol:string;stage:string;detail:string;detailRu:string}> = {
  logs:{en:'Diagnostic report',ru:'Диагностический отчёт',symbol:'≡',stage:'DEV',detail:'Local diagnostic log',detailRu:'Локальный журнал диагностики'},
  firewall:{en:'Firewall Manager',ru:'Брандмауэр',symbol:'▣',stage:'E3',detail:'Active policy and rule proposals',detailRu:'Профили, правила и планы'},
  adapt:{en:'Network Auto-Adapt',ru:'Адаптация сети',symbol:'⇆',stage:'E3',detail:'Adapter inventory, passive discovery and subnet planning',detailRu:'Поиск устройств и подбор подсети'},
  scan:{en:'Network and port scanner',ru:'Сканер сети и портов',symbol:'◎',stage:'E1',detail:'Check reachable TCP ports on selected addresses',detailRu:'Проверка доступных TCP-портов на выбранных адресах'},
  ip:{en:'IP Calculator',ru:'IP-калькулятор',symbol:'▦',stage:'E1',detail:'Calculate subnet boundaries and address ranges',detailRu:'Расчёт маски, границ подсети и диапазона IP'},
  packet:{en:'Packet Analyzer',ru:'Анализ пакетов',symbol:'≋',stage:'E4',detail:'Offline packet capture analysis',detailRu:'Анализ сохранённых сетевых пакетов'},
  remote:{en:'Remote Manager',ru:'Удалённое управление',symbol:'›_',stage:'E2',detail:'SSH terminal and remote files',detailRu:'SSH-терминал и удалённые файлы'},
  ftp:{en:'FTP Client',ru:'FTP-клиент',symbol:'⇅',stage:'E2',detail:'FTP/FTPS connection and file transfer',detailRu:'FTP/FTPS-подключение и передача файлов'},
  protocol:{en:'Protocol Studio',ru:'Протоколы',symbol:'⇄',stage:'E5–E6',detail:'TCP/UDP, COM, HL7, ASTM',detailRu:'TCP/UDP, COM, HL7, ASTM'},
  api:{en:'API Studio',ru:'API',symbol:'{}',stage:'E5–E6',detail:'HTTP, REST, collections',detailRu:'HTTP, REST, коллекции'},
  diagnostics:{en:'System Diagnostics',ru:'Диагностика',symbol:'▣',stage:'E1–E3',detail:'Interfaces, local sockets, routes and neighbor cache',detailRu:'Адаптеры, локальные соединения, маршруты и соседи'},
  monitor:{en:'Network Monitor',ru:'Мониторинг',symbol:'⌁',stage:'E5',detail:'Availability and metrics',detailRu:'Доступность и метрики'},
  database:{en:'Database Studio',ru:'Базы данных',symbol:'▤',stage:'E7',detail:'PostgreSQL, MySQL, MSSQL',detailRu:'PostgreSQL, MySQL, MSSQL'},
  ping:{en:'Ping',ru:'Пинг',symbol:'›_',stage:'E1',detail:'ICMP diagnostics',detailRu:'ICMP-диагностика'},
  trace:{en:'Traceroute',ru:'Трассировка',symbol:'⇢',stage:'E1',detail:'Find intermediate routers and network routing issues',detailRu:'Путь до IP через маршрутизаторы; поиск проблем маршрутизации'},
  dns:{en:'DNS Lookup',ru:'DNS Lookup',symbol:'◎',stage:'E1',detail:'A / AAAA / PTR',detailRu:'A / AAAA / PTR'},
  whois:{en:'WHOIS / RDAP',ru:'WHOIS / RDAP',symbol:'◎',stage:'E1',detail:'Registration data',detailRu:'Регистрационные данные'},
  speed:{en:'Speed Test',ru:'Speed Test',symbol:'◴',stage:'E5',detail:'Local throughput',detailRu:'Локальная пропускная способность'},
  netstat:{en:'Netstat',ru:'Netstat',symbol:'☷',stage:'E1',detail:'Local connections',detailRu:'Локальные соединения'},
  pktmon:{en:'Pktmon',ru:'Pktmon',symbol:'≋',stage:'E4',detail:'Windows native capture',detailRu:'Штатный захват Windows'},
  profiles:{en:'Connection settings',ru:'Настройки подключений',symbol:'⚙',stage:'E2',detail:'Saved SSH sessions',detailRu:'Сохранённые SSH-подключения'},
  sftp:{en:'SFTP',ru:'SFTP',symbol:'▱',stage:'E2',detail:'Remote file manager',detailRu:'Удалённый файловый менеджер'},
};
export const moduleOrder:PanelId[]=['scan','packet','remote','ftp','protocol','api','diagnostics','monitor','database'];
export const quickOrder:PanelId[]=['ping','adapt','trace','whois','speed','firewall'];
// One navigation entry per canonical workspace. Unimplemented tools remain
// explicitly labeled planned; the approved reference is a visual direction.
export const navigationGroups: {id:string;ru:string;en:string;tools:PanelId[]}[] = [
  {id:'network',ru:'Сеть',en:'Network',tools:['scan','adapt','ping','trace','whois','speed']},
  {id:'remote',ru:'Удалённый доступ',en:'Remote access',tools:['remote','ftp']},
  {id:'integration',ru:'Интеграция',en:'Integration',tools:['packet','protocol','api']},
  {id:'system',ru:'Система',en:'System',tools:['diagnostics','firewall','monitor','database']},
];
export const implementedPanels:PanelId[]=['scan','ip','ping','diagnostics','netstat','dns','whois','trace','remote','ftp','profiles','adapt','firewall','logs','packet','pktmon','speed'];

// Aliases launch a canonical workspace; they never create another mounted tool.
export function canonicalPanel(id:PanelId):PanelId{
  if(id==='sftp'||id==='profiles')return 'remote';
  if(id==='netstat')return 'diagnostics';
  if(id==='pktmon')return 'packet';
  return id;
}
export type PanelReadiness='source'|'partial'|'planned';
export function panelReadiness(id:PanelId):PanelReadiness{
  const canonical=canonicalPanel(id);
  if(!implementedPanels.includes(canonical))return 'planned';
  if(['adapt','firewall','packet','whois','speed'].includes(canonical))return 'partial';
  return 'source';
}
