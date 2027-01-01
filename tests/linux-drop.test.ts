import { runInNewContext } from 'node:vm';
import { expect, it, vi } from 'vitest';
import drop from '../src-tauri/src/linux_drop.js?raw';

function chat() {
  const dispatchEvent = vi.fn();
  const files: File[] = [];
  const context = {
    expected: 'https://web.whatsapp.com',
    location: { origin: 'https://web.whatsapp.com', href: 'https://web.whatsapp.com/' },
    setTimeout: (fn: () => void) => queueMicrotask(fn),
    document: { querySelector: vi.fn(), hidden: false, elementFromPoint: vi.fn(() => ({dispatchEvent})) },
    x: 150, y: 230, name: 'sample file.pdf', encoded: btoa('%PDF-1.7'),
    atob, File, Event,
    DataTransfer: class {
      items = { add: (file: File) => files.push(file) };
      files = files;
    },
    DragEvent: class {
      constructor(public type: string, options: object) { Object.assign(this, options); }
    }
  };
  return {context, files, dispatchEvent};
}

it('drops one PDF at the pointer in the visible chat', async () => {
  const {context, files, dispatchEvent} = chat();
  await runInNewContext(drop, context);
  expect(context.document.elementFromPoint).toHaveBeenCalledWith(150, 230);
  const events = dispatchEvent.mock.calls.map(([e]) => e.type);
  expect(events[0]).toBe('dragenter');
  expect(events).toContain('dragover');
  expect(events.filter(type => type === 'drop')).toHaveLength(1);
  expect(files).toHaveLength(1);
  expect(files[0]).toMatchObject({name:'sample file.pdf', type:'application/pdf', size:8});
  expect(dispatchEvent.mock.calls.at(-1)![0].dataTransfer.files).toBe(files);
});

it.each(['hidden','changed origin'])('withholds a PDF when the chat is %s', async change => {
  const {context, files, dispatchEvent} = chat();
  if (change === 'hidden') context.document.hidden = true;
  else context.location.origin = 'https://web.whatsapp.com.example.org';
  await runInNewContext(drop, context);
  expect(files).toHaveLength(0);
  expect(dispatchEvent).not.toHaveBeenCalled();
});

it('drops once on the document area that appears during hover', async () => {
  const {context, dispatchEvent, files} = chat();
  const zone = {dispatchEvent: vi.fn()};
  context.document.elementFromPoint
    .mockReturnValueOnce({dispatchEvent})
    .mockReturnValueOnce({dispatchEvent})
    .mockReturnValue(zone);
  await runInNewContext(drop, context);
  expect(dispatchEvent.mock.calls.some(([e]) => e.type === 'drop')).toBe(false);
  const drops = zone.dispatchEvent.mock.calls.filter(([e]) => e.type === 'drop');
  expect(drops).toHaveLength(1);
  expect(drops[0][0].dataTransfer.files).toBe(files);
});

it.each(['hidden', 'navigation'])('cancels a pending drop on %s', async change => {
  const {context, dispatchEvent} = chat();
  const pending = runInNewContext(drop, context);
  if (change === 'hidden') context.document.hidden = true;
  else context.location.href += 'another-chat';
  await pending;
  expect(dispatchEvent.mock.calls.some(([e]) => e.type === 'drop')).toBe(false);
});

it('selects the PDF once through the open WhatsApp document input', async () => {
  const {context, dispatchEvent, files} = chat();
  const picker = { accept: '*', files: [], dispatchEvent: vi.fn() };
  const photos = { accept: 'image/*,video/*', files: [], dispatchEvent: vi.fn() };
  context.document.querySelector.mockReturnValue({
    contains: () => true, querySelectorAll: () => [photos, picker]
  });
  await runInNewContext(drop, context);
  expect(picker.files).toBe(files);
  expect(picker.dispatchEvent.mock.calls.map(([e]) => e.type)).toEqual(['input', 'change']);
  expect(photos.dispatchEvent).not.toHaveBeenCalled();
  expect(dispatchEvent).not.toHaveBeenCalled();
});

it('preserves an existing document selection', async () => {
  const {context, dispatchEvent} = chat();
  const picker = { accept: '*', files: [new File([], 'existing.pdf')], dispatchEvent: vi.fn() };
  context.document.querySelector.mockReturnValue({
    contains: () => true, querySelectorAll: () => [picker]
  });
  await runInNewContext(drop, context);
  expect(picker.dispatchEvent).not.toHaveBeenCalled();
  expect(picker.files[0].name).toBe('existing.pdf');
  expect(dispatchEvent.mock.calls.filter(([e]) => e.type === 'drop')).toHaveLength(1);
});

it('uses the document picker when WhatsApp mounts it outside the chat after clicking Attach', async () => {
  const {context, dispatchEvent, files} = chat();
  const picker = {accept:'*', files:[], dispatchEvent:vi.fn()};
  const photo = {accept:'image/*', files:[], dispatchEvent:vi.fn()};
  let opened = false;
  const attach = {click:vi.fn(() => { opened = true; }), getAttribute:() => 'false'};
  const footer = {};
  const chatRoot = {
    contains: () => true,
    querySelectorAll: () => [],
    querySelector: (s:string) => s === 'footer' ? footer : {closest: () => attach}
  };
  context.document.querySelector.mockImplementation(s => s === '#main' ? chatRoot : null);
  Object.assign(context.document, {querySelectorAll: () => opened ? [photo, picker] : [photo]});
  expect(await runInNewContext(drop, context)).toBe('menu-picker');
  expect(attach.click).toHaveBeenCalledTimes(1);
  expect(picker.files).toBe(files);
  expect(picker.dispatchEvent.mock.calls.map(([e])=>e.type)).toEqual(['input','change']);
  expect(photo.dispatchEvent).not.toHaveBeenCalled();
  expect(dispatchEvent).not.toHaveBeenCalled();
});

it('fills the transient document input once and leaves later manual clicks untouched', async () => {
  const {context, dispatchEvent, files} = chat();
  const picker = {accept: '*', files: [], matches: () => true, dispatchEvent: vi.fn()};
  const preventDefault = vi.fn();
  const listeners = new Set<(event: object) => void>();
  const clickPicker = () => listeners.forEach(fn => fn({target: picker, preventDefault}));
  const menuItem = {click: vi.fn(clickPicker)};
  let opened = false;
  const attach = {click: () => { opened = true; }, getAttribute: () => 'false'};
  const footer = {};
  const chatRoot = {
    contains: () => true, querySelectorAll: () => [],
    querySelector: (s:string) => s === 'footer' ? footer : {closest: () => attach}
  };
  const icon = {closest: (s:string) => s.includes('role="menuitem"') ? menuItem : null};
  context.document.querySelector.mockImplementation(s => s === '#main' ? chatRoot : opened ? icon : null);
  Object.assign(context.document, {
    querySelectorAll: () => [],
    addEventListener: (_:string, handler: (e:object)=>void) => listeners.add(handler),
    removeEventListener: (_:string, handler: (e:object)=>void) => listeners.delete(handler)
  });
  expect(await runInNewContext(drop, context)).toBe('document-picker');
  expect(picker.files).toBe(files);
  expect(menuItem.click).toHaveBeenCalledTimes(1);
  expect(picker.dispatchEvent.mock.calls.map(([e])=>e.type)).toEqual(['input','change']);
  expect(dispatchEvent).not.toHaveBeenCalled();
  clickPicker();
  expect(preventDefault).toHaveBeenCalledTimes(1);
  expect(listeners.size).toBe(0);
});
