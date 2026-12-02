# NetStudio — техническое задание и мастер-промт для Codex

**Версия:** 1.0 · **Дата:** 01.12.2026 · **Статус:** проект требований, готовый для поэтапной реализации

> Рабочее название NetStudio не утверждено и не проверено на товарные знаки. Этот документ можно поместить в корень репозитория как `SPEC.md` или передать Codex целиком. Все требования ниже относятся к собственным либо явно разрешённым сетям, серверам и оборудованию.

## 0. Роль Codex и правила работы

Ты — ведущий архитектор и senior Rust/Tauri-разработчик, отвечающий за реализацию desktop-продукта NetStudio. Создай независимый от Npcap набор инженерных сетевых инструментов для Windows и Linux, пригодный для эксплуатации без доступа к интернету. Используй этот документ как источник требований, но не считай неподтверждённые возможности ОС уже реализованными.

**Не пытайся реализовать весь продукт одним большим изменением.** Сначала обследуй текущий репозиторий, сохрани существующий код, определи ОС сборки, зависимости и исходное состояние тестов. Если репозиторий пуст, создай основу. Затем реализуй вертикальные срезы по этапам §14. Каждый этап должен иметь реальную функциональность, тесты и воспроизводимую сборку. Запрещено объявлять готовыми заглушки, демонстрационные данные или непроверенные платформенные функции.

Перед изменениями создай `AGENTS.md`, `docs/architecture.md`, `docs/roadmap.md`, `docs/platform-matrix.md`, `docs/security.md`, `docs/testing.md`, `docs/decisions/`, `docs/licensing.md`. Веди список требований по ID из этого документа и статус `planned / in_progress / implemented / verified / blocked`. При конфликте требований зафиксируй решение ADR и предложи минимально рискованный вариант. Не изменяй стек без обоснования. Не добавляй облачный backend, платную зависимость, обязательную авторизацию, телеметрию или Npcap.

Для каждого рабочего сеанса: (1) прочитай инструкции и текущий статус; (2) сформулируй короткий план; (3) реализуй один логичный срез; (4) запусти доступные проверки; (5) обнови документацию и матрицу; (6) сообщи изменённые файлы, фактические команды/результаты тестов, известные ограничения и следующий шаг. Не выдавай сборку на одной ОС за проверку другой. Не проводи реальные разрушительные изменения сети/Firewall/БД на машине разработчика; используй VM/контейнеры/моки и специально выделенные стенды. Не публикуй, не деплой и не коммить секреты; не выполняй действия с репозиторием за пределами явно порученного объёма.

## 1. Продукт и границы

NetStudio — локальное рабочее место сетевого инженера, администратора и инженера интеграций. Пользователь открывает один проект клиента, выбирает сервер или устройство и переходит от обнаружения до SSH, файлов, сетевого захвата, тестов протокола, REST API и диагностики БД. Целевая аудитория: IT-поддержка, интеграторы, лаборатории, промышленные системы. Особый сценарий: Debian-сервер ЛИС, анализатор с неизвестным IP в изолированной Ethernet-сети, обмен HL7/ASTM через TCP или последовательный порт.

Продукт не является IDS/IPS, VPN, антивирусом, exploit-сканером, полноценной СУБД/IDE или точной копией Wireshark/Nmap. Не реализовывать скрытый захват, обход авторизации, подбор паролей, эксплуатацию уязвимостей, подмену трафика и автоматическое изменение чужих устройств. Сканирование — только явно выбранных разрешённых целей; мониторинг — только настроенных ресурсов. Никаких фоновых сетевых действий без понятного пользователю задания.

### 1.1. Обязательные исходные требования и трассируемость

| ID | Требование | Модуль/этап |
|---|---|---|
| R01 | Терминал, ping и непрерывная проверка задержки | Remote / Monitor, E1–E2 |
| R02 | Двухпанельный файловый менеджер Debian: просмотр, поиск, редактор, копирование | Remote, E2 |
| R03 | Поиск доступной сети, подбор IP и безопасная настройка адаптера | Discovery / Diagnostics, E3 |
| R04 | Upload/download локальный ПК ↔ Debian | Remote, E2 |
| R05 | Сканирование одного/нескольких портов, управление правилами и состоянием Firewall | Discovery / Diagnostics, E1/E3 |
| R06 | SSH Client | Remote, E2 |
| R07 | SFTP Client | Remote, E2 |
| R08 | IP Calculator IPv4/IPv6 | Discovery, E1 |
| R09 | WHOIS/RDAP с честным offline-режимом | Discovery, E1 |
| R10 | Speed Test локальный и опциональный внешний | Monitor, E5 |
| R11 | Netstat / соединения и владельцы портов | Diagnostics, E1 |
| R12 | Pktmon на Windows; Linux native capture, без Npcap | Packet Analyzer, E4 |
| R13 | Rust + Tauri 2 + React + Tokio + SQLite | Все |
| R14 | Автономность и поддержка Windows/Linux | Все |
| R15 | Все восемь модулей и единый workspace | E0–E7 |

### 1.2. Реалистичные ограничения

- Автономность: приложение устанавливается и запускается без интернета при наличии полного offline-пакета и необходимых системных компонентов. Работа по локальной сети, SSH/SFTP/БД и локальный Speed Test не требуют внешнего интернета, но требуют доступного целевого ресурса. WHOIS/RDAP, внешняя проверка скорости и публичный DNS требуют связи с соответствующим сервером; офлайн доступны кэш, локальные DNS/ресурсы и ручной импорт. Не показывать выдуманные результаты.
- Windows Pktmon — штатный механизм, не универсальный libpcap API. Реальный live-захват и пакетные данные зависят от версии/режима. ETL→PCAPNG является гарантируемым целевым сценарием только на проверенных сборках с поддержкой команды. Live-таблицу предоставлять лишь при подтверждённом структурированном источнике, иначе честно обозначить режим записи и анализа после остановки. Не имитировать streaming перезапуском захвата. Linux AF_PACKET требует CAP_NET_RAW; управление сетью требует иных прав. Не обещать полный паритет.
- Своего драйвера Windows в первой версии нет. Если потребуется, выделить отдельный проект NDIS/WFP с аудитом, подписью и тестами; не включать скрытой зависимостью Npcap/libpcap-for-Windows.
- Пассивное обнаружение неизвестной подсети возможно только при наличии наблюдаемого трафика; ARP/LLDP/DHCP не гарантируют обнаружение маски. Сеть может быть бесшумной, изолированной VLAN, Wi-Fi с client isolation. Топология — наблюдаемая/предполагаемая, а не достоверная физическая карта.
- Открытый порт зависит от точки проверки, слушающего приложения, bind, маршрута, NAT, Firewall и политики. Добавление разрешающего правила не создаёт слушателя и не гарантирует доступность.
- TLS/SSH содержимое не расшифровывается автоматически. Сетевой захват может содержать персональные данные, поэтому ограничение хранения и явный запуск обязательны.

## 2. Платформы и стек

