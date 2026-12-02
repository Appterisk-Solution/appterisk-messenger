//! Native unread-activity alerts, sourced only from validated WhatsApp titles.
//! No provider JS bridge, message scraping, fabricated message counts or previews.
use crate::{
    desktop::{self, DesktopState},
    desktop_policy::{self, Unread},
};
use block2::{DynBlock, RcBlock};
use objc2::{
    AnyThread, DeclaredClass, define_class, msg_send,
    rc::Retained,
    runtime::{Bool, ProtocolObject},
};
use objc2_foundation::{NSArray, NSBundle, NSError, NSObject, NSObjectProtocol, NSString};
use objc2_user_notifications::*;
use serde::Serialize;
use std::{
    cell::RefCell,
    collections::HashMap,
    ptr::NonNull,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tauri::Manager;

const PREFIX: &str = "appterisk.unread.";
const TEST: &str = "appterisk.notification-test";
const WARMUP: Duration = Duration::from_secs(30);
const COOLDOWN: Duration = Duration::from_secs(10);

#[derive(Default)]
struct CountGate {
    entries: HashMap<String, CountBaseline>,
}
struct CountBaseline {
    count: u32,
    ready: Instant,
    last_alert: Option<Instant>,
}
impl CountGate {
    fn observe(&mut self, id: &str, count: u32, allowed: bool, now: Instant) -> bool {
        let Some(entry) = self.entries.get_mut(id) else {
            self.entries.insert(
                id.into(),
                CountBaseline {
                    count,
                    ready: now + WARMUP,
                    last_alert: None,
                },
            );
            return false;
        };
        let increased = count > entry.count;
        entry.count = count; // Also advance while disabled/DND, preventing a backlog on enable.
        if !allowed
            || !increased
            || now < entry.ready
            || entry
                .last_alert
                .is_some_and(|last| now.duration_since(last) < COOLDOWN)
        {
            return false;
        }
        entry.last_alert = Some(now);
        true
    }
}
#[derive(Default)]
pub struct NotificationState {
    available: AtomicBool,
    counts: Mutex<CountGate>,
}
#[derive(Clone, Serialize)]
pub struct Status {
    available: bool,
    pub(crate) authorization: &'static str,
    pub(crate) alerts_enabled: bool,
    sound_enabled: bool,
}
impl Status {
    fn unavailable() -> Self {
        Self {
            available: false,
            authorization: "unavailable",
            alerts_enabled: false,
            sound_enabled: false,
        }
    }
}
struct DelegateIvars {
    app: tauri::AppHandle,
}
define_class!(
    #[unsafe(super(NSObject))]
    #[name = "AppteriskMacNotificationDelegate"]
    #[ivars = DelegateIvars]
    struct NotificationDelegate;
    unsafe impl NSObjectProtocol for NotificationDelegate {}
    unsafe impl UNUserNotificationCenterDelegate for NotificationDelegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn present(
            &self,
            _center: &UNUserNotificationCenter,
            notification: &UNNotification,
            completion: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            let request = notification.request();
            let identifier = request.identifier().to_string();
            let mut options = UNNotificationPresentationOptions::empty();
            if permitted(
                &self.ivars().app,
                route(&identifier).as_deref(),
                identifier == TEST,
            ) {
                options = UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List;
                if request.content().sound().is_some() {
                    options |= UNNotificationPresentationOptions::Sound;
                }
            }
            completion.call((options,));
        }
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn response(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            completion: &DynBlock<dyn Fn()>,
        ) {
            // SAFETY: Apple's exported action identifier is immutable and valid for process lifetime.
            let clicked =
                &*response.actionIdentifier() == unsafe { UNNotificationDefaultActionIdentifier };
            #[cfg(debug_assertions)]
            if crate::accounts::synthetic_mode() {
                crate::health::log(
                    &self.ivars().app,
                    "macos_notification_test_response",
                    serde_json::json!({"default_action":clicked,"account_route":route(&response.notification().request().identifier().to_string()).is_some()}),
                );
            }
            if clicked {
                let identifier = response.notification().request().identifier().to_string();
                let app = self.ivars().app.clone();
                let a = app.clone();
                if let Some(id) = route(&identifier) {
                    let _ = app.run_on_main_thread(move || {
                        // activate validates account existence and defers selection while locked.
                        desktop::activate(&a, &id, None);
                    });
                } else if identifier == TEST {
                    let _ = app.run_on_main_thread(move || desktop::restore(&a, true));
                }
            }
            completion.call(());
        }
    }
);
thread_local! { static DELEGATE: RefCell<Option<Retained<NotificationDelegate>>> = const { RefCell::new(None) }; }

