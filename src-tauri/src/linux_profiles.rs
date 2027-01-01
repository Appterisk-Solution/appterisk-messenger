//! Tauri packs Linux child views into a vertical GtkBox, where set_bounds is
//! ineffective. Keep the shell full-size and place accounts over its content slot.
use crate::desktop::{self, DesktopState};
use crate::probe::Bounds;
use gtk::prelude::*;
use std::path::PathBuf;
use tauri::{Manager, Webview};
use webkit2gtk::{WebViewExt, WebsiteDataManagerExt};

pub(crate) fn active_origin(
    view: &webkit2gtk::WebView,
    app: &tauri::AppHandle,
    id: &str,
) -> Option<&'static str> {
    if !view.is_mapped() || desktop::blocked(app) || crate::health::closing() {
        return None;
    }
    let state = app.try_state::<DesktopState>()?;
    let desktop = state.0.lock().ok()?;
    let platform = crate::platforms::available(&desktop.accounts.get(id)?.platform).ok()?;
    let uri = tauri::Url::parse(&view.uri()?).ok()?;
    platform.navigation(&uri).then_some(platform.origin)
}

pub fn setup(window: &tauri::Window) -> Result<(), String> {
    let container = window.default_vbox().map_err(|_| "Missing GTK container")?;
    let shell = container
        .children()
        .into_iter()
        .find(|widget| widget.is::<webkit2gtk::WebView>())
        .ok_or("Missing GTK shell")?;
    let overlay = gtk::Overlay::new();
    container.remove(&shell);
    overlay.add(&shell);
    container.pack_start(&overlay, true, true, 0);
    overlay.show();
    Ok(())
}

pub async fn attach(view: &Webview, path: PathBuf, account: String) -> Result<(), String> {
    let app = view.app_handle().clone();
    let (sender, receiver) = tokio::sync::oneshot::channel();
    view.with_webview(move |native| {
        let widget = native.inner();
        let result = (|| {
            let manager = widget
                .website_data_manager()
                .ok_or("Missing WebKit storage.")?;
            if manager.is_ephemeral()
                || manager.base_data_directory().as_deref() != path.to_str()
                || manager.base_cache_directory().as_deref() != path.to_str()
            {
                return Err("WebKit did not confirm separate persistent storage.");
            }
            let container = widget
                .parent()
                .and_then(|p| p.downcast::<gtk::Box>().ok())
                .ok_or("Missing GTK account container.")?;
            let overlay = container
                .children()
                .into_iter()
                .find_map(|child| child.downcast::<gtk::Overlay>().ok())
                .ok_or("Missing GTK account overlay.")?;
            attachment_check(&widget);
            crate::linux_drop::attach(&widget, app.clone(), account.clone());
            crate::linux_paste::attach(&widget, app.clone(), account.clone());
            crate::linux_notifications::attach(&widget, app, account.clone());
            crate::linux_downloads::attach(&widget, account)?;
            widget.hide();
            container.remove(&widget);
            widget.set_halign(gtk::Align::Fill);
            widget.set_valign(gtk::Align::Fill);
            overlay.add_overlay(&widget);
            Ok(())
        })();
        let _ = sender.send(result);
    })
    .map_err(|_| "Cannot access the WebKit view.")?;
    receiver
        .await
        .map_err(|_| "WebKit view closed.")?
        .map_err(String::from)
}

pub fn set_bounds(view: &Webview, bounds: Bounds) -> Result<(), String> {
    view.with_webview(move |native| {
        let widget = native.inner();
        widget.set_margin_start(bounds.x.round() as i32);
        widget.set_margin_top(bounds.y.round() as i32);
        if let Some(parent) = widget.parent() {
            widget.set_margin_end(
                (parent.allocated_width() - (bounds.x + bounds.width).round() as i32).max(0),
            );
            widget.set_margin_bottom(
                (parent.allocated_height() - (bounds.y + bounds.height).round() as i32).max(0),
            );
        }
    })
    .map_err(|_| "Could not resize the WebKit view.".into())
}

#[cfg(test)]
mod tests {
    use crate::profile_paths::browser_directory;
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt, path::Path};

    #[test]
    fn webkit_profile_paths_must_round_trip_as_utf8() {
        let path = Path::new("/tmp/个人/account-1");
        assert_eq!(browser_directory(path).unwrap(), path);
        let invalid = Path::new(OsStr::from_bytes(b"/tmp/\xff/account-1"));
        assert!(browser_directory(invalid).is_err());
    }
}

// Diagnostic output is limited to a fixed vocabulary, even if the page
// generates arbitrary events. No provider text or file paths are logged.
fn attachment_check(view: &webkit2gtk::WebView) {
    use webkit2gtk::{
        UserContentInjectedFrames, UserContentManagerExt, UserScript, UserScriptInjectionTime,
    };
    if !std::env::args().any(|arg| arg == "--attachment-check") {
        return;
    }
    let Some(manager) = view.user_content_manager() else {
        return;
    };
    const WORLD: &str = "appterisk-attachment-check";
    const HANDLER: &str = "attachmentCheck";
    let stages = [
        "ready",
        "drop",
        "picker",
        "pdf",
        "other-type",
        "send-control",
        "no-send-control",
        "frame-ready",
        "rendered",
        "render-failed",
        "promise-error",
        "script-error",
    ];
    manager.connect_script_message_received(Some(HANDLER), move |_, message| {
        if let Some(stage) = message
            .js_value()
            .and_then(|v| v.to_string().parse::<usize>().ok())
            .and_then(|code| stages.get(code))
        {
            eprintln!("Attachment check: {stage}");
        }
    });
    if manager.register_script_message_handler_in_world(HANDLER, WORLD) {
        manager.add_script(&UserScript::for_world(
            include_str!("linux_attachment_check.js"),
            UserContentInjectedFrames::TopFrame,
            UserScriptInjectionTime::Start,
            WORLD,
            &["https://web.whatsapp.com/*"],
            &[],
        ));
    }
    view.connect_run_file_chooser(|_, _| {
        eprintln!("Attachment check: chooser");
        false
    });
}