Целевая desktop-платформа MVP: Windows 11 x64 и Debian 13 x64 с поддерживаемым WebKitGTK; дополнительная цель Windows 10 22H2 (только при наличии поддержки окружения; не обещать безопасность EOL ОС), Debian 12/Ubuntu 24.04 после тестов. Удалённые SSH/SFTP цели: Debian 11/12/13, другие Linux с OpenSSH при проверке совместимости. Debian 11 как desktop-host не гарантируется из-за требований WebKitGTK. ARM64, macOS и Windows Server desktop — отдельные задачи. Для каждой функции проверять наличие API/утилит и прав при запуске, а не только название ОС.

| Слой | Решение |
|---|---|
| Backend | Rust stable, Cargo workspace, edition по совместимости выбранного toolchain |
| Desktop | Tauri 2, локальные assets, Tauri capabilities, системный webview |
| UI | React + TypeScript strict, Vite, xterm.js, Monaco Editor (локальные workers), TanStack Table/Virtual; графики — локальная библиотека |
| Async | Tokio, tokio-util CancellationToken, bounded mpsc, Semaphore, tracing |
| Local DB | SQLite через SQLx sqlite (или обоснованно rusqlite в blocking worker); миграции, WAL, foreign_keys, busy_timeout |
| SSH/SFTP | russh + russh-sftp; проверить совместимость, алгоритмы и host key verification |
| HTTP/API | reqwest + rustls, serde_json, безопасный XML parser, WebSocket tokio-tungstenite |
| OS | Windows windows crate/системные API, PowerShell адаптер при необходимости; Linux rtnetlink, nix/socket2, NetworkManager D-Bus при наличии |
| Protocol | bytes, tokio-util codecs, tokio-serial/serialport, Modbus/MQTT библиотеки после аудита |
| Packet | собственный интерфейс capture, etherparse/pcap-file или эквивалент после аудита; Pktmon CLI/проверенный ETW API; Linux AF_PACKET |
| Database | SQLx PostgreSQL/MySQL, отдельный проверенный TDS-драйвер для SQL Server; SQLx не поддерживает MSSQL в современных версиях |
| Secrets | ОС-хранилище (Credential Manager/Secret Service через проверенный адаптер), при отсутствии — session-only или явно выбранный шифрованный vault |
| QA | cargo fmt/clippy/test, TS typecheck/lint, Vitest, Playwright для UI с mock IPC; нативные smoke-тесты на обеих ОС |

Имена crates — кандидаты, а не распоряжение ставить непроверенную последнюю версию. Codex обязан проверить актуальный MSRV, лицензии, безопасность, поддержку, транзитивные зависимости, сборку под обе ОС. Зафиксировать версии lockfiles, rust-toolchain.toml, пакетный менеджер (предпочтительно pnpm) и документацию. Не внедрять crypto самостоятельно. Разрешительные лицензии MIT/Apache-2.0/BSD/ISC предпочтительны; иные — только после документированного согласования. Исключить Npcap SDK/DLL, WinPcap и любые обёртки, которые неявно требуют их. Linux native backend также не требует libpcap; возможность использования libpcap отдельно не нужна для MVP.

## 3. Архитектура

Модульный монолит с чёткими границами; никаких микросервисов и встроенного HTTP-сервера для UI. Rust — единственный источник истины для privileged/network операций. React не исполняет shell-команды и не подключается к БД напрямую. Никаких произвольных bridge API вроде `run_as_admin(command: string)`.

```mermaid
flowchart TD
  UI[React UI: 8 modules] --> IPC[Tauri typed commands / channels]
  IPC --> APP[Application services / Job Manager]
  APP --> CORE[Domain models / policies]
  APP --> STORE[SQLite / secret store]
  APP --> MOD[8 module services]
  MOD --> PORTS[Platform traits / protocol ports]
  PORTS --> WIN[Windows backend]
  PORTS --> LIN[Linux backend]
  PORTS --> REMOTE[SSH/SFTP and network clients]
  WIN --> HELPER[Scoped privileged helper]
  LIN --> HELPER
  APP --> FS[Local capture / log / export storage]
```

Разделение: domain (чистые модели и правила), application (use cases, orchestration), infrastructure (OS, DB, protocol adapters), desktop (IPC), UI. Каждый модуль получает зависимости через интерфейсы; не импортирует Tauri из domain. Сетевые операции выполняются в Rust, блокирующие — через `spawn_blocking` с лимитом, потоковые — через bounded channels. Обмен между модулями — через ID сущностей/типизированные сервисы, без циклических зависимостей.

### 3.1. Структура репозитория

```text
netstudio/
  AGENTS.md                 # инструкции Codex
  SPEC.md                   # этот документ
  Cargo.toml / Cargo.lock / rust-toolchain.toml
  package.json / pnpm-lock.yaml
  apps/desktop/
    src/                    # React: app, features, shared, components, i18n
    src-tauri/              # Tauri bootstrap, IPC, capabilities, bundle
  crates/
    core/                   # domain, IDs, error, policy, config
    application/            # use cases, workspace, jobs, orchestration
    storage/                # SQLite, migrations, repositories, secrets interface
    platform/               # traits + windows/linux adapters
    discovery/
    packet/
    remote/
    protocol/
    api/
    diagnostics/
    monitor/
    database/
    privileged-helper/      # отдельный бинарник; узкий typed protocol
    test-support/           # fixtures, mock backends, test endpoints
  migrations/               # либо storage/migrations — один источник
  assets/                   # local OUI, schemas, icons, license notices
  docs/                     # архитектура, ADR, тесты, threat model
  scripts/                  # build, package, test, offline dependency export
  tests/                    # integration fixtures (synthetic only)
  .github/workflows/        # Windows/Linux CI
```

При необходимости сократить число crates на E0, сохранив независимые границы; создавать новые по мере реализации, а не десятки пустых пакетов. Не дублировать migrations или UI. Установить именование пакетов `netstudio-*`.

### 3.2. Контракты и обработка задач

Определи `PlatformCapabilities`, `NetworkInterface`, `Host`, `Endpoint`, `PortProbe`, `JobId`, `JobState`, `PacketRecord`, `CaptureSession`, `SessionId`, `FirewallChangePlan`, `NetworkChangePlan`, `SecretRef`, `AuditEvent`, `ErrorDto`. IP/порты — типы с валидацией, время UTC с отображением локальной зоны, идентификаторы UUID/ULID. Не передавать raw binary мегабайтами через JSON. Для больших данных — файлы, paging или контролируемые batch channels. Ошибки структурированы (`code`, `message`, `details_safe`, `retryable`); категории validation/unsupported/permission/timeout/conflict/io/auth/cancelled. Секреты исключены из Debug/логов.

Пример контракта (уточнить конкретную сигнатуру в ADR):

```rust
pub enum JobState { Queued, Running, Cancelling, Completed, Failed, Cancelled }
pub enum ProbeState { Open, Refused, Timeout, Unreachable, Unknown }
pub enum CaptureMode { Live, FileOnly, Unsupported }
// Backend trait names: InterfaceProvider, PortScanner, CaptureBackend,
// RemoteSession, FirewallProvider, NetworkConfigurator, SecretStore.
```

