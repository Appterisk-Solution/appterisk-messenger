import {beforeEach,afterEach,describe,it,expect,vi} from 'vitest';
import {createPinia,setActivePinia} from 'pinia';
import {mount,flushPromises} from '@vue/test-utils';
import {command} from '../src/services/probe';
import {useDesktop,type DesktopSnapshot} from '../src/stores/desktop';
import {locale,messages,resolveLanguage,setLanguage,t} from '../src/i18n';
import App from '../src/App.vue';
import DesktopPreferences from '../src/components/DesktopPreferences.vue';
import {useAccounts,type Snapshot} from '../src/stores/accounts';
vi.mock('../src/services/probe',async()=>({...await vi.importActual('../src/services/probe'),command:vi.fn()}));
const invoke=vi.mocked(command);
function desktopSnapshot():DesktopSnapshot{return {config:{notifications:true,dnd:false,sound:true,hide_previews:true,launch_on_startup:false,start_minimized:false,minimize_to_tray:false,close_to_tray:false,download_directory:null,ask_before_saving:true,lock_timeout_seconds:300},locked:false,lock_enabled:false,unread:{},downloads:[],prompts:[],permissions:[],pending_account:null,native_notifications:true};}
function accountSnapshot():Snapshot{return{accounts:['a','b','c'].map((id,i)=>({id,name:`Account ${i+1}`,platform:'whatsapp',profile_key:`account:${id}`,icon:'jade',display_order:i,notifications_enabled:false,created_at:'2026-11-24',updated_at:'2026-11-24',last_active_at:null})),settings:{theme:'system',language:'en',default_account:null,last_active_account:'b'},legacy:[],version:'0.3.0',diagnostic:false,runtime_version:'fixture'};}
let desktop:DesktopSnapshot,accounts:Snapshot;
beforeEach(()=>{setActivePinia(createPinia());locale.value='en';desktop=desktopSnapshot();accounts=accountSnapshot();invoke.mockReset();invoke.mockImplementation(async(name)=>name==='desktop_snapshot'?structuredClone(desktop):name==='account_snapshot'?structuredClone(accounts):undefined);vi.stubGlobal('ResizeObserver',class{observe(){}disconnect(){}});vi.spyOn(HTMLElement.prototype,'getBoundingClientRect').mockReturnValue({x:88,y:76,width:900,height:650} as DOMRect);});
afterEach(()=>{vi.restoreAllMocks();vi.unstubAllGlobals();setLanguage('en');});
describe('desktop preferences and security shell',()=>{
  it('shows the native Discord registry identity without claiming a numeric unread count',async()=>{
    accounts.platforms=[{id:'discord',name:'Discord',symbol:'DC',entry_url:'https://discord.com/app',origin:'https://discord.com',available:true,status:'experimental',limitations:'Real login acceptance pending'}];
    accounts.accounts[0]!.platform='discord';desktop.unread.a={count:null,unread:true};
    const wrapper=mount(App,{global:{plugins:[createPinia()]}});await flushPromises();
    const item=wrapper.findAll('.account-item')[0]!;
    expect(item.attributes('title')).toBe('Discord - Account 1');
    expect(item.get('.wa-dot').text()).toBe('DC');
    expect(item.get('.unread-badge').text()).toBe('\u2022');
    await wrapper.get('.add-account').trigger('click');await flushPromises();
    const discord=wrapper.get('.platform-option');expect(discord.attributes('disabled')).toBeUndefined();
    await discord.trigger('click');expect(wrapper.get('[role="dialog"]').text()).toContain('Experimental:');
    wrapper.unmount();
  });
  it('offers Telegram as experimental while unavailable services cannot be selected',async()=>{
    accounts.platforms=[{id:'whatsapp',name:'WhatsApp',symbol:'WA',entry_url:'https://web.whatsapp.com/',origin:'https://web.whatsapp.com',available:true,status:'verified',limitations:''},{id:'telegram',name:'Telegram',symbol:'TG',entry_url:'https://web.telegram.org/',origin:'https://web.telegram.org',available:true,status:'experimental',limitations:'User acceptance pending'},{id:'gmail',name:'Gmail',symbol:'GM',entry_url:'https://mail.google.com/',origin:'https://mail.google.com',available:false,status:'unavailable',limitations:'Authentication review pending'}];
    const wrapper=mount(App,{global:{plugins:[createPinia()]}});await flushPromises();
    await wrapper.get('.add-account').trigger('click');await flushPromises();
    const options=wrapper.findAll('.platform-option');
    expect(options.find(b=>b.text().includes('Gmail'))!.attributes('disabled')).toBeDefined();
    await options.find(b=>b.text().includes('Telegram'))!.trigger('click');
    expect(wrapper.get('[role="dialog"]').text()).toContain('Experimental: authentication, persistence and notifications need user verification.');
    expect(wrapper.find('#profile').exists()).toBe(false);
    expect(wrapper.get('.account-customization').text()).toContain('Account color');
    await wrapper.get('.account-customization .checkbox-label input').setValue(true);
    const added={...accounts.accounts[0]!,id:'new-empty-telegram',name:'Telegram work',platform:'telegram',profile_key:'account:new-empty-telegram'};
    invoke.mockImplementation(async(name)=>name==='account_add'||name==='account_update'?{...structuredClone(accounts),accounts:[...accounts.accounts,added]}:undefined);
    await wrapper.get('#account-name').setValue('Telegram work');await wrapper.get('[role="dialog"] form').trigger('submit');await flushPromises();
    expect(invoke).toHaveBeenCalledWith('account_add',{name:'Telegram work',legacyId:null,platform:'telegram'});
    expect(invoke).toHaveBeenCalledWith('account_update',expect.objectContaining({id:'new-empty-telegram',notificationsEnabled:true}));
    expect(invoke).toHaveBeenCalledWith('account_switch',expect.objectContaining({id:'new-empty-telegram'}));
    wrapper.unmount();
  });
  it('preserves safe defaults and saves global DND independently of per-account preferences',async()=>{const store=useDesktop();await store.refresh();expect(store.data?.config.close_to_tray).toBe(false);expect(store.data?.config.hide_previews).toBe(true);expect(store.data?.config.launch_on_startup).toBe(false);await store.preference('dnd',true);expect(invoke).toHaveBeenCalledWith('desktop_save',{config:expect.objectContaining({dnd:true,hide_previews:true,notifications:true})});});
  it('initializes background profiles once and switches next/previous without reload',async()=>{const wrapper=mount(App,{global:{plugins:[createPinia()]}});await flushPromises();expect(invoke.mock.calls.filter(c=>c[0]==='accounts_initialize')).toHaveLength(1);document.dispatchEvent(new KeyboardEvent('keydown',{key:'Tab',ctrlKey:true}));await flushPromises();expect(invoke).toHaveBeenCalledWith('account_switch',expect.objectContaining({id:'c'}));document.dispatchEvent(new KeyboardEvent('keydown',{key:'Tab',ctrlKey:true,shiftKey:true}));await flushPromises();expect(invoke).toHaveBeenLastCalledWith('account_switch',expect.objectContaining({id:'b'}));expect(invoke.mock.calls.some(c=>c[0]==='account_reload')).toBe(false);wrapper.unmount();});
  it('hides the workspace while locked and does not process account shortcuts',async()=>{desktop.locked=true;desktop.lock_enabled=true;const wrapper=mount(App,{global:{plugins:[createPinia()]}});await flushPromises();expect(wrapper.get('.lock-screen').text()).toContain('Application locked');expect(wrapper.get('.workspace').attributes('style')).toContain('display: none');expect(invoke.mock.calls.some(c=>c[0]==='accounts_initialize'||c[0]==='account_switch')).toBe(false);document.dispatchEvent(new KeyboardEvent('keydown',{key:'1',ctrlKey:true}));await flushPromises();expect(invoke.mock.calls.some(c=>c[0]==='account_switch')).toBe(false);wrapper.unmount();});
  it('clears an entered password after a failed unlock',async()=>{desktop.locked=true;desktop.lock_enabled=true;invoke.mockImplementation(async(name)=>{if(name==='desktop_unlock')throw new Error('Incorrect password.');return name==='desktop_snapshot'?structuredClone(desktop):name==='account_snapshot'?structuredClone(accounts):undefined;});const wrapper=mount(App,{global:{plugins:[createPinia()]}});await flushPromises();await wrapper.get('#unlock-password').setValue('synthetic test password');await wrapper.get('.lock-card').trigger('submit');await flushPromises();expect((wrapper.get('#unlock-password').element as HTMLInputElement).value).toBe('');expect(wrapper.get('[role="alert"]').text()).toContain('Incorrect password.');wrapper.unmount();});
  it('routes per-account notification controls to the correct account',async()=>{const a=useAccounts(),d=useDesktop();await a.refresh();await d.refresh();const wrapper=mount(DesktopPreferences,{props:{tab:'notifications'}});const toggle=wrapper.findAll('.setting-toggle').find(item=>item.text()==='Account 2')!;await toggle.get('input').setValue(true);await flushPromises();expect(invoke).toHaveBeenCalledWith('account_update',{id:'b',name:'Account 2',icon:'jade',notificationsEnabled:true});wrapper.unmount();});
  it('associates unread indicators with native account IDs without inventing counts',async()=>{desktop.unread={a:{count:4,unread:true},c:{count:null,unread:true}};const wrapper=mount(App,{global:{plugins:[createPinia()]}});await flushPromises();const buttons=wrapper.findAll('.account-item');expect(buttons[0]!.get('.unread-badge').text()).toBe('4');expect(buttons[1]!.find('.unread-badge').exists()).toBe(false);expect(buttons[2]!.get('.unread-badge').text()).toBe('•');wrapper.unmount();});
});
describe('macOS notifications',()=>{
  it('requests native permission explicitly and enables the labeled test after approval',async()=>{
    accounts.macos=true;
    invoke.mockImplementation(async(name)=>{
      if(name==='macos_notification_status')return {available:true,authorization:'not_requested',alerts_enabled:false,sound_enabled:false};
      if(name==='macos_notification_permission')return {available:true,authorization:'authorized',alerts_enabled:true,sound_enabled:true};
      return name==='desktop_snapshot'?structuredClone(desktop):name==='account_snapshot'?structuredClone(accounts):undefined;
    });
    await useAccounts().refresh();await useDesktop().refresh();
    const wrapper=mount(DesktopPreferences,{props:{tab:'notifications'}});await flushPromises();
    expect(wrapper.text()).toContain('Not requested');
    expect(wrapper.text()).toContain('Initial sync is silent for 30 seconds');
    expect(wrapper.text()).not.toContain('feature is unavailable');
    expect(wrapper.text()).not.toContain('Hide message previews');
    const test=()=>wrapper.findAll('button').find(b=>b.text()==='Send test notification')!;
    expect(test().attributes('disabled')).toBeDefined();
    expect(invoke.mock.calls.some(c=>c[0]==='macos_notification_permission'||c[0]==='macos_notification_test')).toBe(false);
    await wrapper.findAll('button').find(b=>b.text()==='Allow macOS notifications')!.trigger('click');await flushPromises();
    expect(wrapper.text()).toContain('Allowed');expect(test().attributes('disabled')).toBeUndefined();
    await test().trigger('click');await flushPromises();expect(invoke).toHaveBeenCalledWith('macos_notification_test');
    wrapper.unmount();
  });
  it('keeps the test disabled when macOS denies notification permission',async()=>{
    accounts.macos=true;
    invoke.mockImplementation(async(name)=>name==='macos_notification_status'?{available:true,authorization:'denied',alerts_enabled:false,sound_enabled:false}:name==='desktop_snapshot'?structuredClone(desktop):name==='account_snapshot'?structuredClone(accounts):undefined);
    await useAccounts().refresh();await useDesktop().refresh();
    const wrapper=mount(DesktopPreferences,{props:{tab:'notifications'}});await flushPromises();
    expect(wrapper.text()).toContain('Denied');expect(wrapper.text()).toContain('System Settings');
    expect(wrapper.findAll('button').find(b=>b.text()==='Send test notification')!.attributes('disabled')).toBeDefined();
    wrapper.unmount();
  });
});
describe('macOS downloads',()=>{
  it('enables save preferences and completion history without unsupported transfer controls',async()=>{
    accounts.macos=true;
    desktop.downloads=[{id:'file',account_id:'a',name:'report.pdf',received:0,total:null,state:'downloading',saved_path:null}];
    await useAccounts().refresh();await useDesktop().refresh();
    const wrapper=mount(DesktopPreferences,{props:{tab:'downloads'}});
    expect(wrapper.text()).toContain('Ask where to save');
    expect(wrapper.text()).toContain('report.pdf');
    expect(wrapper.text()).toContain('Byte progress and cancellation');
    expect(wrapper.text()).not.toContain('feature is unavailable');
    expect(wrapper.findAll('button').some(b=>b.text()==='Cancel')).toBe(false);
    wrapper.unmount();
  });
});
describe('shell localization',()=>{
  it('resolves English, Simplified and Traditional Chinese including system variants',()=>{expect(resolveLanguage('system','zh-Hant-HK')).toBe('zh-TW');expect(resolveLanguage('system','zh-SG')).toBe('zh-CN');expect(resolveLanguage('en','zh-CN')).toBe('en');for(const value of Object.values(messages)){expect(value['zh-CN']).toBeTruthy();expect(value['zh-TW']).toBeTruthy();}setLanguage('zh-CN');expect(t('Settings')).toBe('设置');setLanguage('zh-TW');expect(t('Settings')).toBe('設定');});
  it('renders the complete production settings in Traditional Chinese',async()=>{accounts.settings.language='zh-TW';const wrapper=mount(App,{global:{plugins:[createPinia()]}});await flushPromises();await wrapper.get('[aria-label="設定"]').trigger('click');await flushPromises();expect(wrapper.get('[role="dialog"]').text()).toContain('隱私與安全');expect(wrapper.get('[role="dialog"]').text()).toContain('外觀');const button=wrapper.findAll('.settings-nav button').find(b=>b.text()==='通知')!;await button.trigger('click');expect(wrapper.get('[role="dialog"]').text()).toContain('隱藏訊息預覽');wrapper.unmount();});
});

