//! Keep WebKit transfers on the GTK thread. Each download owns a separate
//! staging directory, even if two requests have the same URL or file name.
use crate::{
    desktop::{self, DesktopState, Download},
    desktop_policy::safe_filename,
    webkit_downloads::{Transfer, allowed_url, finalize, prepare, update},
};
use gtk::{FileChooserAction, FileChooserNative, ResponseType, prelude::*};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, Url};
use webkit2gtk::{DownloadExt, URIRequestExt, URIResponseExt, WebContextExt, WebViewExt};

struct Active {
    download: webkit2gtk::Download,
    dialog: Option<FileChooserNative>,
    transfer: Option<Transfer>,
    last_update: Instant,
    app: AppHandle,
    account: String,
}
thread_local! {
    // Wry owns decide-destination. Keep one undecided request per context so
    // its synchronous callback can identify the native transfer unambiguously.
    static PENDING: RefCell<HashMap<String,gtk::glib::WeakRef<webkit2gtk::Download>>> = RefCell::default();
    static ACTIVE: RefCell<HashMap<String,Active>> = RefCell::default();
}

fn take(id: &str) -> Option<Active> {
    ACTIVE.with_borrow_mut(|items| items.remove(id))
}

pub fn cancel(id: &str) {
    if let Some(item) = take(id) {
        if let Some(dialog) = item.dialog {
            dialog.hide();
        }
        item.download.cancel();
        update(&item.app, id, "cancelled", None, 0);
    }
}

pub fn cancel_for(account: Option<&str>) {
    let ids = ACTIVE.with_borrow(|items| {
        items
            .iter()
            .filter(|(_, item)| account.is_none_or(|id| id == item.account))
            .map(|(id, _)| id.clone())
            .collect::<Vec<_>>()
    });
    for id in ids {
        cancel(&id);
    }
}

fn suggested_name(raw: &str, mime: Option<&str>) -> String {
    let name = safe_filename(raw);
    let ext = match mime {
        Some("image/gif") => "gif",
        Some("video/mp4") => "mp4",
        _ => return name,
    };
    if name.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
        return name;
    }
    // WebKit sometimes suggests an empty name for a blob. Wry then
    // numbers it as "(1)" because the download directory already exists.
    let stem = if name.trim_matches(['(', ')']).parse::<u32>().is_ok() && name.starts_with('(') {
        "animation".to_owned()
    } else {
        name.chars().take(136).collect()
    };
    format!("{stem}.{ext}")
}

