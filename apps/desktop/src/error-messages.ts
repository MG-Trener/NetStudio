// Localized UI summaries. Keep technical messages available, never log them here.
const messages:Record<string,string>={
  'Expected IP/prefix':'Укажите IP-адрес и маску или префикс через /. Например, 192.168.50.106/24.',
  'Invalid IP address':'Некорректный IP-адрес.',
  'Invalid IPv4 mask':'Некорректная маска IPv4.',
  'Non-contiguous IPv4 mask':'Маска IPv4 должна содержать непрерывную последовательность единичных битов.',
  'Invalid prefix':'Некорректная длина префикса.',
  'Invalid port / range':'Укажите порт или диапазон портов, например 22, 80, 9500-9510.',
  'Port range must contain 1–65535 valid ports':'Допустимый диапазон портов: 1–65535.',
  'Maximum 65535 ports':'Допустимо не более 65 535 портов.',
  'Select 1–256 IP addresses':'Укажите от 1 до 256 IP-адресов.',
  'Local storage operation failed':'Не удалось выполнить операцию с локальной базой данных.',
  'Capture import busy, closed or replaced':'Импорт уже выполняется либо захват закрыт или заменён.',
  'Capture closed or replaced':'Захват закрыт или заменён. Откройте файл заново.',
  'Incomplete or truncated capture':'Файл захвата неполный или усечён.',
  'Unsupported capture signature':'Формат файла захвата не поддерживается.',
  'Capture record exceeds 1 MiB':'Размер записи захвата превышает 1 МиБ.',
  'Capture block exceeds 1 MiB':'Размер блока захвата превышает 1 МиБ.',
  'Invalid capture chunk offset or size':'Нарушена последовательность или размер блоков импорта.',
  'File read failed':'Не удалось прочитать файл.',
  'File read cancelled':'Чтение файла отменено.',
  'Invalid file data':'Некорректные данные файла.',
  'Invalid file encoding':'Некорректная кодировка файла.',
  'Unexpected snapshot type':'Получен снимок другого типа.',
};
const categories:Record<string,string>={
 validation:'Проверьте введённые параметры.',
 storage:'Ошибка локального хранилища.',
 busy:'Инструмент занят другой операцией.',
 conflict:'Конфликт состояния операции. Обновите данные.',
 timeout:'Превышено время ожидания.',
 cancelled:'Операция отменена.',
 unsupported:'Операция недоступна в текущей конфигурации.',
 connect:'Не удалось установить соединение.',
 connect_refused:'Удалённая сторона отказала в соединении.',
 connect_timeout:'Истекло время ожидания подключения.',
 ssh:'Ошибка SSH.',sftp:'Ошибка SFTP.',auth:'Ошибка аутентификации.',authentication:'Ошибка аутентификации.',
 private_key:'Ошибка приватного SSH-ключа.',key_authentication:'Вход по SSH-ключу не выполнен.',
 terminal_connect:'Не удалось открыть отдельное подключение терминала.',
 host_key:'Не удалось проверить ключ SSH-сервера.',
 host_key_mismatch:'Ключ SSH-сервера отличается от сохранённого. Не продолжайте без проверки.',
 disconnected:'Соединение закрыто или потеряно.',
 permission:'Недостаточно прав.',permissions:'Недостаточно прав.',
 internal:'Внутренняя ошибка программы.',
 diagnostics_failed:'Не удалось получить системную диагностику.',
 invalid_output:'Получен некорректный ответ системной утилиты.',
 output_limit:'Достигнут предел допустимого объёма ответа.',
 conversion_failed:'Не удалось преобразовать файл захвата.',
 conversion_termination_unknown:'Завершение конвертера не подтверждено. Проверьте его состояние.',
 local_file:'Ошибка операции с локальным файлом.',
 ftp_failed:'Ошибка FTP.',ftp_tls:'Ошибка защищённого FTP-подключения.',
 transfer:'Ошибка передачи файла.',
 publish:'Публикация файла не подтверждена. Проверьте исходный и конечный пути перед повтором.',
 source_changed:'Исходный файл изменился.',
 exists:'Объект назначения уже существует.',
 integrity:'Проверка целостности не пройдена.',
 credential:'Ошибка учётных данных.',vault:'Ошибка хранилища учётных данных Windows.',
};
function own(map:Record<string,string>,key:string){return Object.prototype.hasOwnProperty.call(map,key)?map[key]:undefined;}
export function describeError(error:unknown,locale:string):string{
  const obj=typeof error==='object'&&error!==null?error:null;
  const message=obj&&'message' in obj&&typeof obj.message==='string'?obj.message:typeof error==='string'?error:'';
  const code=obj&&'code' in obj&&typeof obj.code==='string'?obj.code:'';
  const detail=message.slice(0,1024);
  if(locale!=='ru')return detail||'IPC error';
  const translated=own(messages,message);
  if(translated)return translated;
  const summary=own(categories,code);
  if(summary)return summary+(detail?' ['+code+'] '+detail:' ['+code+']');
  return detail||'Не удалось выполнить операцию (IPC).';
}
