import {describe,it,expect} from 'vitest';
import {moduleOrder,implementedPanels,panels} from './panels';
import {initialLayout,restoreLayout,openPanel,visiblePanels,panelIds,loadLayout} from './layout';
describe('single workspace tool',()=>{
  it('keeps FTP independent of Remote Manager',()=>{
    expect(moduleOrder).toContain('ftp');
    expect(implementedPanels).toContain('ftp');
    expect(panels.ftp.en).toBe('FTP Client');
    const remote=openPanel(initialLayout(),'remote');
    expect(visiblePanels(openPanel(remote,'ftp'))).toEqual(['ftp']);
  });
  it('starts empty',()=>{expect(visiblePanels(initialLayout())).toEqual([]);expect(loadLayout()).toEqual(initialLayout());});
  it('switches every tool without adding panes',()=>{
    let layout=initialLayout();
    for(const id of panelIds){
      layout=openPanel(layout,id);
      expect(visiblePanels(layout)).toEqual([id]);
    }
  });
  it('rejects removed history and invalid IDs',()=>{
    for(const selected of ['history','fake',null])expect(restoreLayout(JSON.stringify({version:2,selected}))).toEqual(initialLayout());
    expect(restoreLayout('bad')).toEqual(initialLayout());
  });
  it('understands earlier tool IDs without restoring old panes',()=>{
    expect(restoreLayout(JSON.stringify({version:1,tabs:['scan','packet','ping'],selected:'ping'}))).toEqual({version:3,selected:'ping'});
  });
});
