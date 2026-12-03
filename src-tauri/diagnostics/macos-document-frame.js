/* global File, __PDF_BYTES__, setInterval, clearInterval */
// Disposable, unlinked fixture only. No documents, credentials or provider records.
(() => {
 if (window.top!==window) return;
 window.addEventListener('DOMContentLoaded',()=>{
  const host=document.createElement('main');host.style='position:fixed;inset:0;background:white;color:black;z-index:2147483647;padding:20px';
  const title=document.createElement('h1');title.textContent='Official document-frame readiness check';host.append(title);
  const result=document.createElement('p');result.textContent='Waiting for the official viewer to initialize. Only a generated test PDF will be supplied to the official renderer.';host.append(result);
  const frame=document.createElement('iframe');frame.title='Official empty document viewer';frame.style='width:95%;height:350px';frame.src='https://webtp.whatsapp.net/pdf-viewer/?locale=en_US';host.append(frame);document.body.append(host);
  const origin='https://webtp.whatsapp.net';let done=false;
  const thumbnail=document.createElement('iframe');thumbnail.title='Official synthetic PDF renderer';thumbnail.style='width:95%;height:200px';thumbnail.src=origin+'/pdf-thumbnail/?locale=en_US';host.append(thumbnail);
  let submitted=false;
  window.addEventListener('message',e=>{
    if(e.origin!==origin||e.source!==thumbnail.contentWindow)return;
    if(e.data?.type==='APP_READY'&&!submitted){submitted=true;const file=new File([new Uint8Array(__PDF_BYTES__)],'synthetic.pdf',{type:'application/pdf'});thumbnail.contentWindow.postMessage({type:'RENDER_PDF_THUMBNAIL',payload:{file,fileName:'synthetic.pdf',width:320,height:240,requestId:'synthetic-test'},id:crypto.randomUUID(),timestamp:Date.now()},origin);}
    if(e.data?.type==='RENDER_PDF_THUMBNAIL_RESPONSE'&&e.data.payload?.requestId==='synthetic-test'){
      const pass=e.data.payload.success===true&&e.data.payload.numPages===1;
      result.textContent=pass?'PASS: official renderer decoded the generated PDF.':'FAIL: official renderer rejected the generated PDF.';
      document.title=pass?'DOCUMENT_FRAME_RENDERED':'DOCUMENT_FRAME_RENDER_FAILED';
    }
  });
  const thumbnailTimer=setInterval(()=>{if(submitted)clearInterval(thumbnailTimer);else thumbnail.contentWindow?.postMessage({type:'GET_APP_READY',payload:{},id:crypto.randomUUID(),timestamp:Date.now()},origin);},500);
  setTimeout(()=>clearInterval(thumbnailTimer),45000);

  const timer=setInterval(()=>frame.contentWindow?.postMessage({type:'GET_APP_READY',payload:{},id:crypto.randomUUID(),timestamp:Date.now()},origin),500);
  window.addEventListener('message',e=>{if(e.source===frame.contentWindow&&e.origin===origin&&e.data?.type==='APP_READY'){done=true;clearInterval(timer);result.textContent='PASS: official viewer initialized and replied from its expected origin.';document.title='DOCUMENT_FRAME_READY';}});
  setTimeout(()=>{if(!done){clearInterval(timer);result.textContent='FAIL: official viewer did not reply before the timeout.';document.title='DOCUMENT_FRAME_TIMEOUT';}},45000);
 });
})();
