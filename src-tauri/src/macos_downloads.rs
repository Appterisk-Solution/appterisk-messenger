//! WKWebView's native transfers preserve provider cookies and blob downloads.
//! Tauri exposes request/finish only on Mac: no invented progress or cancellation.
use crate::{
    desktop::{self, DesktopState, Download},
    desktop_policy,
};
use objc2::MainThreadMarker;
use objc2_app_kit::{NSModalResponseOK, NSSavePanel};
use objc2_foundation::{NSString, NSURL};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{Manager, Webview, webview::DownloadEvent};

struct Slot {
    transfer: Option<Transfer>,
    rejected: usize,
}

struct Transfer {
    id: String,
    staging: tempfile::TempDir,
    directory: PathBuf,
    name: String,
}

fn update(app: &tauri::AppHandle, id: &str, state: &str, path: Option<PathBuf>, bytes: u64) {
    if let Ok(mut runtime) = app.state::<DesktopState>().0.lock()
        && let Some(item) = runtime.downloads.get_mut(id)
    {
        item.state = state.into();
        item.saved_path = path.map(|p| p.to_string_lossy().into_owned());
        item.received = bytes;
    }
    desktop::emit(app);
}

fn destination(
    app: &tauri::AppHandle,
    name: &str,
    config: &desktop_policy::DesktopConfig,
) -> Result<Option<PathBuf>, String> {
    let directory = config
        .download_directory
        .as_ref()
        .map(PathBuf::from)
        .or_else(|| app.path().download_dir().ok())
        .ok_or("Downloads directory unavailable")?;
    if !config.ask_before_saving {
        return Ok(Some(directory.join(name)));
    }
    // The native download callback is on the UI thread. AppKit runs its modal
    // event loop here; the dialog plugin's blocking worker API would deadlock it.
    let mtm = MainThreadMarker::new().ok_or("Save panel requires the main thread")?;
    let panel = NSSavePanel::savePanel(mtm);
    panel.setNameFieldStringValue(&NSString::from_str(name));
    panel.setDirectoryURL(Some(&NSURL::fileURLWithPath_isDirectory(
        &NSString::from_str(&directory.to_string_lossy()),
        true,
    )));
    panel.setCanCreateDirectories(true);
    panel.setMessage(Some(&NSString::from_str(
        "Save attachment. Existing files are preserved; duplicate names receive a number.",
    )));
    if panel.runModal() != NSModalResponseOK {
        return Ok(None);
    }
    panel
        .URL()
        .and_then(|url| url.path())
        .map(|p| Some(PathBuf::from(p.to_string())))
        .ok_or("Invalid save path".into())
}

fn prepare(selected: &Path, id: String) -> Result<Transfer, String> {
    let directory = selected
        .parent()
        .ok_or("Missing save directory")?
        .canonicalize()
        .map_err(|_| "Save directory unavailable")?;
    if !directory.is_dir() {
        return Err("Invalid save directory".into());
    }
    let name = desktop_policy::safe_filename(
        &selected
            .file_name()
            .ok_or("Missing filename")?
            .to_string_lossy(),
    );
    // WKDownload requires a destination which does not exist. Keep a private
    // random staging directory on the destination filesystem for atomic commit.
    let staging = tempfile::Builder::new()
        .prefix(".appterisk-download-")
        .tempdir_in(&directory)
        .map_err(|_| "Cannot create download staging directory")?;
    Ok(Transfer {
        id,
        staging,
        directory,
        name,
    })
}

fn finalize(transfer: Transfer) -> Result<(PathBuf, u64), String> {
    let path = transfer.staging.path().join("attachment.part");
    let metadata = std::fs::symlink_metadata(&path).map_err(|_| "Downloaded file unavailable")?;
    if !metadata.is_file() {
        return Err("Invalid downloaded file".into());
    }
    let file = tempfile::TempPath::try_from_path(path).map_err(|_| "Invalid staging path")?;
    let saved = desktop_policy::persist_download(file, &transfer.directory, &transfer.name)?;
    Ok((saved, metadata.len()))
}

fn allowed_url(url: &tauri::Url, origin: &str) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if url.scheme() == "https" {
        return true;
    }
    if url.scheme() == "blob" {
        return crate::macos_profiles::document_blob(url, origin)
            || (origin == "https://web.whatsapp.com"
                && crate::macos_profiles::document_blob(url, "https://webtp.whatsapp.net"));
    }
    #[cfg(debug_assertions)]
    if crate::accounts::synthetic_mode()
        && url.scheme() == "http"
        && url.host_str() == Some("127.0.0.1")
        && url.origin().ascii_serialization() == origin
    {
        return true;
    }
    false
}

