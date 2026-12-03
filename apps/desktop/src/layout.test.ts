import {describe,it,expect} from 'vitest';
import {moduleOrder,implementedPanels,panels,canonicalPanel,panelReadiness,quickOrder,navigationGroups} from './panels';
import {initialLayout,restoreLayout,openPanel,visiblePanels,panelIds,loadLayout} from './layout';
describe('single workspace tool',()=>{
  it('resolves aliases to one canonical tool and reports incomplete tools truthfully',()=>{
    expect(canonicalPanel('pktmon')).toBe('packet');
    expect(canonicalPanel('sftp')).toBe('remote');
    expect(canonicalPanel('profiles')).toBe('remote');
    expect(canonicalPanel('netstat')).toBe('diagnostics');
    for(const id of panelIds)expect(canonicalPanel(canonicalPanel(id))).toBe(canonicalPanel(id));
    for(const id of ['protocol','api','monitor','database'] as const)expect(panelReadiness(id)).toBe('planned');
    for(const id of ['adapt','firewall','packet','pktmon','whois','speed'] as const)expect(panelReadiness(id)).toBe('partial');
    expect(panelReadiness('remote')).toBe('source');
    expect(panelReadiness('ftp')).toBe('source');
    for(const id of [...moduleOrder,...quickOrder])expect(panels[canonicalPanel(id)]).toBeDefined();
  });
  it('groups every visible tool once and excludes retired navigation',()=>{
    const ids=navigationGroups.flatMap(group=>group.tools);
    expect(new Set(ids).size).toBe(ids.length);
    expect(new Set(ids.map(canonicalPanel)).size).toBe(ids.length);
    expect([...ids].sort()).toEqual([...moduleOrder,...quickOrder].sort());
    for(const id of ['ip','dns','pktmon','logs'])expect(ids).not.toContain(id);
    expect(navigationGroups.find(group=>group.id==='network')?.tools).toContain('adapt');
  });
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
