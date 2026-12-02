import {describe,it,expect} from 'vitest';
import {initialLayout,restoreLayout,openPanel,visiblePanels,panelIds} from './layout';
describe('single right-side tool layout',()=>{
  it('opens just the scanner on first launch',()=>expect(visiblePanels(initialLayout())).toEqual(['scan']));
  it('switches every tool without adding panes',()=>{
    let layout=initialLayout();
    for(const id of panelIds){
      layout=openPanel(layout,id);
      expect(visiblePanels(layout)).toEqual([id]);
    }
  });
  it('migrates old docking state without restoring four panes',()=>{
    expect(restoreLayout(JSON.stringify({version:1,tabs:['scan','packet','ping'],selected:'ping',maximized:true}))).toEqual({version:2,selected:'ping'});
  });
  it('restores only known tool IDs',()=>{
    expect(restoreLayout('bad')).toEqual(initialLayout());
    expect(restoreLayout(JSON.stringify({version:2,selected:'fake'}))).toEqual(initialLayout());
    expect(restoreLayout(JSON.stringify({version:2,selected:'dns'}))).toEqual({version:2,selected:'dns'});
    expect(restoreLayout(JSON.stringify({version:3,selected:'dns'}))).toEqual(initialLayout());
  });
});