pub fn handler(
    account: String,
    origin: String,
) -> impl Fn(Webview, DownloadEvent<'_>) -> bool + Send + Sync + 'static {
    handler_with_completion(account, origin, |_, _| {})
}

pub fn handler_with_completion(
    account: String,
    origin: String,
    completed: impl Fn(&Webview, &Path) + Send + Sync + 'static,
) -> impl Fn(Webview, DownloadEvent<'_>) -> bool + Send + Sync + 'static {
    // macOS Finished has no path or transfer ID. Permit only one transfer per
    // original URL per view so completions can never be assigned to another file.
    let transfers = Arc::new(Mutex::new(HashMap::<String, Slot>::new()));
    move |view, event| {
        let app = view.app_handle();
        match event {
            DownloadEvent::Requested {
                url,
                destination: target,
            } => {
                if desktop::locked(app)
                    || !view
                        .url()
                        .is_ok_and(|source| source.origin().ascii_serialization() == origin)
                        && !crate::macos_call_windows::inherited_blank_origin(
                            &view, &account, &origin,
                        )
                    || !allowed_url(&url, &origin)
                {
                    return false;
                }
                let key = url.to_string();
                {
                    let mut active = transfers.lock().unwrap();
                    if let Some(slot) = active.get_mut(&key) {
                        slot.rejected += 1;
                        return false;
                    }
                    if active.len() >= 4 {
                        return false;
                    }
                }
                let name = desktop_policy::safe_filename(
                    &target.file_name().unwrap_or_default().to_string_lossy(),
                );
                let id = uuid::Uuid::new_v4().to_string();
                let config = {
                    let state = app.state::<DesktopState>();
                    let mut runtime = state.0.lock().unwrap();
                    if runtime.downloads.len() >= 100 {
                        let old = runtime
                            .downloads
                            .iter()
                            .find(|(_, d)| !matches!(d.state.as_str(), "downloading" | "choosing"))
                            .map(|(id, _)| id.clone());
                        if let Some(old) = old {
                            runtime.downloads.remove(&old);
                        }
                    }
                    runtime.downloads.insert(
                        id.clone(),
                        Download {
                            id: id.clone(),
                            account_id: account.clone(),
                            name: name.clone(),
                            received: 0,
                            total: None,
                            state: "choosing".into(),
                            saved_path: None,
                        },
                    );
                    runtime.config.clone()
                };
                desktop::emit(app);
                let selected = destination(app, &name, &config);
                if desktop::locked(app) {
                    update(app, &id, "cancelled", None, 0);
                    return false;
                }
                let transfer = match selected {
                    Ok(Some(path)) => prepare(&path, id.clone()),
                    Ok(None) => {
                        update(app, &id, "cancelled", None, 0);
                        return false;
                    }
                    Err(error) => Err(error),
                };
                match transfer {
                    Ok(transfer) => {
                        *target = transfer.staging.path().join("attachment.part");
                        if let Ok(mut runtime) = app.state::<DesktopState>().0.lock()
                            && let Some(item) = runtime.downloads.get_mut(&id)
                        {
                            item.name = transfer.name.clone();
                        }
                        transfers.lock().unwrap().insert(
                            key,
                            Slot {
                                transfer: Some(transfer),
                                rejected: 0,
                            },
                        );
                        update(app, &id, "downloading", None, 0);
                        true
                    }
                    Err(_) => {
                        update(app, &id, "failed", None, 0);
                        false
                    }
                }
            }
            DownloadEvent::Finished { url, success, .. } => {
                let transfer = {
                    let mut active = transfers.lock().unwrap();
                    if let Some(slot) = active.get_mut(url.as_str()) {
                        // A refused duplicate can also emit a failure event. It
                        // must never fail or finalize another in-flight file.
                        if !success && slot.rejected > 0 {
                            slot.rejected -= 1;
                            if slot.rejected == 0 && slot.transfer.is_none() {
                                active.remove(url.as_str());
                            }
                            return true;
                        }
                        let transfer = slot.transfer.take();
                        if slot.rejected == 0 {
                            active.remove(url.as_str());
                        }
                        transfer
                    } else {
                        None
                    }
                };
                if let Some(transfer) = transfer {
                    let id = transfer.id.clone();
                    if success {
                        match finalize(transfer) {
                            Ok((path, bytes)) => {
                                update(app, &id, "completed", Some(path.clone()), bytes);
                                if !desktop::locked(app) && !crate::health::closing() {
                                    completed(&view, &path);
                                }
                            }
                            Err(_) => update(app, &id, "failed", None, 0),
                        }
                    } else {
                        update(app, &id, "interrupted", None, 0);
                    }
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn staging_is_absent_until_webkit_writes_and_completion_preserves_existing_file() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("report.txt");
        std::fs::write(&target, b"existing").unwrap();
        let transfer = prepare(&target, "test".into()).unwrap();
        let staging = transfer.staging.path().to_path_buf();
        let part = staging.join("attachment.part");
        assert!(!part.exists());
        std::fs::write(part, b"attachment").unwrap();
        let (saved, bytes) = finalize(transfer).unwrap();
        assert_eq!(bytes, 10);
        assert_eq!(
            saved,
            root.path().canonicalize().unwrap().join("report (1).txt")
        );
        assert_eq!(std::fs::read(target).unwrap(), b"existing");
        assert_eq!(std::fs::read(saved).unwrap(), b"attachment");
        assert!(!staging.exists());
    }
    #[test]
    fn only_remote_downloads_and_same_origin_blobs_are_accepted() {
        let origin = "https://web.whatsapp.com";
        for value in [
            "https://cdn.example.test/file",
            "blob:https://web.whatsapp.com/123",
            "blob:https://webtp.whatsapp.net/123",
        ] {
            assert!(allowed_url(&value.parse().unwrap(), origin));
        }
        assert!(!allowed_url(
            &"blob:https://webtp.whatsapp.net/123".parse().unwrap(),
            "https://discord.com"
        ));
        for value in [
            "file:///etc/passwd",
            "http://example.test/file",
            "data:text/plain,secret",
            "blob:https://evil.example/123",
            "blob:https://other.whatsapp.net/123",
            "blob:https://webtp.whatsapp.net:8443/123",
            "blob:https://user:pass@webtp.whatsapp.net/123",
            "https://user:password@example.test/file",
        ] {
            assert!(!allowed_url(&value.parse().unwrap(), origin));
        }
    }
    #[test]
    fn failed_transfer_removes_partial_file_and_never_creates_final_file() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("report.txt");
        let transfer = prepare(&target, "test".into()).unwrap();
        let staging = transfer.staging.path().to_path_buf();
        std::fs::write(staging.join("attachment.part"), b"partial").unwrap();
        drop(transfer);
        assert!(!staging.exists());
        assert!(!target.exists());
    }
}
