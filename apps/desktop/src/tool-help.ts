import type {PanelId} from './layout';
const help:Record<PanelId,[string,string]>={
 scan:['Поиск устройств в подсети и проверка доступности TCP-портов указанных IP.','Discover devices in a subnet and check reachable TCP ports on selected IPs.'],
 packet:['Открытие PCAP/PCAPNG/ETL, анализ TCP-потоков и сообщений HL7/ASTM. Запуск захвата пока недоступен.','Open PCAP/PCAPNG/ETL, inspect TCP streams and HL7/ASTM. Live capture is not enabled yet.'],
 remote:['SSH-терминал, сохранённые подключения, файловый менеджер SFTP и администрирование Debian.','SSH terminal, saved connections, SFTP file manager and Debian administration.'],
 ftp:['FTP/FTPS: сохранённые сайты, просмотр файлов, загрузка и скачивание, очередь передачи.','FTP/FTPS: saved sites, browse, upload and download files, transfer queue.'],
 protocol:['Планируемая студия обмена TCP/UDP, COM, HL7 и ASTM.','Planned TCP/UDP, serial, HL7 and ASTM exchange studio.'],
 api:['Планируемый инструмент запросов HTTP/REST и коллекций API.','Planned HTTP/REST request and API collection tool.'],
 diagnostics:['Сетевые адаптеры, маршруты, соседние устройства, локальные сокеты и Netstat.','Network adapters, routes, neighbor cache, local sockets and Netstat.'],
 monitor:['Планируемый мониторинг доступности и сетевых показателей.','Planned availability and network metrics monitoring.'],
 database:['Планируемый клиент PostgreSQL, MySQL и MSSQL.','Planned PostgreSQL, MySQL and MSSQL client.'],
 ping:['Проверка доступности адреса по ICMP и измерение задержки.','Check ICMP reachability and round-trip latency.'],
 adapt:['Анализ локальных адаптеров и расчёт подходящей подсети без изменения настроек.','Inspect local adapters and plan a matching subnet without changing settings.'],
 ip:['Расчёт маски, границ подсети и диапазона IPv4/IPv6.','Calculate subnet mask, boundaries and IPv4/IPv6 address ranges.'],
 dns:['Разрешение доменного имени в IP и обратный поиск PTR.','Resolve a hostname to IP addresses and reverse PTR lookup.'],
 trace:['Определение промежуточных узлов маршрута к выбранному IP.','Identify intermediate routing hops to a selected IP.'],
 whois:['Просмотр регистрационных данных IP или домена по RDAP/WHOIS.','Inspect IP or domain registration information via RDAP/WHOIS.'],
 speed:['Одноразовый TCP-тест LAN между двумя экземплярами NetStudio.','One-shot LAN TCP benchmark between two NetStudio instances.'],
 firewall:['Просмотр профилей и правил брандмауэра, подготовка изменений без применения.','Inspect firewall profiles and rules; prepare changes without applying them.'],
 pktmon:['Состояние Pktmon, компоненты и фильтры; анализ сохранённых захватов.','Pktmon status, components and filters; inspect saved captures.'],
 netstat:['Просмотр локальных TCP/UDP-соединений и слушающих портов.','Inspect local TCP/UDP sockets and listening ports.'],
 profiles:['Управление сохранёнными SSH-подключениями внутри Remote Manager.','Manage saved SSH connections inside Remote Manager.'],
 sftp:['Передача файлов через SSH внутри Remote Manager.','Transfer files over SSH inside Remote Manager.'],
 logs:['Локальный технический журнал для поиска ошибок приложения.','Local technical diagnostic log for troubleshooting application errors.']
};
export function toolHelp(id:PanelId,locale:string){return help[id][locale==='ru'?0:1];}