Tauri commands (минимально необходимый набор, не монолитный execute):

| Область | Команды |
|---|---|
| Workspace | workspace_list/create/update, capability_get, settings_get/update |
| Jobs | job_start конкретного типа, job_list/get/cancel, job_subscribe |
| Discovery | interfaces_list, ping_start, discovery_start, port_scan_start, ip_calculate, whois_query |
| Network changes | network_plan, network_apply, network_confirm, network_rollback |
| Remote | ssh_connect/disconnect, terminal_write/resize, sftp_list/stat, transfer_start, remote_search, file_read/save |
| Packet | capture_capabilities, capture_start/stop, capture_import, packet_page, stream_get, capture_export |
| Protocol/API | protocol_session_start/send/stop, api_request_run, collection CRUD |
| Diagnostics | diag_snapshot, connections_list, firewall_plan/apply/rollback |
| Monitor | monitor CRUD/start/stop, monitor_series, speed_test_start |
| Database | db_connect/disconnect, db_query_start/cancel, db_diagnostics |

Типы TS генерировать или синхронизировать с Rust через проверяемую схему. Streaming событий: job ID, seq, timestamp, type, batch/progress/error; при reconnect UI запрашивает snapshot. Никакого бесконечного event flood: 5–10 обновлений UI/сек как стартовый бюджет, backpressure и счётчики drop. Job manager ограничивает одновременные операции, обеспечивает таймаут, cancellation, уборку дочерних процессов и восстановление статуса после crash. Изменяющие состояние задания не повторять автоматически.

## 4. Workspace и интерфейс

Один проект клиента содержит серверы, сетевые устройства, API-коллекции, профили БД, мониторинг, историю и связанные файлы. Общие данные хоста доступны из каждого модуля. Контекстное меню: «Ping», «Scan ports», «SSH», «SFTP», «Capture filtered», «API request», «Add monitor». Перенос контекста не запускает действия самопроизвольно. Несколько независимых вкладок, состояния восстановления после перезапуска без автоматического возобновления опасных операций.

- Верхняя панель: проект, текущий сетевой интерфейс/IP, статус offline/online (по фактической проверке/настройке, без скрытых запросов), кнопка создания вкладки, индикатор активных задач и прав.
- Слева: 8 модулей, дерево проектов/серверов/избранного. В центре: вкладки задач, таблицы и редакторы. Справа: опциональная карточка устройства/пакета/ответа. Снизу: панель заданий, диагностический журнал, терминал.
- Двухпанельный файловый менеджер: локальная/удалённая панели, навигация клавиатурой (F3 просмотр, F4 редактирование, F5 копирование, F7 папка, F8 удаление с подтверждением), drag/drop, контекстное меню, breadcrumb. Не копировать интерфейс/брендинг MC буквально.
- Light/dark/system, русский и английский через i18n, масштабирование, доступность с клавиатуры, видимые фокус/ошибки, редактируемые сочетания клавиш. Все иконки, шрифты, workers и UI bundles — локальные; никаких CDN.
- Таблицы: сортировка, фильтры, поиск, закрепление столбцов, виртуализация, экспорт с предупреждением о чувствительных данных. Для каждой страницы: empty/loading/error/unsupported/permission-required states. Кнопка Stop для длительных задач, понятные прогресс и таймаут. Никаких «успешно» без реального подтверждения.

## 5. Модуль Network Discovery

**ND-01. Интерфейсы и базовая диагностика (E1).** Список физических/виртуальных адаптеров, имя/index, MAC, link state, MTU, IP/prefix, DHCP, шлюз, DNS, routes при доступности. Выбор исходного интерфейса и source IP там, где ОС это позволяет. Ping с количеством/interval/timeout, loss, min/avg/max и jitter с указанной формулой. Использовать ICMP API или штатный ping через контролируемый adapter; отсутствие ICMP-ответа не считать отсутствием хоста. DNS lookup (A/AAAA/PTR), traceroute/tracert отдельным разрешённым заданием; не полагаться на английский текст вывода.

**ND-02. IP Calculator (E1).** IPv4 mask/prefix, network/broadcast, диапазон, число адресов, /31 и /32 отдельно; IPv6 prefix/network, /127 и /128, отсутствие IPv6 broadcast; split subnet, contains, overlap. Не перечислять огромное IPv6-пространство. Проверка некорректных вводов и property-based тесты границ.

**ND-03. Сканер портов (E1).** TCP connect через Tokio, одиночный адрес/порт, список, ограниченный диапазон, пользовательские профили (SSH 22, HTTP 80/443, PostgreSQL 5432, MySQL 3306, MSSQL 1433, пользовательские 2112/9507). Статусы open/refused/timeout/unreachable/unknown, RTT попытки, время, исходная точка. UDP только опциональные явно выбранные протокольные probes в поздней версии; отсутствие ответа = unknown/open|filtered, не closed. Не реализовывать stealth/decoy/spoofing или exploit probes. Определение сервиса по порту помечать как предположение; безопасный handshake только явным выбором. Ограничить targets/concurrency/rate: стартовые 256 хостов, 64 одновременных connect, таймаут 1–3 с, отдельное подтверждение расширения. Не сканировать интернет-диапазоны по умолчанию.

**ND-04. Обнаружение устройств (E3).** Список соседей ARP/NDP, наблюдение ARP/DHCP/LLDP при наличии capture, разрешённый ICMP/TCP discovery в выбранном CIDR. MAC — только доступный L2/neighbor источник; через маршрутизатор MAC цели обычно неизвестен. OUI по локальному набору IEEE после проверки прав распространения, вручную обновляемый импорт; учитывать locally administered/randomized MAC и устаревание данных. Hostname PTR/mDNS/LLMNR только opt-in по возможностям, без spoofing. Хранить first_seen/last_seen/источник/уверенность; исчезновение = не наблюдался в выбранный период, не доказательство отключения. Топология E5: связи маршрута/сегмента/LLDP с метками observed/inferred/unknown.

**ND-05. Network Auto-Adapt (E3).** Мастер: выбрать физический адаптер, snapshot конфигурации, пассивно собрать свидетельства (собственные адреса, ARP/DHCP/LLDP), показать предполагаемые подсети и confidence, ручной CIDR при неизвестной маске; предложить свободный IP без гарантии отсутствия конфликта (ARP probe/DAD при доступности), проверить конфликт, показать diff. Не менять основной uplink/шлюз/DNS автоматически; предпочтительно временный дополнительный IP на отдельном интерфейсе, только если backend поддерживает это без нарушения DHCP. Windows New-NetIPAddress может менять DHCP-поведение: проверять и не обещать безопасный alias без испытаний. Если безопасный alias невозможен — предложить ручной режим или отказ. Apply только после UAC/polkit и подтверждения. После apply — проверка маршрута, выбранного хоста и критического SSH; независимый rollback watchdog 60–120 с, подтверждение сохранения или возврат snapshot. При закрытии UI/обрыве IPC/таймауте — rollback, при ошибке — аварийная инструкция. На Linux использовать NetworkManager checkpoint, если поддержан; для ifupdown/systemd-networkd — отдельный проверенный адаптер, не редактировать системные конфиги автоматически. Не пытаться угадать все частные подсети широким сканированием.