describe('Linux desktop settings',()=>{
  it('offers private unread alerts only for WhatsApp and flags a missing notification service',async()=>{
    accounts.linux=true;
    accounts.accounts[1]!.platform='telegram';
    accounts.accounts[2]!.platform='discord';
    desktop.native_notifications=false;
    await useAccounts().refresh();
    await useDesktop().refresh();
    const wrapper=mount(DesktopPreferences,{props:{tab:'notifications'}});
    expect(wrapper.text()).toContain('No desktop notification service detected');
    expect(wrapper.text()).toContain('Account 1');
    expect(wrapper.text()).not.toMatch(/Account 2|Account 3|Windows/);
    expect(wrapper.text()).toContain('No WhatsApp account has alerts enabled');
    const toggle=wrapper.findAll('.setting-toggle').find(item=>item.text()==='Hide message previews')!;
    expect(toggle.get('input').element.checked).toBe(true);
    await toggle.get('input').setValue(false);
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('desktop_save',{config:expect.objectContaining({hide_previews:false})});
    wrapper.unmount();
  });

  it('opens a completed Linux GIF using only its download ID',async()=>{
    accounts.linux=true;
    desktop.downloads=[{id:'gif',account_id:'a',name:'clip.GIF',received:48,total:48,state:'completed',saved_path:'/tmp/clip.GIF'}];
    await useAccounts().refresh();
    await useDesktop().refresh();
    const wrapper=mount(DesktopPreferences,{props:{tab:'downloads'}});
    await wrapper.get('.download-item button').trigger('click');
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('desktop_open_animation',{id:'gif'});
    wrapper.unmount();
  });
  it('shows transfer progress and cancels only the selected Linux download',async()=>{
    accounts.linux=true;
    desktop.downloads=[{id:'file',account_id:'a',name:'report.pdf',received:12,total:48,state:'downloading',saved_path:null}];
    await useAccounts().refresh();
    await useDesktop().refresh();
    const wrapper=mount(DesktopPreferences,{props:{tab:'downloads'}});
    expect(wrapper.text()).not.toContain('Windows');
    expect(wrapper.get('progress').attributes('value')).toBe('12');
    await wrapper.get('.download-item button').trigger('click');
    await flushPromises();
    expect(invoke).toHaveBeenCalledWith('desktop_download_cancel',{id:'file'});
    wrapper.unmount();
  });
});
