//! Forward WebKit notifications without storing provider text. Unread counts are a fallback.
//! Keep daemon IDs in memory so a click can only select the originating account.
use crate::{
    desktop::{self, DesktopState},
    desktop_policy::{clean_text, xml},
    unread_alerts::CountGate,
};
use gtk::{
    gio::{self, prelude::*},
    glib::{ToVariant, Variant},
};
use std::time::Duration;
use std::{collections::HashMap, sync::Mutex, time::Instant};
use tauri::{AppHandle, Manager};
use webkit2gtk::{
    NotificationExt, PermissionRequestExt, SecurityOrigin, WebContextExt, WebViewExt,
};

const SERVICE: &str = "org.freedesktop.Notifications";
#[derive(Default)]
struct Alerts {
    proxy: Option<gio::DBusProxy>,
    counts: CountGate,
    routes: HashMap<u32, String>,
    last_native: HashMap<String, Instant>,
}
type State = Mutex<Alerts>;

pub fn setup(app: &AppHandle) {
    app.manage(State::default());
    let app = app.clone();
    gio::DBusProxy::for_bus(
        gio::BusType::Session,
        gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES,
        None,
        SERVICE,
        "/org/freedesktop/Notifications",
        SERVICE,
        None::<&gio::Cancellable>,
        move |result| {
            let Ok(proxy) = result else { return };
            let handle = app.clone();
            proxy.connect_g_signal(move |_, _, signal, params| {
                let (id, activate) = match signal {
                    "ActionInvoked" => match params.get::<(u32, String)>() {
                        Some((id, key)) if key == "default" => (id, true),
                        _ => return,
                    },
                    "NotificationClosed" => match params.get::<(u32, u32)>() {
                        Some((id, _)) => (id, false),
                        _ => return,
                    },
                    _ => return,
                };
                let account = handle.state::<State>().lock().unwrap().routes.remove(&id);
                if activate && let Some(account) = account {
                    desktop::activate(&handle, &account, None);
                }
            });
            let handle = app.clone();
            proxy.connect_g_name_owner_notify(move |proxy| {
                handle.state::<State>().lock().unwrap().routes.clear();
                available(&handle, proxy);
            });
            app.state::<State>().lock().unwrap().proxy = Some(proxy.clone());
            available(&app, &proxy);
        },
    );
}

fn available(app: &AppHandle, proxy: &gio::DBusProxy) {
    if let Ok(mut d) = app.state::<DesktopState>().0.lock() {
        d.native_notifications = proxy.name_owner().is_some();
    }
    desktop::emit(app);
}

#[derive(Clone, Copy)]
struct Options {
    sound: bool,
    hide_previews: bool,
}

fn options(app: &AppHandle, id: &str) -> Option<Options> {
    let state = app.state::<DesktopState>();
    let d = state.0.lock().ok()?;
    let account = d.accounts.get(id)?;
    (d.native_notifications
        && !crate::health::closing()
        && !d.lock.locked
        && d.config.notifications
        && !d.config.dnd
        && account.notifications_enabled
        && account.platform == "whatsapp")
        .then_some(Options {
            sound: d.config.sound,
            hide_previews: d.config.hide_previews,
        })
}

fn close(proxy: &gio::DBusProxy, id: u32) {
    // Lock, preferences and shutdown can run on Tokio workers. Queue the
    // dismissal without attaching a callback to the GTK main context.
    let owner = proxy.name_owner();
    if owner.is_none() && proxy.name().is_some() {
        return; // The daemon left the bus. Its notification IDs are obsolete.
    }
    let message = gio::DBusMessage::new_method_call(
        owner.as_deref(),
        &proxy.object_path(),
        Some(SERVICE),
        "CloseNotification",
    );
    message
        .set_flags(gio::DBusMessageFlags::NO_REPLY_EXPECTED | gio::DBusMessageFlags::NO_AUTO_START);
    message.set_body(&(id,).to_variant());
    let _ = proxy
        .connection()
        .send_message(&message, gio::DBusSendMessageFlags::NONE);
}

pub fn prune(app: &AppHandle) {
    remove_matching(app, |id| options(app, id).is_none());
}

pub fn clear(app: &AppHandle) {
    remove_matching(app, |_| true);
}

fn remove_matching(app: &AppHandle, remove: impl Fn(&str) -> bool) {
    let Some(state) = app.try_state::<State>() else {
        return;
    };
    let (proxy, routes) = {
        let alerts = state.lock().unwrap();
        let Some(proxy) = alerts.proxy.clone() else {
            return;
        };
        (proxy, alerts.routes.clone())
    };
    for (number, id) in routes {
        if remove(&id) && state.lock().unwrap().routes.remove(&number).is_some() {
            close(&proxy, number);
        }
    }
}

