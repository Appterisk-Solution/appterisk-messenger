/* global expected, mime, extension, encoded, document, location, atob, File, DataTransfer, ClipboardEvent */
// WebKit supplies the arguments in a private script world. Only the paste
// event crosses into the provider page, with the same file APIs as a drop.
(() => {
  if (location.origin !== expected || !document.hasFocus() || document.hidden) return;
  const editor = document.activeElement;
  if (!editor || !(editor.isContentEditable || editor.matches('textarea, [role="textbox"]'))) return;

  const raw = atob(encoded);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  const file = new File([bytes], 'pasted-image.' + extension, { type: mime });
  const transfer = new DataTransfer();
  transfer.items.add(file);
  editor.dispatchEvent(new ClipboardEvent('paste', {
    clipboardData: transfer, bubbles: true, cancelable: true, composed: true
  }));
})();