fn begin(
    app: &AppHandle,
    account: &str,
    origin: &str,
    url: &Url,
    target: &mut PathBuf,
) -> Option<()> {
    let download = PENDING.with_borrow(|items| items.get(account)?.upgrade())?;
    let view = download.web_view()?;
    let source = Url::parse(&view.uri()?).ok()?;
    let request = Url::parse(&download.request()?.uri()?).ok()?;
    if &request != url
        || source.origin().ascii_serialization() != origin
        || !allowed_url(&request, origin)
        || desktop::ensure_unlocked(app).is_err()
        || ACTIVE.with_borrow(|items| {
            items.len() >= 4 || items.values().any(|item| item.dialog.is_some())
        })
    {
        return None;
    }
    let id = uuid::Uuid::new_v4().to_string();
    let mime = download.response().and_then(|r| r.mime_type());
    let name = suggested_name(&target.file_name()?.to_string_lossy(), mime.as_deref());
    let config = {
        let state = app.state::<DesktopState>();
        let mut d = state.0.lock().ok()?;
        if !d.accounts.contains_key(account) {
            return None;
        }
        if d.downloads.len() >= 100 {
            let old = d
                .downloads
                .iter()
                .find(|(_, item)| !matches!(item.state.as_str(), "choosing" | "downloading"))?
                .0
                .clone();
            d.downloads.remove(&old);
        }
        d.downloads.insert(
            id.clone(),
            Download {
                id: id.clone(),
                account_id: account.into(),
                name: name.clone(),
                state: "choosing".into(),
                total: download
                    .response()
                    .map(|r| r.content_length())
                    .filter(|n| *n > 0),
                received: 0,
                saved_path: None,
            },
        );
        d.config.clone()
    };
    desktop::emit(app);
    let directory = config
        .download_directory
        .map(PathBuf::from)
        .or_else(|| app.path().download_dir().ok());
    let dialog = config.ask_before_saving.then(|| {
        let parent = view
            .toplevel()
            .and_then(|p| p.downcast::<gtk::Window>().ok());
        let dialog = FileChooserNative::new(
            Some("Save attachment"),
            parent.as_ref(),
            FileChooserAction::Save,
            Some("Save"),
            Some("Cancel"),
        );
        dialog.set_modal(true);
        if let Some(dir) = &directory {
            dialog.set_current_folder(dir);
        }
        dialog.set_current_name(&name);
        dialog
    });
    ACTIVE.with_borrow_mut(|items| {
        items.insert(
            id.clone(),
            Active {
                download: download.clone(),
                dialog: dialog.clone(),
                transfer: None,
                last_update: Instant::now(),
                app: app.clone(),
                account: account.into(),
            },
        )
    });
    let failed = id.clone();
    download.connect_failed(move |_, _| {
        if let Some(item) = take(&failed) {
            if let Some(dialog) = item.dialog {
                dialog.hide();
            }
            update(&item.app, &failed, "interrupted", None, 0);
        }
    });
    let finished = id.clone();
    download.connect_finished(move |_| {
        let Some(item) = take(&finished) else { return };
        match item.transfer.and_then(|t| finalize(t).ok()) {
            Some((path, len)) => update(&item.app, &finished, "completed", Some(path), len),
            None => update(&item.app, &finished, "failed", None, 0),
        }
    });
    let progress = id.clone();
    download.connect_received_data(move |download, _| {
        let app = ACTIVE.with_borrow_mut(|items| {
            let item = items.get_mut(&progress)?;
            if item.last_update.elapsed() < Duration::from_millis(200) {
                return None;
            }
            item.last_update = Instant::now();
            Some(item.app.clone())
        });
        if let Some(app) = app {
            update(
                &app,
                &progress,
                "downloading",
                None,
                download.received_data_length(),
            );
        }
    });
    let path = if let Some(dialog) = dialog {
        let response = dialog.run();
        dialog.hide();
        if response != ResponseType::Accept {
            None
        } else {
            dialog.filename()
        }
    } else {
        directory.map(|dir| dir.join(name))
    };
    if !ACTIVE.with_borrow(|items| items.contains_key(&id)) {
        return None;
    }
    if !config.ask_before_saving && path.is_none() {
        take(&id);
        update(app, &id, "failed", None, 0);
        return None;
    }
    let Some(path) = path.filter(|_| desktop::ensure_unlocked(app).is_ok()) else {
        take(&id);
        update(app, &id, "cancelled", None, 0);
        return None;
    };
    // Wry serializes the staging path as UTF-8. Never write to a lossy alias.
    let Ok(transfer) = prepare(&path, id.clone()).and_then(|transfer| {
        crate::profile_paths::browser_directory(transfer.staging.path())?;
        Ok(transfer)
    }) else {
        take(&id);
        update(app, &id, "failed", None, 0);
        return None;
    };
    *target = transfer.staging.path().join("attachment.part");
    if let Ok(mut d) = app.state::<DesktopState>().0.lock()
        && let Some(row) = d.downloads.get_mut(&transfer.id)
    {
        row.name = transfer.name.clone();
    }
    ACTIVE.with_borrow_mut(|items| {
        let item = items.get_mut(&id)?;
        item.dialog = None;
        item.transfer = Some(transfer);
        Some(())
    })?;
    update(app, &id, "downloading", None, 0);
    Some(())
}