pub fn reset(app: &AppHandle, id: &str) {
    if let Some(state) = app.try_state::<State>() {
        let mut alerts = state.lock().unwrap();
        alerts.counts.entries.remove(id);
        alerts.last_native.remove(id);
    }
}

fn enabled(app: &AppHandle, id: &str) -> bool {
    let state = app.state::<DesktopState>();
    let Ok(d) = state.0.lock() else { return false };
    d.config.notifications
        && d.accounts
            .get(id)
            .is_some_and(|a| a.platform == "whatsapp" && a.notifications_enabled)
        && !d
            .permissions
            .iter()
            .any(|p| p.account_id == id && p.kind == "notifications" && p.decision == "deny")
}

fn official(widget: &webkit2gtk::WebView) -> bool {
    widget
        .uri()
        .and_then(|uri| tauri::Url::parse(&uri).ok())
        .is_some_and(|url| crate::platforms::get("whatsapp").is_some_and(|wa| wa.navigation(&url)))
}

pub fn attach(widget: &webkit2gtk::WebView, app: AppHandle, id: String) {
    // Only this account's WebKit context receives the origin permission.
    if let Some(context) = widget.context() {
        let handle = app.clone();
        let account = id.clone();
        let initialize = move |context: &webkit2gtk::WebContext| {
            let Some(wa) = crate::platforms::get("whatsapp") else {
                return;
            };
            let origin = SecurityOrigin::for_uri(wa.entry_url);
            if enabled(&handle, &account) {
                context.initialize_notification_permissions(&[&origin], &[]);
            } else {
                context.initialize_notification_permissions(&[], &[]);
            }
        };
        initialize(&context);
        context.connect_initialize_notification_permissions(initialize);
    }
    let handle = app.clone();
    let account = id.clone();
    widget.connect_permission_request(move |view, request| {
        if request.is::<webkit2gtk::NotificationPermissionRequest>()
            && official(view)
            && enabled(&handle, &account)
        {
            request.allow();
        } else {
            request.deny();
        }
        true
    });
    widget.connect_show_notification(move |view, notification| {
        // Always suppress WebKit's default libnotify handler, even when muted.
        if !official(view) || !enabled(&app, &id) {
            return true;
        }
        desktop::incoming(&app, &id);
        let Some(settings) = options(&app, &id) else {
            return true;
        };
        app.state::<State>()
            .lock()
            .unwrap()
            .last_native
            .insert(id.clone(), Instant::now());
        if settings.hide_previews {
            send(&app, &id, None);
        } else {
            let sender = notification.title().unwrap_or_default();
            let body = notification.body().unwrap_or_default();
            send(&app, &id, Some((&sender, &body)));
        }
        true
    });
}

fn payload(replace: u32, settings: Options, message: Option<(&str, &str)>) -> Variant {
    let hints = HashMap::from([("suppress-sound", (!settings.sound).to_variant())]);
    let mut title = String::from("WhatsApp");
    let mut body = String::from("New unread activity");
    if let Some((sender, text)) = message.filter(|_| !settings.hide_previews) {
        let sender = clean_text(sender, 96);
        if !sender.trim().is_empty() {
            title = format!("WhatsApp — {sender}");
        }
        // Freedesktop notification bodies may be interpreted as markup.
        let text = clean_text(&text.replace(['\n', '\r'], " "), 512);
        if !text.trim().is_empty() {
            body = xml(&text);
        }
    }
    (
        "Appterisk Messenger",
        replace,
        "appterisk-messenger",
        title,
        body,
        vec!["default", "Open account"],
        hints,
        -1i32,
    )
        .to_variant()
}

pub fn observed(app: &AppHandle, id: &str, count: u32) {
    let Some(state) = app.try_state::<State>() else {
        return;
    };
    if count == 0 {
        remove_matching(app, |account| account == id);
    }
    let allowed = options(app, id).is_some();
    if !state
        .lock()
        .unwrap()
        .counts
        .observe(id, count, allowed, Instant::now())
    {
        return;
    }
    // Give a notification with real message text priority over a title change.
    let app = app.clone();
    let id = id.to_owned();
    gtk::glib::timeout_add_local_once(Duration::from_millis(1500), move || {
        let recent = app
            .state::<State>()
            .lock()
            .unwrap()
            .last_native
            .get(&id)
            .is_some_and(|when| when.elapsed() < Duration::from_secs(4));
        let unread = app
            .state::<DesktopState>()
            .0
            .lock()
            .ok()
            .is_some_and(|d| d.unread.get(&id).is_some_and(|u| u.unread));
        if !recent && unread {
            send(&app, &id, None);
        }
    });
}

