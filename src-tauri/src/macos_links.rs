//! Public WebKit navigation metadata distinguishes clicked links from background
//! frame loads. Forward the pinned Wry delegate's other callbacks unchanged.
use block2::DynBlock;
use objc2::{
    DeclaredClass, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::ProtocolObject,
};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol};
use objc2_web_kit::*;
use std::{cell::RefCell, collections::HashMap};
use tauri::{Manager, Webview};

struct Ivars {
    original: Retained<ProtocolObject<dyn WKNavigationDelegate>>,
    app: tauri::AppHandle,
    origin: String,
    service: bool,
    label: String,
    handed_off: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
fn external(url: &tauri::Url, origin: &str, clicked: bool, blank_service: bool) -> bool {
    (clicked || blank_service)
        && crate::accounts::external_url(url)
        && url.origin().ascii_serialization() != origin
        && !crate::macos_profiles::document_frame(url, origin)
}
define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AppteriskLinkNavigationDelegate"]
    #[ivars = Ivars]
    struct LinkDelegate;
    unsafe impl NSObjectProtocol for LinkDelegate {}
    unsafe impl WKNavigationDelegate for LinkDelegate {
        #[unsafe(method(webView:decidePolicyForNavigationAction:decisionHandler:))]
        fn policy(
            &self,
            view: &WKWebView,
            action: &WKNavigationAction,
            handler: &DynBlock<dyn Fn(WKNavigationActionPolicy)>,
        ) {
            // SAFETY: WebKit invokes these public delegates on its UI thread.
            unsafe {
                let url = action
                    .request()
                    .URL()
                    .and_then(|u| u.absoluteString())
                    .and_then(|u| tauri::Url::parse(&u.to_string()).ok());
                let clicked = action.navigationType() == WKNavigationType::LinkActivated;
                let blank = self.ivars().service
                    && view
                        .URL()
                        .and_then(|u| u.absoluteString())
                        .is_some_and(|u| u.to_string() == "about:blank")
                    && action.sourceFrame().is_some_and(|f| f.isMainFrame())
                    && action.targetFrame().is_some_and(|f| f.isMainFrame());
                if !action.shouldPerformDownload()
                    && url
                        .as_ref()
                        .is_some_and(|u| external(u, &self.ivars().origin, clicked, blank))
                {
                    if !crate::desktop::locked(&self.ivars().app) && !crate::health::closing() {
                        let url = url.unwrap();
                        if !crate::deep_links::incoming(&self.ivars().app, url.as_str())
                            && open::that_detached(url.as_str()).is_err()
                        {
                            crate::health::log(
                                &self.ivars().app,
                                "macos_external_link_failed",
                                serde_json::json!({"url_logged":false}),
                            );
                        }
                    }
                    if blank {
                        self.ivars()
                            .handed_off
                            .store(true, std::sync::atomic::Ordering::SeqCst);
                        if let Some(window) =
                            self.ivars().app.get_webview_window(&self.ivars().label)
                        {
                            tauri::async_runtime::spawn(async move {
                                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                                crate::macos_links::detach(window.as_ref());
                                let _ = window.hide();
                                let _ = window.close();
                            });
                        }
                    }
                    handler.call((WKNavigationActionPolicy::Cancel,));
                } else {
                    self.ivars()
                        .original
                        .webView_decidePolicyForNavigationAction_decisionHandler(
                            view, action, handler,
                        );
                }
            }
        }
        #[unsafe(method(webView:decidePolicyForNavigationResponse:decisionHandler:))]
        fn response(
            &self,
            view: &WKWebView,
            response: &WKNavigationResponse,
            handler: &DynBlock<dyn Fn(WKNavigationResponsePolicy)>,
        ) {
            unsafe {
                self.ivars()
                    .original
                    .webView_decidePolicyForNavigationResponse_decisionHandler(
                        view, response, handler,
                    );
            }
        }
        #[unsafe(method(webView:didFinishNavigation:))]
        fn finished(&self, view: &WKWebView, navigation: Option<&WKNavigation>) {
            unsafe {
                self.ivars()
                    .original
                    .webView_didFinishNavigation(view, navigation);
            }
        }
        #[unsafe(method(webView:didCommitNavigation:))]
        fn committed(&self, view: &WKWebView, navigation: Option<&WKNavigation>) {
            unsafe {
                self.ivars()
                    .original
                    .webView_didCommitNavigation(view, navigation);
            }
        }
        #[unsafe(method(webView:navigationAction:didBecomeDownload:))]
        fn action_download(
            &self,
            view: &WKWebView,
            action: &WKNavigationAction,
            download: &WKDownload,
        ) {
            unsafe {
                self.ivars()
                    .original
                    .webView_navigationAction_didBecomeDownload(view, action, download);
            }
        }
        #[unsafe(method(webView:navigationResponse:didBecomeDownload:))]
        fn response_download(
            &self,
            view: &WKWebView,
            response: &WKNavigationResponse,
            download: &WKDownload,
        ) {
            unsafe {
                self.ivars()
                    .original
                    .webView_navigationResponse_didBecomeDownload(view, response, download);
            }
        }
        #[unsafe(method(webViewWebContentProcessDidTerminate:))]
        fn terminated(&self, view: &WKWebView) {
            unsafe {
                self.ivars()
                    .original
                    .webViewWebContentProcessDidTerminate(view);
            }
        }
    }
);
thread_local! {static DELEGATES: RefCell<HashMap<String,Retained<LinkDelegate>>>=RefCell::new(HashMap::new());}
pub async fn attach(view: &Webview, origin: &str, service: bool) -> Result<(), String> {
    finish(prepare(view, origin, service)?).await
}
pub struct Attachment {
    ready: tokio::sync::oneshot::Receiver<Result<(), &'static str>>,
    pub handed_off: std::sync::Arc<std::sync::atomic::AtomicBool>,
}
pub fn prepare(view: &Webview, origin: &str, service: bool) -> Result<Attachment, String> {
    let app = view.app_handle().clone();
    let label = view.label().to_owned();
    let origin = origin.to_owned();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let handed_off = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let observed = handed_off.clone();
    view.with_webview(move |native| {
        let result = (|| {
            let mtm = MainThreadMarker::new().ok_or("Link adapter requires UI thread")?;
            unsafe {
                let view = &*native.inner().cast::<WKWebView>();
                let original = view
                    .navigationDelegate()
                    .ok_or("Missing WebKit navigation delegate")?;
                let delegate = LinkDelegate::alloc(mtm).set_ivars(Ivars {
                    original,
                    app,
                    origin,
                    service,
                    label: label.clone(),
                    handed_off: observed,
                });
                let delegate: Retained<LinkDelegate> = msg_send![super(delegate), init];
                view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*delegate)));
                DELEGATES.with(|d| d.borrow_mut().insert(label, delegate));
            }
            Ok(())
        })();
        let _ = tx.send(result);
    })
    .map_err(|_| "Cannot install Mac link adapter")?;
    Ok(Attachment {
        ready: rx,
        handed_off,
    })
}
pub async fn finish(attachment: Attachment) -> Result<(), String> {
    tokio::time::timeout(std::time::Duration::from_secs(10), attachment.ready)
        .await
        .map_err(|_| "Mac link adapter timed out")?
        .map_err(|_| "Mac link adapter unavailable")?
        .map_err(str::to_owned)
}
pub fn detach(view: &Webview) {
    let label = view.label().to_owned();
    let _ = view.with_webview(move |native| {
        DELEGATES.with(|d| {
            if let Some(delegate) = d.borrow_mut().remove(&label) {
                unsafe {
                    (&*native.inner().cast::<WKWebView>())
                        .setNavigationDelegate(Some(&delegate.ivars().original));
                }
            }
        });
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_clicked_external_web_links_or_blank_service_handoffs_open() {
        let origin = "https://web.whatsapp.com";
        let url = "https://example.com/".parse().unwrap();
        assert!(external(&url, origin, true, false));
        assert!(external(&url, origin, false, true));
        assert!(!external(&url, origin, false, false));
        for value in [
            "https://web.whatsapp.com/",
            "https://webtp.whatsapp.net/pdf-viewer/",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,x",
            "https://user:pass@example.com/",
        ] {
            assert!(
                !external(&value.parse().unwrap(), origin, true, false),
                "{value}"
            );
        }
    }
}
