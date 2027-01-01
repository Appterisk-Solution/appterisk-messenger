/* global window, document, location, setTimeout */
// Opt-in, isolated world. Never send provider strings or file information.
(() => {
  if (location.origin !== 'https://web.whatsapp.com') return;
  const report = code => window.webkit.messageHandlers.attachmentCheck.postMessage(code);
  let attempt = 0;
  function start(event) {
    const files = event.type === 'drop' ? event.dataTransfer?.files : event.target?.files;
    if (!files?.length) return;
    const current = ++attempt;
    report(event.type === 'drop' ? 1 : 2);
    report(files[0].type === 'application/pdf' ? 3 : 4);
    for (const delay of [500, 3500, 12000]) {
      setTimeout(() => {
        if (attempt !== current || document.hidden) return;
        report(document.querySelector('[data-icon="send"],[data-icon="wds-ic-send-filled"]') ? 5 : 6);
      }, delay);
    }
  }
  window.addEventListener('drop', start, true);
  window.addEventListener('change', start, true);
  window.addEventListener('message', event => {
    if (event.origin !== 'https://webtp.whatsapp.net') return;
    if (event.data?.type === 'APP_READY') report(7);
    if (event.data?.type === 'RENDER_PDF_THUMBNAIL_RESPONSE') report(event.data.payload?.success ? 8 : 9);
  });
  window.addEventListener('unhandledrejection', () => { if (attempt) report(10); });
  window.addEventListener('error', e => { if (attempt && e.error) report(11); });
  report(0);
})();