**ND-06. WHOIS/RDAP (E1).** Запрос по IP/домену через явно включённый online mode к авторитетному сервису, отображение источника и времени; timeout/rate limit, кэш с TTL и отметкой stale, ручной импорт. Для RDAP — проверка TLS, ограничение размера и redirects. Offline без кэша: «нет доступных данных». Учитывать, что публичный WHOIS не сообщает локального владельца устройства; private/reserved IP распознавать локально.

**Приёмка:** synthetic /31,/32,/127,/128; локальный тестовый TCP listener open, закрытый порт refused, контролируемый timeout; ARP таблица с неизвестными MAC; в VM с двумя адаптерами применить временную конфигурацию и автоматически восстановить при потере связи/закрытии UI; отсутствие интернет-запросов offline.

## 6. Модуль Packet Analyzer

**PA-01. Контракт захвата (E4).** `CaptureBackend` предоставляет capability, enumerate, start(config), stop, counters, import/export и поток записей только при подтверждённой поддержке. Windows: системный `pktmon.exe`, определение функций из help/версии и проверка прав. Управление глобальным состоянием Pktmon: обнаружить активную чужую сессию/фильтры, отказаться вмешиваться; единственный владелец, собственные временные файлы, cleanup только созданных объектов. Вариант MVP: ETL запись с ограниченным размером/длительностью, stop, штатный `etl2pcap`, разбор PCAPNG. Указать, что конвертация теряет часть ETL-метаданных. Не предполагать одинаковый syntax на всех сборках. Live ETW/Pktmon — отдельный spike, доказать на Windows VM до объявления готовности. Linux: AF_PACKET, выбранный ifindex, CAP_NET_RAW только для helper, nonblocking polling, bounded buffering, счётчики kernel/app drops. Promiscuous mode opt-in и cleanup; не гарантировать чужой unicast на switched LAN, Wi-Fi monitor mode не входит в MVP.

**PA-02. Анализ (E4–E5).** Импорт PCAP/PCAPNG с ограничениями размера/длины блоков/числа записей, безопасная обработка неизвестных link types; Ethernet, VLAN, ARP, IPv4/v6, TCP, UDP, ICMP, DNS базово; IPv6 extension headers/fragmentation отмечать supported/unsupported. Запись timestamp, interface, captured/original length, layer metadata, raw payload reference. Capture filters vs display filters — отдельные поля; backend подтверждает применённые фильтры. Фильтрация IP/CIDR, порты, направления, протоколы, время, payload search локально. HEX/ASCII и разбор полей, выделение байтов, копирование выделенного участка с предупреждением. Учитывать truncation/offload, дубликаты на нескольких слоях и несовпадение timestamps.

**PA-03. TCP streams (E5).** Реконструкция двунаправленных потоков по 5-tuple/interface/session, seq wrap, out-of-order, retransmission, overlap policy, missing segment markers, FIN/RST, ограничение памяти и idle eviction; не скрывать пропуски. UDP — datagram view, без ложной stream реконструкции. Экспорт raw stream bytes, PCAP/PCAPNG, metadata CSV; не изменять оригинальный capture. Статистика протоколов, endpoints/conversations, throughput, drops. Интеграция с Protocol Studio для распознавания HL7/ASTM на синтетическом/разрешённом трафике. Не считать зашифрованные байты декодированным текстом.

**PA-04. Хранение (E4).** Файлы на диске, SQLite только metadata/index; ring/rotation, ограничения размера, длительности и свободного диска, configurable retention, user-visible location, explicit export, secure permissions. Стартовые ограничения: 256 MiB/сессия, 5 минут, 100k строк в UI с paging; изменения только по выбору пользователя. Packet capture выключен по умолчанию, запись payload — явный выбор. Stop/cancel при закрытии приложения, восстановление orphan status без удаления чужих файлов.

**Приёмка:** чистая Windows VM без Npcap → захват локального тестового HTTP/TCP обмена через Pktmon → ETL → PCAPNG → корректный просмотр; Linux VM → AF_PACKET capture локального обмена; PCAP fixture с malformed packet и TCP gaps; безопасная остановка, no orphan, лимиты работают. Live Windows — отдельный критерий, если не выполнен, режим FileOnly явно указан.

## 7. Модуль Remote Manager

**RM-01. SSH (E2).** Сохранённые профили host/port/user/auth method/group/tags; пароль session-only или vault, private key path/agent/passphrase, поддержка host key pin/known_hosts. Первый вход — fingerprint + явное доверие; смена ключа блокирует до подтверждённой проверки, нет accept-all. Терминал xterm.js через SSH PTY, resize, UTF-8, ANSI, scrollback cap, Ctrl+C/сигналы, несколько вкладок, reconnect по запросу. Local terminal отдельный (PowerShell/CMD/Windows ConPTY; bash/PTY Linux) с реальными stdout/stderr/resize, без автоматического повышения прав. Ping — также отдельная структурированная задача. SSH не должен использовать локальную командную оболочку для формирования подключения.

**RM-02. SFTP и MC-like manager (E2).** Две панели local/remote, listing lazy, sort/filter, stat/permissions/owner, symlink отображение, mkdir/rename/copy/move/delete с preview; explicit follow symlink, no recursive delete без подтверждения. Transfer queue upload/download, drag-drop, overwrite/skip/rename policies, progress/bytes/s/ETA, cancel, temp file + rename, checksum по возможности, resume только при совпадении проверяемой identity/размеров. Remote→remote copy через доступный SFTP extension или безопасное локальное streaming, не обещать atomic cross-filesystem. Не хранить пароль в профиле.

**RM-03. Файлы Debian (E2).** Просмотр text/HEX, encoding UTF-8 и выбор альтернативы, line numbers, search regex/plain, search by filename/path/content, рекурсивный поиск ограничен выбранным корнем, размером и timeout. SFTP recursive search как безопасный fallback; оптимизированный grep/find/rg — только явно разрешённая команда с безопасными аргументами и quoting, без интерполяции произвольного shell. Tail log (polling SFTP либо проверенный SSH adapter), пауза, ротация, фильтры. Monaco: edit, syntax highlighting, compare diff, unsaved warning, detect external changes по stat/hash, optional backup, write to temp+rename с preservation permissions насколько возможно. Запрет silent overwrite, обработка owner/ACL/xattrs ограничений. Привилегированные файлы не менять через обход прав; отдельное явное sudo через терминал или проверенный админ-workflow. Не применять системные конфиги автоматически.

**RM-04. Расширенное управление (E5).** SSH local forward на loopback по умолчанию, endpoint/port selection, lifecycle, доступность и конфликт портов. Reverse/dynamic tunnel отдельно после security review; не выставлять наружу по умолчанию. Multi-server command: явный список хостов, preview команды, подтверждение, ограничение concurrency, отдельный stdout/stderr/exit code, stop, никаких авто sudo. Телнет — legacy opt-in, предупреждение о plaintext credentials, выключен по умолчанию, без сохранения паролей. SSH key management: генерация через проверенную crypto library, импорт публичных/приватных ключей с ограничениями, passphrase, export public key; не отправлять private key на сервер.

