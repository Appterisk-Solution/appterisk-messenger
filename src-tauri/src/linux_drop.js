/* global expected, name, encoded, x, y, location, document, atob, File, Event, DataTransfer, DragEvent, setTimeout */
(async () => {
  const page = location.href;
  const visible = () => location.origin === expected && location.href === page && !document.hidden;
  if (!visible()) return;
  const raw = atob(encoded);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  const dataTransfer = new DataTransfer();
  dataTransfer.items.add(new File([bytes], name, { type: 'application/pdf' }));
  // WhatsApp can mount its document input in a menu outside #main.
  // Use a single unambiguous picker and leave the send action to the user.
  let route = 'drop-outside';
  if (expected === 'https://web.whatsapp.com') {
    const chat = document.querySelector('#main');
    if (chat?.contains(document.elementFromPoint(x, y))) {
      route = 'no-attach';
      const acceptsPdf = input => !input.files.length && !input.webkitdirectory &&
        input.accept.toLowerCase().split(',').some(type =>
          ['*', '*/*', '.pdf', 'application/pdf'].includes(type.trim()));
      const select = input => {
        input.files = dataTransfer.files;
        if (input.files.length !== 1) return false;
        input.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
        input.dispatchEvent(new Event('change', { bubbles: true }));
        return true;
      };
      const picker = root => {
        const inputs = [...root.querySelectorAll('input[type="file"][multiple]:enabled')].filter(acceptsPdf);
        return inputs.length === 1 ? inputs[0] : null;
      };
      const local = picker(chat);
      if (local && select(local)) return 'picker';
      const attach = chat.querySelector?.('footer [data-icon="plus-rounded"], footer [data-icon="plus"], footer [data-icon="clip"], footer [data-icon="attach-menu-plus"], footer [data-icon="wds-ic-plus"], footer [data-icon="plus-refreshed"], footer [aria-label="Attach"]')
        ?.closest('button, [role="button"]');
      if (attach) {
        route = 'no-document';
        const composer = chat.querySelector('footer');
        const unchanged = () => visible() && document.querySelector('#main') === chat &&
          chat.querySelector('footer') === composer;
        const docButton = () => {
          const icon = document.querySelector(
            '[data-icon="attach-document"], [data-icon="wds-ic-document-filled"], [data-icon="attach-doc"], [data-icon="document-filled-refreshed"], [role="menuitem"][aria-label="Document"]'
          );
          if (!icon || icon.closest('[data-id], [role="row"]')) return null;
          return icon.closest('button, [role="button"], [role="menuitem"], li');
        };
        const existing = new Set(document.querySelectorAll('input[type="file"]'));
        const opened = !docButton() && attach.getAttribute('aria-expanded') !== 'true';
        if (opened) attach.click();
        for (let step = 0; step < 15; step++) {
          await new Promise(resolve => setTimeout(resolve, 40));
          if (!unchanged()) return;
          const button = docButton();
          const input = picker(document);
          if (input && (!existing.has(input) || input.closest('[role="menu"]') ||
            (button && ['*', '*/*'].includes(input.accept)))) {
            if (select(input)) return 'menu-picker';
          }
          if (button && step >= 3) {
            // Some clients create the input only inside the Document click.
            // Handle that click synchronously, without redirecting future file dialogs.
            let selected = null;
            const capture = event => {
              const field = event.target;
              if (field.matches?.('input[type="file"]:enabled') && acceptsPdf(field)) {
                event.preventDefault();
                selected = field;
              }
            };
            document.addEventListener('click', capture, true);
            try { button.click(); } finally { document.removeEventListener('click', capture, true); }
            if (selected && unchanged() && select(selected)) return 'document-picker';
            return 'document-activated';
          }
        }
        if (opened && attach.getAttribute('aria-expanded') === 'true') attach.click();
      }
    }
  }
  const send = (target, type, relatedTarget = null) => {
    target.dispatchEvent(new DragEvent(type, {
      dataTransfer, relatedTarget, clientX: x, clientY: y, bubbles: true, cancelable: true, composed: true
    }));
  };

  // Chat apps can mount a separate document drop zone after dragenter.
  // Keep hovering while it renders, then drop once on the current element.
  let previous = null;
  for (let step = 0; step <= 6; step++) {
    if (!visible()) return;
    const target = document.elementFromPoint(x, y);
    if (!target) return;
    if (target !== previous) {
      send(target, 'dragenter', previous);
      if (previous) send(previous, 'dragleave', target);
      previous = target;
    }
    send(target, 'dragover');
    if (step === 6) {
      if (visible()) send(target, 'drop');
      return route;
    }
    await new Promise(resolve => setTimeout(resolve, 40));
  }
})()
