import { beforeEach,afterEach,describe,it,expect,vi } from 'vitest';
import { createPinia,setActivePinia } from 'pinia';
import { mount,flushPromises } from '@vue/test-utils';
import {command} from '../src/services/probe';
import {useAccounts,type Snapshot} from '../src/stores/accounts';
import App from '../src/App.vue';
vi.mock('../src/services/probe',async()=>{const real=await vi.importActual('../src/services/probe');return {...real,command:vi.fn()};});
const invoke=vi.mocked(command);
function snapshot():Snapshot{return {accounts:['a','b','c'].map((id,i)=>({id,name:`Account ${i+1}`,platform:'whatsapp',profile_key:`account:${id}`,icon:'jade',display_order:i,notifications_enabled:false,created_at:'2026-11-24',updated_at:'2026-11-24',last_active_at:null})),settings:{theme:'system',language:'system',default_account:null,last_active_account:'b'},legacy:[],version:'0.2.0',diagnostic:false,runtime_version:'test-runtime'};}
beforeEach(()=>{setActivePinia(createPinia());invoke.mockReset();invoke.mockImplementation(async(name)=>name==='account_snapshot'?snapshot():undefined);vi.stubGlobal('ResizeObserver',class{observe(){}disconnect(){}});vi.spyOn(HTMLElement.prototype,'getBoundingClientRect').mockReturnValue({x:88,y:76,width:900,height:650} as DOMRect);});
afterEach(()=>{vi.restoreAllMocks();vi.unstubAllGlobals();});
describe('production account manager',()=>{
  it('restores last selected account and switches without calling reload',async()=>{const store=useAccounts();await store.refresh();expect(store.startupId()).toBe('b');await store.select('b',{x:88,y:76,width:900,height:650});await store.select('a',{x:88,y:76,width:900,height:650});expect(store.activeId).toBe('a');expect(invoke.mock.calls.map(c=>c[0])).toEqual(['account_snapshot','account_switch','account_switch']);});
  it('keeps selection after native initialization fails and exposes a retryable error',async()=>{const store=useAccounts();store.activeId='a';invoke.mockRejectedValueOnce({message:'Profile busy'});expect(await store.run(()=>store.select('b',{x:88,y:76,width:900,height:650}))).toBe(false);expect(store.activeId).toBe('a');expect(store.error).toBe('Profile busy');expect(store.busy).toBe(false);});
  it('persists drag order as a complete permutation',async()=>{const store=useAccounts();await store.refresh();expect(store.reordered('a','c')).toEqual(['b','c','a']);expect(store.reordered('missing','a')).toEqual(['a','b','c']);});
  it('hides native views before showing settings and restores after closing',async()=>{const wrapper=mount(App,{global:{plugins:[createPinia()]}});await flushPromises();expect(wrapper.findAll('.account-item')).toHaveLength(3);expect(wrapper.find('.panels').exists()).toBe(false);let release:()=>void=()=>{};invoke.mockImplementation(async(name)=>{if(name==='account_layout')await new Promise<void>(resolve=>{release=resolve;});});await wrapper.get('[aria-label="Settings"]').trigger('click');await flushPromises();expect(wrapper.find('[role="dialog"]').exists()).toBe(false);expect(invoke).toHaveBeenLastCalledWith('account_layout',expect.objectContaining({blocked:true}));release();await flushPromises();expect(wrapper.get('[role="dialog"]').text()).toContain('Settings');invoke.mockResolvedValue(undefined);await wrapper.get('[aria-label="Close settings"]').trigger('click');await flushPromises();expect(wrapper.find('[role="dialog"]').exists()).toBe(false);expect(invoke).toHaveBeenLastCalledWith('account_layout',expect.objectContaining({blocked:false}));wrapper.unmount();});
  it('requires an explicit remove action and never issues storage deletion commands',async()=>{const wrapper=mount(App,{global:{plugins:[createPinia()]}});await flushPromises();await wrapper.get('.account-item').trigger('contextmenu');await flushPromises();const removeOption=wrapper.findAll('.context-actions button').find(b=>b.text().includes('Remove account'))!;await removeOption.trigger('click');expect(wrapper.get('[role="dialog"]').text()).toContain('Its browser profile stays on this device');expect(invoke.mock.calls.some(c=>c[0]==='account_remove')).toBe(false);invoke.mockImplementation(async(name)=>name==='account_remove'?{...snapshot(),accounts:snapshot().accounts.slice(1)}:undefined);await wrapper.get('.danger-button').trigger('click');await flushPromises();expect(invoke).toHaveBeenCalledWith('account_remove',{id:'a',confirmed:true});expect(invoke.mock.calls.some(c=>/delete|clear|token/.test(c[0]))).toBe(false);wrapper.unmount();});
});

it('queues an incoming chat link, hides provider views and requires account selection',async()=>{
  invoke.mockImplementation(async(name)=>name==='account_snapshot'?snapshot():name==='chat_link_pending'?{id:'link-request',platform:'whatsapp'}:undefined);
  const wrapper=mount(App,{global:{plugins:[createPinia()]}});await flushPromises();
  expect(wrapper.get('[role="dialog"]').text()).toContain('Choose the WhatsApp account');
  expect(invoke).toHaveBeenCalledWith('account_layout',expect.objectContaining({blocked:true}));
  expect(invoke.mock.calls.some(c=>c[0]==='chat_link_open')).toBe(false);
  await wrapper.get('.context-actions button').trigger('click');await flushPromises();
  expect(invoke).toHaveBeenCalledWith('chat_link_open',expect.objectContaining({requestId:'link-request',accountId:'a'}));
  expect(wrapper.find('[role="dialog"]').exists()).toBe(false);
  wrapper.unmount();
});

it('shows WebKitGTK and manual updates on Linux and hides unsupported controls',async()=>{
  invoke.mockImplementation(async name=>name==='account_snapshot'?{...snapshot(),linux:true}:undefined);
  const wrapper=mount(App,{global:{plugins:[createPinia()]}});
  await flushPromises();
  await wrapper.get('[aria-label="Settings"]').trigger('click');
  await flushPromises();
  const dialog=wrapper.get('[role="dialog"]');
  expect(dialog.text()).not.toMatch(/Windows|WebView2/);
  const tabs=dialog.findAll('.settings-nav button');
  expect(tabs.map(tab=>tab.text())).toEqual(['General','Notifications','System Tray','Downloads','Privacy and Security','Accounts','Updates','About']);
  await tabs.find(tab=>tab.text()==='About')!.trigger('click');
  expect(dialog.text()).toContain('WebKitGTK');
  await tabs.find(tab=>tab.text()==='Updates')!.trigger('click');
  await flushPromises();
  expect(dialog.text()).toContain('Install a newer Linux package manually');
  expect(dialog.find('#update-channel').exists()).toBe(false);
  wrapper.unmount();
});

it('opens the internal calls window for the selected Linux WhatsApp account only',async()=>{
  const data={...snapshot(),linux:true};
  data.accounts[2].platform='telegram';
  invoke.mockImplementation(async name=>name==='account_snapshot'?data:undefined);
  const wrapper=mount(App,{global:{plugins:[createPinia()]}});
  await flushPromises();
  await wrapper.findAll('.account-item')[0].trigger('click');
  await flushPromises();
  await wrapper.get('.call-button').trigger('click');
  await flushPromises();
  expect(invoke).toHaveBeenCalledWith('account_calls',{id:'a'});
  await wrapper.findAll('.account-item')[2].trigger('click');
  await flushPromises();
  expect(wrapper.find('.call-button').exists()).toBe(false);
  wrapper.unmount();
});