fn route(identifier: &str) -> Option<String> {
    let raw = identifier.strip_prefix(PREFIX)?;
    let id = uuid::Uuid::parse_str(raw).ok()?;
    (!id.is_nil() && id.to_string() == raw).then(|| raw.to_owned())
}
fn available(app: &tauri::AppHandle) -> bool {
    app.try_state::<NotificationState>()
        .is_some_and(|s| s.available.load(Ordering::Relaxed))
}
fn permitted(app: &tauri::AppHandle, id: Option<&str>, test: bool) -> bool {
    if crate::health::closing() {
        return false;
    }
    app.try_state::<DesktopState>().is_some_and(|s| {
        s.0.lock().is_ok_and(|d| {
            d.config.notifications
                && !d.config.dnd
                && !d.lock.locked
                && (test
                    || id
                        .and_then(|id| d.accounts.get(id))
                        .is_some_and(|a| a.platform == "whatsapp" && a.notifications_enabled))
        })
    })
}

pub fn setup(app: &tauri::AppHandle) {
    app.manage(NotificationState::default());
    if crate::accounts::synthetic_mode()
        && !std::env::args().any(|a| a == "--macos-notification-check")
    {
        return;
    }
    // UserNotifications requires a real bundle identity. Keep `tauri dev` and
    // bare fixture executables safe rather than calling an API which can abort.
    if NSBundle::mainBundle().bundleIdentifier().is_none()
        || !NSBundle::mainBundle()
            .bundlePath()
            .to_string()
            .ends_with(".app")
    {
        return;
    }
    let delegate = NotificationDelegate::alloc().set_ivars(DelegateIvars { app: app.clone() });
    // SAFETY: initialize the allocated NSObject subclass, whose ivars are already installed.
    let delegate: Retained<NotificationDelegate> = unsafe { msg_send![super(delegate), init] };
    UNUserNotificationCenter::currentNotificationCenter()
        .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    DELEGATE.with(|slot| *slot.borrow_mut() = Some(delegate));
    app.state::<NotificationState>()
        .available
        .store(true, Ordering::Relaxed);
    if let Ok(mut d) = app.state::<DesktopState>().0.lock() {
        d.native_notifications = true;
    }
}