**Приёмка:** Debian test VM OpenSSH: verified fingerprint, changed key reject, PTY работает, Unicode/пробелы в пути, поиск по содержимому, редактирование с конфликтом версий, файл 100 MiB upload/download с проверкой хеша и отменой, ошибка permission denied без обхода, reconnect и независимые вкладки.

## 8. Модуль Protocol Studio

**PS-01. Общий транспорт (E5).** TCP client/server, UDP send/receive, connect/listen/disconnect, IPv4/v6, bind address (server default loopback), configurable framing, timeout, raw/HEX/ASCII/UTF-8, newline/CRLF/control chars, send history и timestamp, received/sent split, manual/periodic send с лимитом, log rotation/export. Server accepts bounded clients, no internet exposure by default. Для TCP не считать read() отдельным сообщением. Поддержка framing delimiter/length/fixed/raw; incremental parser и max frame.

**PS-02. Serial (E5).** COM/tty enumeration, baud/data bits/parity/stop bits/flow control, open/read/write, break/errors и reconnect manual. RS-232 — физический интерфейс; RS-485 зависит от адаптера/драйвера и направления передачи, показать capability, не обещать программное управление DE/RE на любом USB adapter. Реальный loopback/paired virtual ports в тестах.

**PS-03. HL7/ASTM (E6).** HL7 v2 MLLP framing (VT, FS, CR), просмотр segments/fields/components, configurable delimiters, ACK/NAK по профилю, message builder, templates ORU/ORM/QRY/ACK согласно конкретной версии и профилю, correlation MSH-10/MSA-2, журнал обмена. ASTM E1381/E1394 — configurable ENQ/ACK/NAK/EOT, STX/ETX/ETB, frame number, checksum, CR/LF, timeout/retry, parsing H/P/O/R/L и вендорские профили. Различать transport vs application acknowledgment, не выдавать общий шаблон за соответствие любому анализатору. Проверять доступность спецификаций и права: не копировать платные стандарты или чужие документы; использовать лицензированные материалы/публичные описания/синтетические fixtures. Не использовать реальные идентификаторы пациентов. Emulator equipment profiles с выбором сценариев: happy path, задержка, неправильный checksum, missing ACK, duplicate, disconnect — только на локальном разрешённом тестовом стенде. Экспорт/импорт профилей без секретов. Отправка в production — отдельное явное подтверждение; никаких автоответов без включения.

**PS-04. Modbus TCP/RTU (E6).** MBAP, unit ID, CRC RTU, адресация и endian; read coils/registers, write только opt-in с подтверждением target/function/address/value, default read-only. Симулятор локально, validation диапазонов, exceptions, no broadcast writes by default. MQTT client (broker, TLS, auth, QoS, topic pub/sub, retained warning), WebSocket client/server (frames/text/binary, ping/pong, TLS); credentials vault, loopback default. HEX editor общих payload, templates, diff, checksums (CRC/LRC) с указанием алгоритма.

**Приёмка:** TCP fragmented/coalesced reads, UDP boundaries, serial fixture, MLLP roundtrip/ACK, ASTM checksum и retry с виртуальным peer, Modbus local simulator, MQTT локальный broker, WebSocket loopback; лимиты и отмена, без patient data.

## 9. Модуль API Studio

**API-01 (E5).** HTTP GET/POST/PUT/PATCH/DELETE/HEAD/OPTIONS, URL/query/headers/cookies/body (JSON/XML/text/form/multipart/binary), TLS verification default, timeout/redirect/proxy settings, статус, headers, body, elapsed и размер. Большой response — streaming/preview cap; JSON/XML форматирование и безопасный parser без external entities, no automatic remote resource rendering. Basic, Bearer, API key, OAuth2 Authorization Code+PKCE через явное внешнее окно/loopback callback и Client Credentials после аудита; OAuth провайдер должен быть доступен; не хранить token в истории. TLS override только per-profile с заметным предупреждением, без глобального отключения. Не позволять HTTP response исполнять JS/HTML в privileged webview.

**API-02 (E5–E6).** Collections/folders, request templates, variables environments/global/project/request с precedence, secret references, import/export собственного JSON, ограниченный Postman collection import/export с описанием неподдерживаемых функций. Никакого произвольного JS scripting из импортированных коллекций в MVP. History redacted, diff JSON структурный/text, JSONPath extraction, assertions status/header/value/time. Schedule через Job Manager только пока приложение или явно установленный отдельный service работает; default pause on exit, stop, max requests/min; mutating requests schedule disabled by default, явное согласие. Credential redaction для URL query/header/body с предупреждением о невозможности полного автоматического распознавания.

**Приёмка:** локальный HTTP/HTTPS fixture, GET/POST JSON/XML, 401/404/500/timeout, неверный TLS rejected, большой body ограничен, переменные подставлены, секрет не попадает в экспорт, offline работает с локальным API.

## 10. Модуль System Diagnostics

**SD-01 (E1).** Интерфейсы, routing table, ARP/NDP, DNS/DHCP, Netstat-like TCP/UDP connections, local/remote IP:port, state, PID/process где разрешено. Windows GetExtendedTcpTable/GetExtendedUdpTable или NetTCPIP; Linux inet_diag/netlink или `ss` structured adapter, учитывать права и namespace. Не смешивать listening и established. Snapshot/diff и экспорт; локальный/удалённый сервер через явный SSH profile. Debian diagnostics: `ip`, `ss`, systemd service status/journal, disk/memory/CPU, Docker containers/listening ports/logs при имеющихся правах. Docker socket эквивалент высоких прав; не подключать автоматически и не выполнять изменения контейнеров в MVP. Не убивать процессы по умолчанию; только отображать.

**SD-02 Firewall (E3).** Windows Defender Firewall profiles/rules, Linux обнаружить активный manager (ufw/firewalld/nftables/iptables) и выбрать соответствующий backend, не накладывать правила поверх неизвестного менеджера. Read-only inventory, filter, rule add/remove/enable/disable, port/protocol/direction/source/destination/profile, comment и ID. По умолчанию разрешить только явно указанный TCP/UDP порт, inbound, выбранный профиль/источник (предпочтительно LocalSubnet/конкретный IP), без any-any. Перед изменением показать effective config/plan/diff; admin approval; verification локальным и при возможности внешним probe, отличать port open vs allow rule. Не удалять чужие rules; собственные правила помечать. Отключение целого firewall — отдельный emergency режим с предупреждением, выбором профиля/ограниченным временем, независимым restore watchdog и повторным подтверждением. Не отключать firewall service, не flush ruleset, не обходить Group Policy. Удалённые changes через отдельный SSH admin workflow: read-only по умолчанию, обязательный серверный rollback (проверенный systemd timer/эквивалент), не рассчитывать на SSH-сессию для возврата; если безопасный rollback недоступен, блокировать автоматическое изменение. Перед remote apply проверить сохранение SSH access. Не хранить sudo password, не выдавать себя за root, не добавлять постоянный NOPASSWD.

