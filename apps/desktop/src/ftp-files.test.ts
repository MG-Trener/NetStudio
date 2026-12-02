import {describe,it,expect} from 'vitest';
import {downloadPath,safeDownloadName,uploadable,FTP_FILE_LIMIT} from './ftp-files';
describe('FTP dual-pane transfers',()=>{
  it('suggests local destination only for safe Windows filenames',()=>{
    expect(downloadPath('C:\\Lab\\','result.hl7')).toBe('C:\\Lab\\result.hl7');
    for(const name of ['../result','a/b','a\\b','NUL.txt','COM¹.txt','a.','a ','file:stream','x\nx','..']){
      expect(safeDownloadName(name)).toBe(false);
      expect(downloadPath('C:\\Lab',name)).toBeNull();
    }
    expect(downloadPath('','result.txt')).toBeNull();
  });
  it('accepts only selected bounded regular files with metadata',()=>{
    const row={name:'a.txt',path:'C:\\Lab\\a.txt',kind:'file',size:1,modified:100};
    expect(uploadable(row)).toBe(true);
    expect(uploadable({...row,size:0})).toBe(true);
    expect(uploadable({...row,size:FTP_FILE_LIMIT+1})).toBe(false);
    expect(uploadable({...row,kind:'symlink'})).toBe(false);
    expect(uploadable({...row,kind:'directory'})).toBe(false);
    expect(uploadable({...row,modified:null})).toBe(false);
  });
});
