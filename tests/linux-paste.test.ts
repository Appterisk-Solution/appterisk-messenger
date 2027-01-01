import { runInNewContext } from 'node:vm';
import { expect, it, vi } from 'vitest';
import paste from '../src-tauri/src/linux_paste.js?raw';

function editor() {
  const dispatchEvent = vi.fn();
  const files: File[] = [];
  const context = {
    expected: 'https://web.whatsapp.com',
    location: { origin: 'https://web.whatsapp.com' },
    document: {
      hasFocus: () => true,
      hidden: false,
      activeElement: { isContentEditable: true, matches: () => false, dispatchEvent }
    },
    encoded: 'iVBORw0KGgo=',
    mime: 'image/png',
    extension: 'png',
    atob, File,
    DataTransfer: class {
      items = { add: (file: File) => files.push(file) };
      files = files;
    },
    ClipboardEvent: class {
      constructor(public type: string, options: object) { Object.assign(this, options); }
    }
  };
  return { context, dispatchEvent, files };
}

it('pastes a single in-memory image file into the focused chat editor', () => {
  const { context, dispatchEvent, files } = editor();
  runInNewContext(paste, context);
  expect(dispatchEvent).toHaveBeenCalledTimes(1);
  expect(dispatchEvent).toHaveBeenCalledWith(expect.objectContaining({
    type: 'paste', bubbles: true, cancelable: true,
    clipboardData: expect.objectContaining({ files })
  }));
  expect(files).toHaveLength(1);
  expect(files[0]).toMatchObject({ name: 'pasted-image.png', type: 'image/png', size: 8 });
});

it('drops an image if the page navigates, hides, or loses its editor before delivery', () => {
  for (const change of ['origin', 'hidden', 'focus', 'editor']) {
    const { context, dispatchEvent, files } = editor();
    if (change === 'origin') context.location.origin = 'https://web.whatsapp.com.example.org';
    if (change === 'hidden') context.document.hidden = true;
    if (change === 'focus') context.document.hasFocus = () => false;
    if (change === 'editor') context.document.activeElement.isContentEditable = false;
    runInNewContext(paste, context);
    expect(files).toHaveLength(0);
    expect(dispatchEvent).not.toHaveBeenCalled();
  }
});
