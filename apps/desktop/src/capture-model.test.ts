import {describe,it,expect} from 'vitest';
import {captureFilter,hexRows,tcpFlags,streamText,type CapturePacket} from './capture-model';
const sample:CapturePacket={number:1,timestamp:'1.000000000',section:1,interface:0,linkType:1,capturedLength:42,originalLength:42,protocol:'UDP',source:'192.0.2.1',destination:'192.0.2.2',sourcePort:1234,destinationPort:9507,tcpFlags:null,decodeState:'decoded',preview:[0,65,255]};
describe('offline packet inspector',()=>{
  it('combines protocol and literal query',()=>{
    expect(captureFilter([sample],'UDP','9507')).toEqual([sample]);
    expect(captureFilter([sample],'TCP','9507')).toEqual([]);
    expect(captureFilter([sample],'','192.0.2.2')).toEqual([sample]);
  });
  it('renders printable ASCII and fixed hex without interpreting bytes',()=>{
    expect(hexRows(sample.preview)).toContain('00 41 ff');
    expect(hexRows(sample.preview)).toMatch(/\.A\.$/);
    expect(hexRows(Array(512).fill(0)).split('\n')).toHaveLength(16);
    expect(tcpFlags(0x12)).toBe('SYN · ACK');
  });
});

describe('TCP stream display',()=>{
  it('shows framing controls and non-ASCII bytes explicitly',()=>{
    expect(streamText([11,77,83,72,13,28,13,255])).toBe('<VT>MSH<CR>\n<FS><CR>\n\\xff');
  });
});
