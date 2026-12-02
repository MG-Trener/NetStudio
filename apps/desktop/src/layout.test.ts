import {describe,it,expect} from 'vitest';
import {initialLayout,restoreLayout,openPanel,closePanel,movePanel,visiblePanels} from './layout';
describe('workspace layout',()=>{
  it('starts with four reference panels',()=>expect(visiblePanels(initialLayout())).toEqual(['scan','packet','remote','diagnostics']));
  it('opens new tabs without duplicates and keeps selection visible',()=>{
    const opened=openPanel(initialLayout(),'ip');
    expect(opened.tabs).toHaveLength(5);
    expect(visiblePanels(opened)).toContain('ip');
    expect(openPanel(opened,'ip').tabs).toHaveLength(5);
  });
  it('closes selected and chooses another panel',()=>{
    const next=closePanel(initialLayout(),'scan');
    expect(next.selected).toBe('packet');
    expect(next.tabs).not.toContain('scan');
  });
  it('reorders panels and supports maximizing',()=>{
    const next=movePanel(initialLayout(),'scan',1);
    expect(next.tabs[0]).toBe('packet');
    expect(visiblePanels({...next,maximized:true})).toEqual(['scan']);
  });
  it('validates persisted version and removes invalid duplicate panel IDs',()=>{
    expect(restoreLayout('bad')).toEqual(initialLayout());
    expect(restoreLayout(JSON.stringify({version:2,tabs:[]}))).toEqual(initialLayout());
    expect(restoreLayout(JSON.stringify({version:1,tabs:['ip','ip','fake'],selected:'fake',maximized:true}))).toEqual({version:1,tabs:['ip'],selected:'ip',maximized:true});
  });
  it('allows an empty workspace',()=>{
    const empty=restoreLayout(JSON.stringify({version:1,tabs:[],selected:null,maximized:true}));
    expect(visiblePanels(empty)).toEqual([]);
    expect(empty.maximized).toBe(false);
  });
});