**Приёмка:** в Windows/Linux VM открыть тестовый порт для одной подсети, проверить listener отдельно, удалить только собственное правило, при таймауте вернуть состояние, при отсутствии прав понятная ошибка; проверка netstat PID и remote Debian diagnostics. Ни одного теста с изменением Firewall реального ПК без разрешения.

## 11. Модуль Network Monitor

**NM-01 (E1 базовый ping, E5 полный).** Объекты: ICMP, TCP connect, HTTP(S) status/content assertion, SSL expiry. Interval/timeout/retries, hysteresis (например, 3 consecutive failures/2 successes на восстановление), distinguish unknown/paused/down/up/degraded, RTT/loss график и time range, uptime по наблюдаемым интервалам, пропуски = unknown. Persistent samples агрегировать по времени, retention настраиваемый. Уведомления desktop/local logs, rate limit, mute; никакого облачного сервиса. Мониторинг включается пользователем, stop/pause per target; если приложение закрыто, не обещать продолжение, tray mode явный. Контроль TLS certificates с SNI/hostname/chain и expiration, отдельно expiry vs validation status.

**NM-02 Speed Test (E5).** LAN benchmark на собственном Rust TCP/UDP peer или проверенном iperf3 adapter. Вариант iperf3: BSD license, проверить наличие/лицензию конкретного бинарника и Windows build, не полагаться на скачивание во время исполнения. Клиент/сервер по выбранному интерфейсу, duration/streams/limit, upload/download, throughput Mbps, latency/loss/jitter с определённой методикой. Сервер loopback по умолчанию; слушать LAN только после подтверждения и ограничить длительность. Внешний speed test — пользовательский разрешённый endpoint, online opt-in, не использовать чужой коммерческий API без лицензии, не включать по умолчанию. Офлайн LAN speed test требует второй доступный peer; без него измерение сети не выполняется. Не путать link speed NIC с реальной пропускной способностью.

**Приёмка:** локальный тестовый сервер меняет состояние, monitor показывает переходы и восстановление; timeout/cancel; history после рестарта, неизвестные интервалы отмечены; LAN peer benchmark, отсутствие внешних запросов offline; предупреждение об измерительной нагрузке.

## 12. Модуль Database Studio

**DB-01 (E7).** PostgreSQL/MySQL(MariaDB)/MS SQL Server профили host/port/database/user/TLS/secretRef/SSH tunnel. SQLx для PG/MySQL; MSSQL — отдельный TDS adapter после сравнения Microsoft mssql-rs и других драйверов по зрелости/лицензии/уязвимостям, не добавлять известную небезопасную зависимость без решения. Проверка DNS/TCP/TLS/auth/query отдельно, ошибки без паролей. SSH local forward на loopback с проверкой host key; TLS hostname validation должна использовать исходное имя БД, а не ослабляться из-за туннеля. Connection pool bounded, timeout, cancellation.

**DB-02 (E7).** SQL editor tabs, syntax, execution selection, result grid, row cap/pagination where applicable, CSV export explicit. Read-only по умолчанию и отдельный пользователь с минимальными DB privileges; read-only transaction/session where supported. Парсер SQL не считать границей безопасности: SELECT может вызывать функции с побочными эффектами. Write mode отдельное подтверждение, подсказка транзакции и rollback, никаких auto commit batch по умолчанию; не обещать rollback для DDL с implicit commit. Query timeout, cancel по возможностям драйвера, отображать server cancellation confirmation/unknown. Не подставлять секреты и не логировать результирующие данные.

**DB-03 (E7).** Диагностика: PostgreSQL pg_stat_activity, pg_locks, blocking relationships, long-running queries, connection count, version; MySQL performance_schema/information_schema при доступности; MS SQL DMV при разрешениях. Query templates version-aware, read-only, ошибки permissions. Показывать доступность и источники, без автоматического kill sessions, vacuum, index changes или write operations. Сохранять diagnostic summary, raw SQL/results only opt-in. В будущих версиях — custom reports.

**Приёмка:** локальные PG/MySQL test containers, MSSQL отдельная разрешённая тестовая среда, TLS/auth failures, read-only blocked write, limited results, long query cancellation, SSH tunnel, блокировки на synthetic transactions; отсутствие БД = явный unsupported/blocked, не ложный success.

## 13. Сквозные требования

### 13.1. SQLite и миграции

Хранить метаданные, не секреты и не большие бинарники. Предлагаемая схема (уточнить ADR):

| Таблица | Основные поля |
|---|---|
| workspaces | id, name, notes, created_at, updated_at |
| hosts | id, workspace_id, label, hostname, ip, tags, last_seen |
| connection_profiles | id, workspace_id, host_id, kind, config_json, secret_ref |
| interfaces_snapshots | id, workspace_id, interface_id, snapshot_json, at |
| scans / scan_results | id, workspace_id, scope, status, started_at; scan_id, host, port, transport, state, evidence |
| discovered_devices | id, workspace_id, interface_id, ip, mac, hostname, first_seen, last_seen, confidence |
| jobs | id, workspace_id, type, state, progress, started_at, ended_at, error_code |
| capture_sessions | id, workspace_id, backend, path, status, bytes, drop_count, filters_json, timestamps |
| remote_transfers | id, profile_id, source, destination, bytes, status, timestamps |
| protocol_profiles | id, workspace_id, type, config_json, templates_json |
| api_collections / api_requests / environments | id, workspace_id, parent_id where applicable, sanitized config |
| monitor_targets / monitor_samples | id, workspace_id, config_json, enabled; target_id, timestamp, status, latency, error_code |
| db_profiles | id, workspace_id, driver, config_json, secret_ref |
| whois_cache | key, response_safe, source, fetched_at, expires_at |
| change_transactions | id, scope, target, snapshot_ref, state, deadline, rollback_result |
| audit_events | id, at, workspace_id, action, target_safe, outcome, correlation_id |
| settings | key, version, value_json |

Foreign keys, transaction boundaries, индекс monitor_samples(target_id, timestamp), scan_results(scan_id, host, port), audit_events(at). Версионированные миграции, backup перед несовместимой миграцией, recovery documented, test migration fresh/upgrade. Удаление workspace — preview, cascade по явной политике, отдельное удаление capture files, не потерять чужие файлы. Экспорт проекта по schema version, без secret refs usable on другой машине и без данных пациентов по умолчанию. Для импорта — size/path traversal/zip bomb checks. Хранить DB в OS app data с ограниченными правами. SQLite по умолчанию не шифрует данные; не обещать шифрование без отдельной реализации.

### 13.2. Безопасность и приватность