fn send(app: &AppHandle, id: &str, message: Option<(&str, &str)>) {
    let Some(settings) = options(app, id) else {
        return;
    };
    let preview = message.is_some() && !settings.hide_previews;
    let state = app.state::<State>();
    let (proxy, replace) = {
        let alerts = state.lock().unwrap();
        let Some(proxy) = alerts.proxy.clone() else {
            return;
        };
        let replace = alerts
            .routes
            .iter()
            .find(|(_, account)| *account == id)
            .map_or(0, |(n, _)| *n);
        (proxy, replace)
    };
    let handle = app.clone();
    let id = id.to_owned();
    let callback_proxy = proxy.clone();
    proxy.call(
        "Notify",
        Some(&payload(replace, settings, message)),
        gio::DBusCallFlags::NONE,
        3000,
        None::<&gio::Cancellable>,
        move |result| {
            let Some((number,)) = result.ok().and_then(|v| v.get::<(u32,)>()) else {
                return;
            };
            if options(&handle, &id).is_none_or(|current| preview && current.hide_previews) {
                close(&callback_proxy, number);
                return;
            }
            let state = handle.state::<State>();
            let mut alerts = state.lock().unwrap();
            alerts.routes.remove(&replace);
            alerts.routes.insert(number, id);
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worker_can_close_a_notification_while_gtk_owns_the_context() {
        use std::{io::Read, os::unix::net::UnixStream};
        // A private peer keeps the test away from the user's notification daemon.
        let (sender, mut receiver) = UnixStream::pair().unwrap();
        receiver
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        // SAFETY: from_fd consumes the sole owner of a connected Unix socket.
        let stream = unsafe { gio::Socket::from_fd(sender) }
            .unwrap()
            .connection_factory_create_connection();
        let connection = gio::DBusConnection::new_sync(
            &stream,
            None,
            gio::DBusConnectionFlags::NONE,
            None,
            None::<&gio::Cancellable>,
        )
        .unwrap();
        let proxy = gio::DBusProxy::new_sync(
            &connection,
            gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES
                | gio::DBusProxyFlags::DO_NOT_CONNECT_SIGNALS,
            None,
            None,
            "/org/freedesktop/Notifications",
            SERVICE,
            None::<&gio::Cancellable>,
        )
        .unwrap();
        let context = gtk::glib::MainContext::default();
        let _owner = context.acquire().unwrap();
        std::thread::spawn(move || close(&proxy, 17))
            .join()
            .unwrap();
        let mut bytes = vec![0; 16];
        receiver.read_exact(&mut bytes).unwrap();
        bytes.resize(gio::DBusMessage::bytes_needed(&bytes).unwrap() as usize, 0);
        receiver.read_exact(&mut bytes[16..]).unwrap();
        let message = gio::DBusMessage::from_blob(&bytes, gio::DBusCapabilityFlags::NONE).unwrap();
        assert_eq!(message.member().as_deref(), Some("CloseNotification"));
        assert_eq!(message.body().unwrap().get::<(u32,)>(), Some((17,)));
        assert!(
            message
                .flags()
                .contains(gio::DBusMessageFlags::NO_REPLY_EXPECTED)
        );
    }

    #[test]
    fn freedesktop_payload_uses_the_expected_signature_and_sound_hint() {
        let payload = payload(
            42,
            Options {
                sound: false,
                hide_previews: true,
            },
            None,
        );
        assert_eq!(payload.type_().as_str(), "(susssasa{sv}i)");
        assert_eq!(payload.child_get::<u32>(1), 42);
        let hints = payload.child_get::<HashMap<String, Variant>>(6);
        assert_eq!(hints["suppress-sound"].get::<bool>(), Some(true));
    }

    #[test]
    fn only_show_provider_text_when_previews_are_enabled() {
        let mut settings = Options {
            sound: true,
            hide_previews: false,
        };
        let content = Some(("Sam", "Tea <b> & coffee?\n☕"));
        let shown = payload(0, settings, content);
        assert_eq!(shown.child_get::<String>(3), "WhatsApp — Sam");
        assert_eq!(
            shown.child_get::<String>(4),
            "Tea &lt;b&gt; &amp; coffee? ☕"
        );
        settings.hide_previews = true;
        assert_eq!(payload(0, settings, content), payload(0, settings, None));
    }
}
