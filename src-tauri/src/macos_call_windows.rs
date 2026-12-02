//! Managed same-account service windows for official web calling flows.
use tauri::{
    Manager, Webview, WebviewUrl, WebviewWindowBuilder,
    webview::{NewWindowFeatures, NewWindowResponse},
};

pub fn label(id: &str) -> String {
    format!("service-{id}")
}
fn blank(url: &tauri::Url) -> bool {
    url.as_str() == "about:blank"
}
fn allowed(url: &tauri::Url, origin: &str) -> bool {
    blank(url)
        || (url.origin().ascii_serialization() == origin
            && url.username().is_empty()
            && url.password().is_none())
}
pub fn inherited_blank(view: &Webview, id: &str) -> bool {
    view.label() == label(id)
        && view.url().is_ok_and(|u| blank(&u))
        && view
            .app_handle()
            .get_webview(&crate::accounts::label(id))
            .is_some_and(|parent| {
                let platform = view
                    .app_handle()
                    .try_state::<crate::desktop::DesktopState>()
                    .and_then(|s| {
                        s.0.lock().ok().and_then(|d| {
                            d.accounts
                                .get(id)
                                .and_then(|a| crate::platforms::get(&a.platform))
                        })
                    });
                platform.is_some_and(|p| parent.url().is_ok_and(|u| p.navigation(&u)))
            })
}
pub fn handle(
    app: &tauri::AppHandle,
    id: &str,
    url: &tauri::Url,
    features: NewWindowFeatures,
) -> Option<NewWindowResponse<tauri::Wry>> {
    let account = app
        .try_state::<crate::desktop::DesktopState>()
        .and_then(|s| s.0.lock().ok().and_then(|d| d.accounts.get(id).cloned()))?;
    let platform = crate::platforms::get(&account.platform)?;
    if !allowed(url, platform.origin) {
        return None;
    }
    Some(create(
        app,
        id,
        platform.origin,
        &format!("{} — {}", platform.name, account.name),
        features,
    ))
}
fn create(
    app: &tauri::AppHandle,
    id: &str,
    origin: &str,
    title: &str,
    features: NewWindowFeatures,
) -> NewWindowResponse<tauri::Wry> {
    if crate::desktop::locked(app) || crate::health::closing() {
        return NewWindowResponse::Deny;
    }
    if let Some(existing) = app.get_webview_window(&label(id)) {
        let _ = existing.set_focus();
        return NewWindowResponse::Deny;
    }
    let Ok(uuid) = uuid::Uuid::parse_str(id) else {
        return NewWindowResponse::Deny;
    };
    if uuid.is_nil() {
        return NewWindowResponse::Deny;
    }
    // SAFETY: Wry calls new-window handlers on the UI thread. Both retained
    // native objects belong to the opener; verify the store before any load.
    let (valid, identity) = unsafe {
        let parent = &features.opener().webview;
        let source = parent
            .URL()
            .and_then(|u| u.absoluteString())
            .and_then(|u| tauri::Url::parse(&u.to_string()).ok());
        let stores = [
            parent.configuration().websiteDataStore(),
            features.opener().target_configuration.websiteDataStore(),
        ];
        (
            source.is_some_and(|u| u.origin().ascii_serialization() == origin)
                && stores.iter().all(|s| {
                    s.isPersistent()
                        && s.identifier()
                            .is_some_and(|id| id.as_bytes() == *uuid.as_bytes())
                }),
            parent.customUserAgent().map(|ua| ua.to_string()),
        )
    };
    if !valid {
        return NewWindowResponse::Deny;
    }
    let origin = origin.to_owned();
    let navigation_origin = origin.clone();
    let permission_id = id.to_owned();
    let closed_label = label(id);
    let mut builder = WebviewWindowBuilder::new(
        app,
        label(id),
        WebviewUrl::External("about:blank".parse().unwrap()),
    )
    .window_features(features)
    .title(title)
    .inner_size(960.0, 720.0)
    .min_inner_size(400.0, 300.0)
    .visible(false)
    .devtools(false)
    .disable_drag_drop_handler()
    .on_navigation(move |url| allowed(url, &navigation_origin))
    .on_permission_request(move |view, kind| {
        crate::macos_media::request(view, &permission_id, kind)
    })
    .on_download(|_, _| false)
    .on_new_window(|_, _| NewWindowResponse::Deny);
    if let Some(identity) = identity {
        builder = builder.user_agent(&identity);
    }
    let Ok(window) = builder.build() else {
        return NewWindowResponse::Deny;
    };
    window.on_window_event({
        let app = app.clone();
        move |event| {
            if matches!(event, tauri::WindowEvent::CloseRequested { .. }) {
                if let Some(view) = app.get_webview(&closed_label) {
                    let _ = crate::macos_media::stop(&view);
                }
            }
        }
    });
    let check = window.clone();
    let id = id.to_owned();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let view: &Webview = check.as_ref();
        if crate::macos_profiles::verify(view, &id).await.is_ok()
            && !crate::desktop::locked(&app)
            && !crate::health::closing()
        {
            let _ = check.show();
            let _ = check.set_focus();
        } else {
            let _ = check.close();
        }
    });
    NewWindowResponse::Create { window }
}
pub fn close_account(app: &tauri::AppHandle, id: &str) {
    if let Some(window) = app.get_webview_window(&label(id)) {
        let view: &Webview = window.as_ref();
        let _ = crate::macos_media::stop(view);
        let _ = window.hide();
        let _ = window.close();
    }
}
pub fn close_all(app: &tauri::AppHandle) {
    for (name, _) in app.webview_windows() {
        if let Some(id) = name.strip_prefix("service-") {
            close_account(app, id);
        }
    }
}
#[cfg(debug_assertions)]
pub fn fixture(
    app: &tauri::AppHandle,
    id: &str,
    url: &tauri::Url,
    origin: &str,
    features: NewWindowFeatures,
) -> NewWindowResponse<tauri::Wry> {
    if crate::accounts::synthetic_mode() && allowed(url, origin) {
        create(app, id, origin, "Local call-window check", features)
    } else {
        NewWindowResponse::Deny
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn service_windows_are_origin_bound() {
        let origin = "https://web.whatsapp.com";
        for u in ["about:blank", "https://web.whatsapp.com/call"] {
            assert!(allowed(&u.parse().unwrap(), origin));
        }
        for u in [
            "about:blank#other",
            "file:///etc/passwd",
            "https://web.whatsapp.com.evil.test/",
            "https://web.whatsapp.com:8443/",
            "https://user:pass@web.whatsapp.com/",
            "data:text/html,example",
        ] {
            assert!(!allowed(&u.parse().unwrap(), origin));
        }
    }
}
