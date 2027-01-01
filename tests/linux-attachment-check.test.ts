import { runInNewContext } from 'node:vm';
import { expect, it, vi } from 'vitest';
import check from '../src-tauri/src/linux_attachment_check.js?raw';

function start(origin: string) {
  const postMessage = vi.fn();
  const handlers = new Map<string, (event: object) => void>();
  runInNewContext(check, {
    location: {origin},
    window: {
      webkit: {messageHandlers: {attachmentCheck: {postMessage}}},
      addEventListener: (name: string, handler: (event: object) => void) => handlers.set(name, handler)
    },
    setTimeout: vi.fn()
  });
  return {handlers, postMessage};
}

it('limits the attachment check to WhatsApp and its document renderer', () => {
  expect(start('https://web.whatsapp.com.example.org').handlers.size).toBe(0);
  const {handlers, postMessage} = start('https://web.whatsapp.com');
  const data = {type:'RENDER_PDF_THUMBNAIL_RESPONSE',payload:{success:true, message:'private'}};
  handlers.get('message')!({origin:'https://example.org',data});
  expect(postMessage.mock.calls).toEqual([[0]]);
  handlers.get('message')!({origin:'https://webtp.whatsapp.net',data});
  expect(postMessage.mock.calls).toEqual([[0],[8]]);
});

it('reports only fixed stage codes, without file names or errors', () => {
  const {handlers, postMessage} = start('https://web.whatsapp.com');
  const files = [{type:'application/pdf', get name(){ throw new Error('filename accessed'); }}];
  handlers.get('drop')!({type:'drop',dataTransfer:{files}});
  handlers.get('change')!({type:'change',target:{files}});
  handlers.get('error')!({error:'private'});
  expect(postMessage.mock.calls).toEqual([[0],[1],[3],[2],[3],[11]]);
});