pub async fn status(app: &tauri::AppHandle) -> Result<Status, String> {
    if !available(app) {
        return Ok(Status::unavailable());
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let tx = Mutex::new(Some(tx));
    app.run_on_main_thread(move || {
        let callback = RcBlock::new(move |settings: NonNull<UNNotificationSettings>| {
            // SAFETY: UserNotifications supplies a live settings object during this callback.
            let settings = unsafe { settings.as_ref() };
            let authorization = match settings.authorizationStatus() {
                UNAuthorizationStatus::NotDetermined => "not_requested",
                UNAuthorizationStatus::Denied => "denied",
                UNAuthorizationStatus::Authorized => "authorized",
                UNAuthorizationStatus::Provisional => "provisional",
                _ => "unknown",
            };
            let result = Status {
                available: true,
                authorization,
                alerts_enabled: settings.alertSetting() == UNNotificationSetting::Enabled
                    && settings.alertStyle() != UNAlertStyle::None,
                sound_enabled: settings.soundSetting() == UNNotificationSetting::Enabled,
            };
            if let Ok(mut tx) = tx.lock()
                && let Some(tx) = tx.take()
            {
                let _ = tx.send(result);
            }
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .getNotificationSettingsWithCompletionHandler(&callback);
    })
    .map_err(|_| "Cannot query macOS notification settings")?;
    tokio::time::timeout(Duration::from_secs(10), rx)
        .await
        .map_err(|_| "Notification settings timed out")?
        .map_err(|_| "Notification settings unavailable".into())
}

pub async fn request_permission(app: &tauri::AppHandle) -> Result<Status, String> {
    if !available(app) {
        return Err("Native notifications require the packaged macOS application.".into());
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let tx = Mutex::new(Some(tx));
    app.run_on_main_thread(move || {
        let callback = RcBlock::new(move |_granted: Bool, error: *mut NSError| {
            if let Ok(mut tx) = tx.lock()
                && let Some(tx) = tx.take()
            {
                // SAFETY: the framework's error pointer is live during this callback.
                let code = if error.is_null() {
                    None
                } else {
                    Some(unsafe { &*error }.code())
                };
                let _ = tx.send(code);
            }
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                &callback,
            );
    })
    .map_err(|_| "Cannot request notification permission")?;
    let success = tokio::time::timeout(Duration::from_secs(120), rx)
        .await
        .map_err(|_| "Notification permission request timed out")?
        .map_err(|_| "Notification permission request failed")?;
    if let Some(code) = success {
        return Err(format!(
            "macOS could not request notification permission (system error {code})."
        ));
    }
    status(app).await
}

pub fn reset(app: &tauri::AppHandle, id: &str) {
    if let Some(s) = app.try_state::<NotificationState>()
        && let Ok(mut counts) = s.counts.lock()
    {
        counts.entries.remove(id);
    }
}
pub fn observed(app: &tauri::AppHandle, id: &str, unread: Unread) {
    let Some(count) = unread.count else {
        return;
    };
    let allowed = available(app) && permitted(app, Some(id), false);
    let notify = app.try_state::<NotificationState>().is_some_and(|s| {
        s.counts
            .lock()
            .is_ok_and(|mut gate| gate.observe(id, count, allowed, Instant::now()))
    });
    if count == 0 {
        remove(app, id);
    }
    if notify {
        let app = app.clone();
        let id = id.to_owned();
        tauri::async_runtime::spawn(async move {
            let _ = submit(&app, Some(&id)).await;
        });
    }
}
fn remove(app: &tauri::AppHandle, id: &str) {
    if !available(app) {
        return;
    }
    let identifier = format!("{PREFIX}{id}");
    let _ = app.run_on_main_thread(move || {
        let ids = NSArray::from_retained_slice(&[NSString::from_str(&identifier)]);
        let center = UNUserNotificationCenter::currentNotificationCenter();
        center.removePendingNotificationRequestsWithIdentifiers(&ids);
        center.removeDeliveredNotificationsWithIdentifiers(&ids);
    });
}
pub fn clear(app: &tauri::AppHandle) {
    if !available(app) {
        return;
    }
    let _ = app.run_on_main_thread(|| {
        let center = UNUserNotificationCenter::currentNotificationCenter();
        center.removeAllPendingNotificationRequests();
        center.removeAllDeliveredNotifications();
    });
}
pub fn prune(app: &tauri::AppHandle) {
    let remove_ids = if let (Some(state), Some(notifications)) = (
        app.try_state::<DesktopState>(),
        app.try_state::<NotificationState>(),
    ) {
        if let (Ok(d), Ok(mut counts)) = (state.0.lock(), notifications.counts.lock()) {
            let ids: Vec<_> = counts
                .entries
                .keys()
                .filter(|id| {
                    !d.accounts
                        .get(*id)
                        .is_some_and(|a| a.platform == "whatsapp" && a.notifications_enabled)
                })
                .cloned()
                .collect();
            for id in &ids {
                counts.entries.remove(id);
            }
            ids
        } else {
            vec![]
        }
    } else {
        vec![]
    };
    for id in remove_ids {
        remove(app, &id);
    }
}

async fn submit(app: &tauri::AppHandle, id: Option<&str>) -> Result<(), String> {
    let settings = status(app).await?;
    if !settings.alerts_enabled || settings.authorization != "authorized" {
        return Err("Allow Appterisk Messenger notifications in macOS System Settings → Notifications, with Banners or Alerts enabled.".into());
    }
    if !permitted(app, id, id.is_none()) {
        return Err("Enable desktop notifications, turn off Do Not Disturb in the app, and enable this account.".into());
    }
    let id = id.map(str::to_owned);
    let app_handle = app.clone();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let tx = Mutex::new(Some(tx));
    app.run_on_main_thread(move || {
        let Some((title, body, sound)) = app_handle.try_state::<DesktopState>().and_then(|s| {
            s.0.lock().ok().and_then(|d| {
                if !d.config.notifications || d.config.dnd || d.lock.locked {
                    return None;
                }
                if let Some(id) = &id {
                    let account = d
                        .accounts
                        .get(id)
                        .filter(|a| a.platform == "whatsapp" && a.notifications_enabled)?;
                    Some((
                        format!(
                            "{} · WhatsApp",
                            desktop_policy::clean_text(&account.name, 80)
                        ),
                        "Unread activity in WhatsApp. Open the account to check it.".to_owned(),
                        d.config.sound,
                    ))
                } else {
                    Some((
                        "Appterisk notification test".to_owned(),
                        "This is a local notification test from Appterisk Messenger.".to_owned(),
                        d.config.sound,
                    ))
                }
            })
        }) else {
            if let Some(tx) = tx.lock().unwrap().take() {
                let _ = tx.send(false);
            }
            return;
        };
        #[cfg(debug_assertions)]
        let (title, body) = if crate::accounts::synthetic_mode() {
            (
                "Appterisk notification routing test".to_owned(),
                "Click to open synthetic test account B. This is a local test.".to_owned(),
            )
        } else {
            (title, body)
        };
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(&title));
        content.setBody(&NSString::from_str(&body));
        if sound {
            content.setSound(Some(&UNNotificationSound::defaultSound()));
        }
        let identifier = id
            .as_ref()
            .map(|id| format!("{PREFIX}{id}"))
            .unwrap_or_else(|| TEST.to_owned());
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(&identifier),
            &content,
            None,
        );
        let callback = RcBlock::new(move |error: *mut NSError| {
            if let Ok(mut tx) = tx.lock()
                && let Some(tx) = tx.take()
            {
                let _ = tx.send(error.is_null());
            }
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .addNotificationRequest_withCompletionHandler(&request, Some(&callback));
    })
    .map_err(|_| "Cannot submit native notification")?;
    match tokio::time::timeout(Duration::from_secs(10), rx).await {
        Ok(Ok(true)) => Ok(()),
        _ => Err("macOS could not submit the notification.".into()),
    }
}

#[tauri::command]
pub async fn macos_notification_status(
    app: tauri::AppHandle,
    caller: tauri::Webview,
) -> Result<Status, String> {
    desktop::authorized(&caller)?;
    desktop::ensure_unlocked(&app)?;
    status(&app).await
}
#[tauri::command]
pub async fn macos_notification_permission(
    app: tauri::AppHandle,
    caller: tauri::Webview,
) -> Result<Status, String> {
    desktop::authorized(&caller)?;
    desktop::ensure_unlocked(&app)?;
    request_permission(&app).await
}
#[tauri::command]
pub async fn macos_notification_test(
    app: tauri::AppHandle,
    caller: tauri::Webview,
) -> Result<(), String> {
    desktop::authorized(&caller)?;
    desktop::ensure_unlocked(&app)?;
    submit(&app, None).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_backlog_decreases_and_unchanged_titles_are_silent() {
        let mut gate = CountGate::default();
        let now = Instant::now();
        let id = "account";
        assert!(!gate.observe(id, 5, true, now));
        assert!(!gate.observe(id, 7, true, now + Duration::from_secs(5)));
        assert!(!gate.observe(id, 7, true, now + Duration::from_secs(35)));
        assert!(!gate.observe(id, 4, true, now + Duration::from_secs(36)));
        assert!(gate.observe(id, 5, true, now + Duration::from_secs(37)));
        assert!(!gate.observe(id, 6, true, now + Duration::from_secs(38)));
        assert!(gate.observe(id, 7, true, now + Duration::from_secs(48)));
    }
    #[test]
    fn disabled_or_dnd_observations_do_not_replay_on_enable() {
        let mut gate = CountGate::default();
        let now = Instant::now();
        assert!(!gate.observe("a", 0, true, now));
        assert!(!gate.observe("a", 1, false, now + Duration::from_secs(40)));
        assert!(!gate.observe("a", 1, true, now + Duration::from_secs(50)));
        assert!(gate.observe("a", 2, true, now + Duration::from_secs(60)));
        assert!(!gate.observe("b", 9, true, now + Duration::from_secs(60)));
    }
    #[test]
    fn clicks_only_route_canonical_existing_account_candidates() {
        let id = uuid::Uuid::new_v4().to_string();
        assert_eq!(route(&format!("{PREFIX}{id}")), Some(id));
        for invalid in [
            TEST,
            "appterisk.unread.00000000-0000-0000-0000-000000000000",
            "appterisk.unread.https://evil.test",
            "appterisk.unread.123",
        ] {
            assert_eq!(route(invalid), None);
        }
    }
}

#[cfg(debug_assertions)]
pub async fn debug_submit_route(app: &tauri::AppHandle, id: &str) -> Result<(), String> {
    if !crate::accounts::synthetic_mode() {
        return Err("Synthetic test only".into());
    }
    submit(app, Some(id)).await
}
#[cfg(debug_assertions)]
pub async fn debug_delivered(app: &tauri::AppHandle, id: &str) -> Result<bool, String> {
    if !crate::accounts::synthetic_mode() || !available(app) {
        return Err("Synthetic bundle only".into());
    }
    let expected = format!("{PREFIX}{id}");
    let (tx, rx) = tokio::sync::oneshot::channel();
    let tx = Mutex::new(Some(tx));
    app.run_on_main_thread(move || {
        let block = RcBlock::new(move |notifications: NonNull<NSArray<UNNotification>>| {
            // SAFETY: the framework's array lives throughout this callback.
            let found = unsafe { notifications.as_ref() }
                .iter()
                .any(|n| n.request().identifier().to_string() == expected);
            if let Some(tx) = tx.lock().unwrap().take() {
                let _ = tx.send(found);
            }
        });
        UNUserNotificationCenter::currentNotificationCenter()
            .getDeliveredNotificationsWithCompletionHandler(&block);
    })
    .map_err(|_| "Cannot inspect test notification delivery")?;
    tokio::time::timeout(Duration::from_secs(5), rx)
        .await
        .map_err(|_| "Test delivery query timed out")?
        .map_err(|_| "Test delivery query failed".into())
}