pub fn handler(
    account: String,
    origin: &'static str,
) -> impl Fn(tauri::Webview, tauri::webview::DownloadEvent<'_>) -> bool + Send + Sync + 'static {
    move |view, event| match event {
        tauri::webview::DownloadEvent::Requested { url, destination } => {
            let accepted = begin(view.app_handle(), &account, origin, &url, destination).is_some();
            PENDING.with_borrow_mut(|items| items.remove(&account));
            accepted
        }
        _ => true,
    }
}

pub fn attach(view: &webkit2gtk::WebView, account: String) -> Result<(), &'static str> {
    use webkit2gtk::{
        NavigationPolicyDecision, NavigationPolicyDecisionExt, PolicyDecisionExt,
        PolicyDecisionType,
    };
    // A browser outside this WebKit context cannot resolve a blob URL.
    // Use WebKit's normal download flow for clicks that target a new tab.
    view.connect_decide_policy(|view, decision, kind| {
        if kind != PolicyDecisionType::NewWindowAction || !view.is_mapped() {
            return false;
        }
        let Some(action) = decision
            .downcast_ref::<NavigationPolicyDecision>()
            .and_then(|policy| policy.navigation_action())
        else {
            return false;
        };
        let Some(url) = action
            .request()
            .and_then(|req| req.uri())
            .and_then(|u| Url::parse(&u).ok())
        else {
            return false;
        };
        let Some(source) = view.uri().and_then(|u| Url::parse(&u).ok()) else {
            return false;
        };
        if action.is_user_gesture()
            && crate::webkit_downloads::document_blob(&url, &source.origin().ascii_serialization())
        {
            decision.download();
            return true;
        }
        false
    });
    let context = view.context().ok_or("Missing WebKit context.")?;
    let weak = view.downgrade();
    context.connect_download_started(move |_, download| {
        if weak
            .upgrade()
            .is_none_or(|view| download.web_view().as_ref() != Some(&view))
            || PENDING.with_borrow(|items| items.get(&account).and_then(|w| w.upgrade()).is_some())
        {
            download.cancel();
            return;
        }
        PENDING.with_borrow_mut(|items| items.insert(account.clone(), download.downgrade()));
    });
    Ok(())
}

fn media_type(path: &std::path::Path) -> Option<&'static str> {
    use std::io::Read;
    if !path.is_absolute() || !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    let mut header = [0; 12];
    std::fs::File::open(path)
        .ok()?
        .read_exact(&mut header)
        .ok()?;
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "gif" if matches!(&header[..6], b"GIF87a" | b"GIF89a") => Some("image/gif"),
        "mp4" if &header[4..8] == b"ftyp" => Some("video/mp4"),
        _ => None,
    }
}

pub fn open_animation(path: &std::path::Path) -> Result<(), String> {
    use gtk::gio;
    let mime = media_type(path).ok_or("The saved GIF or video is missing or invalid.")?;
    // Select the viewer by media type. A file cannot choose its own launcher.
    let viewer = gio::AppInfo::default_for_type(mime, false)
        .ok_or("Choose a default viewer for this file type in Linux settings.")?;
    viewer
        .launch(&[gio::File::for_path(path)], None::<&gio::AppLaunchContext>)
        .map_err(|_| "Could not open the saved animation.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blob_media_gets_an_extension() {
        assert_eq!(suggested_name(" (1)", Some("image/gif")), "animation.gif");
        assert_eq!(suggested_name("cat.GIF", Some("image/gif")), "cat.GIF");
        assert_eq!(suggested_name("clip", Some("video/mp4")), "clip.mp4");
        assert_eq!(suggested_name("report", None), "report");
    }

    #[test]
    fn viewer_requires_a_regular_file_with_matching_header() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cat.GIF");
        std::fs::write(&path, b"GIF89a123456").unwrap();
        assert_eq!(media_type(&path), Some("image/gif"));
        let link = dir.path().join("link.gif");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert_eq!(media_type(&link), None);
        std::fs::write(&path, b"[Desktop Entry]").unwrap();
        assert_eq!(media_type(&path), None);
    }
}
