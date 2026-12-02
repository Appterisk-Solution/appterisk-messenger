//! Audio/video WebKit consent. Never automatically grant device access.
use crate::desktop::DesktopState;
use objc2_web_kit::{WKMediaCaptureState, WKWebView};
use tauri::{
    Manager, Webview,
    webview::{PermissionKind, PermissionResponse},
};

fn decision(
    kind: PermissionKind,
    trusted_origin: bool,
    locked: bool,
    blocked: bool,
) -> PermissionResponse {
    if matches!(kind, PermissionKind::Microphone | PermissionKind::Camera)
        && trusted_origin
        && !locked
        && !blocked
    {
        // Wry maps Default to WKPermissionDecision::Prompt, retaining WebKit's
        // actual requesting-origin/frame consent and the macOS privacy prompt.
        PermissionResponse::Default
    } else {
        PermissionResponse::Deny
    }
}
pub fn request(view: Webview, id: &str, kind: PermissionKind) -> PermissionResponse {
    let app = view.app_handle();
    let Ok(url) = view.url() else {
        return PermissionResponse::Deny;
    };
    let Some(state) = app.try_state::<DesktopState>() else {
        return PermissionResponse::Deny;
    };
    let Ok(d) = state.0.lock() else {
        return PermissionResponse::Deny;
    };
    let Some(account) = d.accounts.get(id) else {
        return PermissionResponse::Deny;
    };
    let Some(platform) = crate::platforms::get(&account.platform) else {
        return PermissionResponse::Deny;
    };
    let permission_name = match kind {
        PermissionKind::Microphone => "microphone",
        PermissionKind::Camera => "camera",
        _ => return PermissionResponse::Deny,
    };
    let denied = d.permissions.iter().any(|p| {
        p.account_id == id
            && p.origin == platform.origin
            && p.kind == permission_name
            && p.decision == "deny"
    });
    let locked = d.lock.locked || crate::health::closing();
    drop(d);
    decision(
        kind,
        platform.available
            && (platform.navigation(&url) || crate::macos_call_windows::inherited_blank(&view, id)),
        locked,
        denied,
    )
}
pub fn stop(view: &Webview) -> Result<(), String> {
    view.with_webview(|native| {
        // SAFETY: Tauri supplies the live WKWebView on its UI thread. None stops
        // capture; this never turns the device on or overrides consent.
        unsafe {
            (&*native.inner().cast::<WKWebView>())
                .setMicrophoneCaptureState_completionHandler(WKMediaCaptureState::None, None);
            (&*native.inner().cast::<WKWebView>())
                .setCameraCaptureState_completionHandler(WKMediaCaptureState::None, None);
        }
    })
    .map_err(|_| "Could not stop microphone capture".into())
}
pub fn stop_all(app: &tauri::AppHandle) {
    for (label, view) in app.webviews() {
        if label != "main" {
            let _ = stop(&view);
        }
    }
}
#[cfg(debug_assertions)]
pub fn fixture_request(kind: PermissionKind, trusted: bool, blocked: bool) -> PermissionResponse {
    decision(kind, trusted, false, blocked)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn microphone_prompts_only_for_an_unlocked_trusted_origin() {
        assert!(matches!(
            decision(PermissionKind::Microphone, true, false, false),
            PermissionResponse::Default
        ));
        for (trusted, locked, blocked) in [
            (false, false, false),
            (true, true, false),
            (true, false, true),
        ] {
            assert!(matches!(
                decision(PermissionKind::Microphone, trusted, locked, blocked),
                PermissionResponse::Deny
            ));
        }
        assert!(matches!(
            decision(PermissionKind::Camera, true, false, false),
            PermissionResponse::Default
        ));
        for kind in [PermissionKind::Notifications, PermissionKind::Other] {
            assert!(matches!(
                decision(kind, true, false, false),
                PermissionResponse::Deny
            ));
        }
    }
}