Threat model: malicious response/packet/file, untrusted server, poisoned import, insecure IPC, local privilege escalation, stored secrets, accidental production changes, data leakage. Webview только локальный origin, CSP строгая (не разрешать remote script; локальные workers для Monaco), Tauri capabilities least privilege и отдельные commands. Никакого unrestricted shell/fs/http plugin. HTML/ANSI/control sequences считать недоверенными; отключить опасные terminal OSC clipboard/file actions по умолчанию; no unsafe HTML rendering. Проверять входы Rust повторно, limits и path normalization, запрещать path traversal при локальном экспорте, no shell interpolation. Использовать абсолютные проверенные системные executable paths и argument arrays, не искать privileged executable в writable PATH.

**Привилегии:** UI и основной Rust process всегда обычный пользователь. Windows — отдельный helper с UAC по действию и authenticated local named pipe/ACL (только текущий авторизованный SID/сессия); Linux — polkit/узкий root helper либо отдельный CAP_NET_RAW процесс, минимальные capabilities, authenticated Unix socket с peer credentials. Helper принимает только typed allowlist operations (capture session / interface change / firewall rule), проверяет target, bounds, identity и повторно policy, не выполняет произвольные команды или пути. Ограничить жизненный цикл, handle timeout/crash, nonce/replay protection, audit. Не давать всему Tauri root/admin, не делать setuid GUI, не открывать TCP management endpoint. Политика установки helper — отдельный review и VM tests.

**Secrets:** Credential Manager / Secret Service; если недоступно, session memory only, либо явно настроенный локальный vault с проверенной криптобиблиотекой, Argon2id KDF и AEAD, documented recovery. Не хранить пароль, токены, key passphrase в SQLite/plain config/logs/IPC telemetry. Redact Authorization, cookies, secrets in URL, DSN. Secret input доступен только на время операции, no echo. Clipboard secrets — по явному действию. Host key verification и TLS always-on defaults. Не делать собственную криптографию.

**Data protection:** payload capture, HL7/ASTM, SQL results, remote logs могут содержать персональные/медицинские данные. Default no payload persistence where possible, no automatic export/upload, configurable redaction/retention, user-visible storage, access controls. Audit log хранит action/outcome, а не полный контент. Экспорт CSV нейтрализует spreadsheet formula injection или предупреждает при raw mode. Не считать локальную БД доказательством соответствия требованиям законодательства; для коммерческого применения медицинских данных нужен отдельный анализ.

### 13.3. Offline и упаковка

- Приложение не зависит от облачных API, CDN, аккаунтов, аналитики, online activation. Все frontend assets и справочники локальны. По умолчанию никаких исходящих соединений вне явно заданных задач; переключатель offline запрещает публичные WHOIS/RDAP/external speed/auto update. Локальный DNS/SSH/API по разрешённым целям допускаются. Не обещать сетевой sandbox уровня ОС; enforcement в сервисах, тесты egress.
- Windows installer NSIS/MSI с Tauri WebView2 offlineInstaller или fixed runtime после решения ADR и проверки чистой offline VM; system WebView2 поддерживать как вариант. Fixed runtime требует управления security updates. Linux `.deb` и при необходимости AppImage, проверить WebKitGTK/GTK системные зависимости; `.deb` + полный набор пакетов/локальный apt repo для конкретного дистрибутива и версии. AppImage не гарантирует нулевые системные зависимости. Документировать SHA-256, signed release artifacts при наличии ключей, offline manual update, rollback. Не скачивать бинарники автоматически на клиенте.
- Dev build offline — отдельная задача: cargo vendor + offline config, npm/pnpm store/archive, системные пакеты toolchain, lockfiles; first provisioning может требовать интернет. Не смешивать runtime offline с первоначальным получением зависимостей. CI build на обеих native ОС. Не обещать сборку Windows/Linux на одной машине.
- Лицензии: SBOM (CycloneDX/SPDX), cargo-deny/cargo-audit и JS audit при доступной базе, THIRD_PARTY_NOTICES, точная лицензия bundled assets/OUI/iperf3. Не копировать код Npcap, Nmap, Wireshark, MC/Postman. Проверять транзитивные зависимости, не добавлять restrictive license без согласования. Коммерческое распространение и название требуют отдельной юридической проверки. Windows code signing для доверия к приложению/helper — желателен; не требовать драйвер signing, пока собственного драйвера нет.

### 13.4. Нефункциональные цели и тесты

Стартовые измеримые бюджеты на референсном ПК (4+ cores, 8 GiB RAM, SSD): UI не блокируется при 64 одновременных TCP probes; stop/cancel сетевой задачи инициируется за 250 мс, окончание в пределах её timeout + cleanup (документировать исключения); 100k packet rows через paging/virtualization, не более 10 UI updates/s; большие transfer/capture не буферизуются целиком; память idle/active измерить на E0/E4 и записать baseline вместо неподтверждённой гарантии. Цель idle <250 MiB RSS суммарно, но webview OS overhead измерять отдельно; при несоответствии профилировать. Limits на файловый размер, JSON/XML nesting, lines, packet length, queue capacity, retry count. Graceful shutdown и crash recovery.

