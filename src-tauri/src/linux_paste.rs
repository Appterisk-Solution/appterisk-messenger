//! WebKitGTK can deliver an empty clipboardData for screenshots. Only read
//! image bytes for a native paste action in a focused provider view.
use crate::linux_profiles::active_origin;
use gtk::{
    gdk,
    glib::{self, Propagation, ToVariant},
    prelude::*,
};
use std::collections::HashMap;
use tauri::{AppHandle, Emitter};
use webkit2gtk::{
    ContextMenuAction, ContextMenuExt, ContextMenuItem, ContextMenuItemExt, HitTestResultExt,
    WebView, WebViewExt,
};

const MAX_IMAGE: i32 = 32 * 1024 * 1024;
const FORMATS: &[(&str, &str)] = &[
    ("image/png", "png"),
    ("image/jpeg", "jpg"),
    ("image/webp", "webp"),
    ("image/gif", "gif"),
];

fn shortcut(key: gdk::keys::Key, modifiers: gdk::ModifierType) -> bool {
    use gdk::{ModifierType, keys::constants};
    (modifiers == ModifierType::CONTROL_MASK && matches!(key, constants::v | constants::V))
        || (modifiers == ModifierType::SHIFT_MASK && key == constants::Insert)
}

fn origin(view: &WebView, app: &AppHandle, id: &str) -> Option<&'static str> {
    if !view.has_focus() {
        return None;
    }
    active_origin(view, app, id)
}

fn failed(app: &AppHandle, id: &str) {
    let _ = app.emit_to(
        "main",
        "account-error",
        serde_json::json!({
            "id": id,
            "message": "Could not paste this image. Try a smaller screenshot or attach the file."
        }),
    );
}

fn image_format(clipboard: &gtk::Clipboard) -> Option<(&'static str, &'static str)> {
    let targets = clipboard.wait_for_targets()?;
    FORMATS
        .iter()
        .copied()
        .find(|(mime, _)| targets.contains(&gdk::Atom::intern(mime)))
}

fn paste(view: &WebView, app: &AppHandle, id: &str) -> Propagation {
    let Some(expected) = origin(view, app, id) else {
        return Propagation::Proceed;
    };
    let clipboard = view.clipboard(&gdk::SELECTION_CLIPBOARD);
    let Some((mime, extension)) = image_format(&clipboard) else {
        return Propagation::Proceed;
    };
    let weak = view.downgrade();
    let app = app.clone();
    let id = id.to_owned();
    clipboard.request_contents(&gdk::Atom::intern(mime), move |_, data| {
        let Some(view) = weak.upgrade() else { return };
        if origin(&view, &app, &id) != Some(expected) {
            return;
        }
        if !(1..=MAX_IMAGE).contains(&data.length()) || data.format() != 8 {
            return failed(&app, &id);
        }
        // Pass the bytes as an argument in an isolated JS world. No clipboard
        // bridge, filesystem path, or script interpolation is exposed to the page.
        let args = HashMap::from([
            (
                "encoded",
                glib::base64_encode(&data.data()).as_str().to_variant(),
            ),
            ("mime", mime.to_variant()),
            ("extension", extension.to_variant()),
            ("expected", expected.to_variant()),
        ])
        .to_variant();
        view.call_async_javascript_function(
            include_str!("linux_paste.js"),
            Some(&args),
            Some("appterisk-paste"),
            None,
            None::<&gtk::gio::Cancellable>,
            move |result| {
                if result.is_err() {
                    failed(&app, &id);
                }
            },
        );
    });

    Propagation::Stop
}

pub fn attach(view: &WebView, app: AppHandle, id: String) {
    let handle = app.clone();
    let account = id.clone();
    view.connect_key_press_event(move |view, event| {
        if event.is_send_event()
            || !shortcut(
                event.keyval(),
                event.state() & gtk::accelerator_get_default_mod_mask(),
            )
        {
            return Propagation::Proceed;
        }
        paste(view, &handle, &account)
    });

    view.connect_context_menu(move |view, menu, _, hit| {
        if !hit.context_is_editable()
            || origin(view, &app, &id).is_none()
            || image_format(&view.clipboard(&gdk::SELECTION_CLIPBOARD)).is_none()
        {
            return false;
        }
        let Some((index, item)) = menu
            .items()
            .into_iter()
            .enumerate()
            .find(|(_, item)| item.stock_action() == ContextMenuAction::Paste)
        else {
            return false;
        };
        let action = gtk::gio::SimpleAction::new("paste-image", None);
        let weak = view.downgrade();
        let app = app.clone();
        let id = id.clone();
        action.connect_activate(move |_, _| {
            // Wait for GTK to dismiss the menu and return focus to the editor.
            let weak = weak.clone();
            let app = app.clone();
            let id = id.clone();
            glib::idle_add_local_once(move || {
                if let Some(view) = weak.upgrade() {
                    paste(&view, &app, &id);
                }
            });
        });
        menu.remove(&item);
        menu.insert(
            &ContextMenuItem::from_gaction(&action, "Paste image", None),
            index as i32,
        );
        false
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use gdk::{ModifierType as M, keys::constants as key};

    #[test]
    fn only_intercept_explicit_paste_shortcuts() {
        assert!(shortcut(key::v, M::CONTROL_MASK));
        assert!(shortcut(key::V, M::CONTROL_MASK));
        assert!(shortcut(key::Insert, M::SHIFT_MASK));
        assert!(!shortcut(key::v, M::empty()));
        assert!(!shortcut(key::v, M::CONTROL_MASK | M::SHIFT_MASK));
        assert!(!shortcut(key::c, M::CONTROL_MASK));
        assert!(!shortcut(key::Insert, M::CONTROL_MASK));
    }
}
