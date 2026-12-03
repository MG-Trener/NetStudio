import {describe,it,expect} from 'vitest';
import {panelIds} from './layout';
import {moduleOrder,quickOrder} from './panels';
import {toolHelp} from './tool-help';
describe('Workspace tool hover hints',()=>{
  it('provides meaningful localized hints for every panel',()=>{
    for(const id of panelIds){
      expect(toolHelp(id,'ru').length).toBeGreaterThan(20);
      expect(toolHelp(id,'en').length).toBeGreaterThan(20);
      expect(toolHelp(id,'ru')).not.toBe(toolHelp(id,'en'));
    }
    for(const id of [...moduleOrder,...quickOrder])expect(toolHelp(id,'ru')).toBeTruthy();
  });
});