Тестовая пирамида: unit для IP calculator, parsers, framing, validation, state machines, redaction, migrations; property/fuzz tests для PCAP/PCAPNG, protocol parsers, CIDR, untrusted import; integration на localhost и Docker для SSH/HTTP/БД/MQTT; VM E2E для Windows Pktmon/UAC/firewall/network changes и Debian AF_PACKET/polkit/NetworkManager; UI tests с mock IPC плюс native smoke. Не считать mocked tests подтверждением native поведения. CI: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` (platform feature matrix), `cargo test --workspace`, `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`, native `tauri build` на обеих ОС. Конкретные команды в package scripts и README; документировать реально выполненные и skipped. Нет тестов, требующих внешнего интернета по умолчанию. Fixtures synthetic.

## 14. План реализации и контрольные точки

| Этап | Объём | Definition of Done |
|---|---|---|
| E0 Foundation | Repo, Tauri/React, Rust workspace, SQLite, typed IPC, jobs, i18n, settings, capability matrix, CI, offline packaging spike | Desktop запускается на обеих целевых ОС либо честно зафиксирован blocker; миграции и job cancellation тестируются; пустые модули обозначены planned |
| E1 Basic Toolkit | Workspace, local interfaces, IP calculator, ping, TCP port scanner, netstat, WHOIS cache/online opt-in | Реальные локальные проверки, корректные statuses, offline smoke; без admin для обычных задач где возможно |
| E2 Remote | SSH PTY, SFTP dual-pane, search/edit, transfer, profiles, host keys/secrets | Debian VM подтверждает полный сценарий connect → search → edit → upload/download; changed host key rejected |
| E3 Admin & Discovery | Neighbor discovery, network auto-adapt, privileged helper, firewall rules, rollback | Тесты VM на обеих ОС, независимый rollback при crash/UI loss; remote firewall только при проверенной серверной защите |
| E4 Capture | Pktmon file-only baseline, Linux AF_PACKET, import/export, packet inspector | Windows чистая VM без Npcap и Linux VM подтверждают реальные capture; capability statuses и cleanup; live Windows spike отдельно |
| E5 Advanced Tools | TCP reassembly, topology, SSH tunnels/multi-host/Telnet, TCP/UDP/serial, API basic, Monitor/speed test | Локальные end-to-end fixtures, ограничение потоков/таймаутов, без внешних зависимостей |
| E6 Protocol/API Pro | HL7/ASTM, equipment emulator, Modbus, MQTT/WS, API collections/OAuth/scheduler | Синтетические профили, documented unsupported variants, security checks |
| E7 Database & Release | PostgreSQL/MySQL/MSSQL, diagnostics, offline installers, docs, SBOM, release QA | Полная traceability, матрица платформ, offline clean install, integration tests, release checklist |

**Приоритет личного рабочего MVP:** E0–E3 (SSH/SFTP, редактирование файлов, ping/port scan, диагностика, IP adaptation/firewall), затем E4. E5–E7 расширяют продукт. Это последовательность, не обещание сроков. Сложные задачи — отдельные PR/итерации; не блокировать E1 ожиданием сертификации или live Windows capture.

### 14.1. Первый конкретный спринт для Codex

1. Проверь репозиторий и среду, опиши существующие файлы/ограничения. Создай docs/ADR и матрицу платформ. Зафиксируй отсутствие Npcap как acceptance gate.
2. Создай Tauri 2 + React/TS desktop skeleton с локальными assets, русским/английским, боковым меню 8 модулей и вкладками. Placeholder только с текстом «Запланировано» и ссылкой на roadmap.
3. Rust workspace: core/application/storage/platform, SQLite migration v1 для workspaces/settings/jobs, typed IPC, Job Manager с cancellation/progress, capability detection, log redaction.
4. Реализуй вертикальный срез IP Calculator и TCP connect scanner (single host / bounded list) с реальными результатами, history и unit/integration tests; интерфейс не блокируется, кнопка Stop работает. Не требуй admin для TCP connect. Добавь ping/interface list только если срез уже проверен.
5. Добавь native build scripts, CI Windows/Linux, README с prereqs и offline runtime spike. Запусти проверки на доступной ОС. Если нет Windows runner — отметь `not verified`, не подделывай результат. Не начинай E2 до завершения acceptance E0/E1 среза.

**В конце первого сеанса выведи:** что создано; команды запуска; фактические тесты и их результат; таблицу R01–R15 со статусом; открытые ADR/блокеры; следующий конкретный шаг. Не ограничивайся планом, если среда позволяет реально реализовать вертикальный срез.

## 15. Приёмочные сценарии продукта

| ID | Сценарий | Ожидаемый результат |
|---|---|---|
| AT-01 | Чистый ПК Windows без Npcap и внешнего интернета | Установка offline package, запуск, IP calculator, LAN port scan; Npcap service/DLL не требуются |
| AT-02 | Linux desktop без внешнего интернета | Установка документированного offline bundle, запуск, локальные операции |
| AT-03 | Debian SSH | Доверенный fingerprint, PTY, поиск логов, edit с backup/conflict check, SFTP transfer и hash |
| AT-04 | Неизвестный IP анализатора | Отображены реальные признаки и confidence, пользователь выбирает CIDR; при недостатке данных — manual input; проверка и rollback |
| AT-05 | Порт 2112/9507 | Различаются listener, TCP reachability и allow rule, показан PID при наличии, rollback правила |
| AT-06 | Pktmon | ETL→PCAPNG и просмотр локального разрешённого обмена; без ложного live |
| AT-07 | Linux capture | AF_PACKET с минимальными правами, packet view и счётчики |
| AT-08 | HL7/ASTM | Локальный эмулятор с synthetic messages, framing/ACK/checksum/timeout, лог без patient data |
| AT-09 | API | Local API без интернета, auth/TLS/errors/diff, secret redaction |
| AT-10 | Monitor | Измерение состояния, переходы, history, local speed peer; offline external test unavailable |
| AT-11 | Database | Реальные PG/MySQL/MSSQL подключения на тестовых стендах, read-only diagnostics, limits и TLS |
| AT-12 | Security | Неправильный host key/TLS отклонён, malicious filename/packet/import не исполняется, helper reject unknown commands |
| AT-13 | Crash rollback | Закрытие UI/разрыв SSH во время тестового изменения сети/firewall приводит к независимому rollback или явному recovery state |
| AT-14 | Privacy | SQLite/log/export не содержат известных тестовых секретов; автоматический внешний трафик отсутствует |
| AT-15 | Packaging | Native build/test matrix, third-party notices/SBOM, offline install documentation, воспроизводимые версии |

## 16. Источники и решения, требующие проверки

Первичные технические источники, сверенные 01.12.2026. Версии библиотек и детали API меняются; перед реализацией Codex проверяет конкретные версии и фиксирует ADR. Источники ниже не являются разрешением на копирование кода.

- Tauri capabilities: https://v2.tauri.app/security/capabilities/ ; permissions: https://v2.tauri.app/security/permissions/ ; sidecar: https://v2.tauri.app/develop/sidecar/
- Tauri Windows offline runtime: https://v2.tauri.app/distribute/windows-installer/
- Microsoft Pktmon: https://learn.microsoft.com/en-us/windows-server/networking/technologies/pktmon/pktmon ; CLI: https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/pktmon ; conversion: https://learn.microsoft.com/en-us/windows-server/networking/technologies/pktmon/pktmon-pcapng-support
- Windows network config: https://learn.microsoft.com/en-us/powershell/module/nettcpip/new-netipaddress ; netstat API alternative: https://learn.microsoft.com/en-us/powershell/module/nettcpip/get-nettcpconnection
- Windows Firewall: https://learn.microsoft.com/en-us/windows/security/operating-system-security/network-security/windows-firewall/configure-with-command-line
- Linux packet sockets: https://man7.org/linux/man-pages/man7/packet.7.html ; rtnetlink: https://man7.org/linux/man-pages/man7/rtnetlink.7.html
- NetworkManager nmcli/checkpoint: https://networkmanager.dev/docs/api/latest/nmcli.html
- russh: https://github.com/Eugeny/russh ; SQLx: https://github.com/transact-rs/sqlx ; Microsoft SQL Server Rust driver candidate: https://github.com/microsoft/mssql-rs
- iperf3: https://software.es.net/iperf/index.html
- Npcap license (только для понимания независимости): https://github.com/nmap/npcap/blob/master/LICENSE

Открытые ADR: (A) backend capture live Windows и минимальные сборки ОС; (B) безопасная привилегированная архитектура и rollback на Windows/Linux; (C) лицензия OUI dataset, serial/DB dependencies, MSSQL driver; (D) offline packaging Linux/WebView2; (E) выбор native vs CLI для network config и diagnostics; (F) название/бренд и модель коммерческого лицензирования. Эти вопросы не блокируют первый вертикальный срез. Не выдавать их за решённые до проверки.

---
**Команда для старта:** «Прочитай этот SPEC.md и AGENTS.md (если имеется). Выполни первый конкретный спринт из §14.1 в текущем репозитории. Реализуй рабочий вертикальный срез, проверь его тестами и сообщи фактический результат. Не переходи к массовой реализации остальных модулей до подтверждения основы. Все ограничения безопасности, автономности и независимости от Npcap обязательны».
