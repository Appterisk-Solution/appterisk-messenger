//! Shared WebKit download policy and atomic file handling.
use crate::{
    desktop::{self, DesktopState},
    desktop_policy,
};
use std::{
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};
use tauri::Manager;

pub(crate) struct Transfer {
    pub(crate) id: String,
    pub(crate) staging: tempfile::TempDir,
    directory: PathBuf,
    pub(crate) name: String,
}

pub(crate) fn update(
    app: &tauri::AppHandle,
    id: &str,
    state: &str,
    path: Option<PathBuf>,
    bytes: u64,
) {
    if let Ok(mut runtime) = app.state::<DesktopState>().0.lock()
        && let Some(item) = runtime.downloads.get_mut(id)
    {
        item.state = state.into();
        item.saved_path = path.map(|p| p.to_string_lossy().into_owned());
        item.received = bytes;
    }
    desktop::emit(app);
}

pub(crate) fn prepare(selected: &Path, id: String) -> Result<Transfer, String> {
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
        .permissions(std::fs::Permissions::from_mode(0o700))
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

pub(crate) fn finalize(transfer: Transfer) -> Result<(PathBuf, u64), String> {
    let path = transfer.staging.path().join("attachment.part");
    let metadata = std::fs::symlink_metadata(&path).map_err(|_| "Downloaded file unavailable")?;
    if !metadata.is_file() {
        return Err("Invalid downloaded file".into());
    }
    let file = tempfile::TempPath::try_from_path(path).map_err(|_| "Invalid staging path")?;
    let saved = desktop_policy::persist_download(file, &transfer.directory, &transfer.name)?;
    Ok((saved, metadata.len()))
}

/// Official WhatsApp document renderer, independently hosted by the provider.
/// No third-party navigation, popup, IPC or permission grants are implied.
pub fn document_frame(url: &tauri::Url, account_origin: &str) -> bool {
    account_origin == "https://web.whatsapp.com"
        && url.scheme() == "https"
        && url.host_str() == Some("webtp.whatsapp.net")
        && url.port_or_known_default() == Some(443)
        && url.username().is_empty()
        && url.password().is_none()
        && matches!(url.path(), "/pdf-viewer/" | "/pdf-thumbnail/")
}

pub fn document_blob(url: &tauri::Url, origin: &str) -> bool {
    url.scheme() == "blob"
        && tauri::Url::parse(url.path()).is_ok_and(|inner| {
            matches!(inner.scheme(), "http" | "https")
                && inner.username().is_empty()
                && inner.password().is_none()
                && inner.origin().ascii_serialization() == origin
        })
}

pub(crate) fn allowed_url(url: &tauri::Url, origin: &str) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    if url.scheme() == "https" {
        return true;
    }
    if url.scheme() == "blob" {
        return document_blob(url, origin)
            || (origin == "https://web.whatsapp.com"
                && document_blob(url, "https://webtp.whatsapp.net"));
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn official_document_frames_have_an_exact_provider_host_and_route() {
        let origin = "https://web.whatsapp.com";
        for route in ["pdf-viewer", "pdf-thumbnail"] {
            assert!(document_frame(
                &format!("https://webtp.whatsapp.net/{route}/?locale=en_US")
                    .parse()
                    .unwrap(),
                origin
            ));
        }
        for value in [
            "http://webtp.whatsapp.net/pdf-viewer/",
            "https://webtp.whatsapp.net:8443/pdf-viewer/",
            "https://webtp.whatsapp.net.evil.test/pdf-viewer/",
            "https://other.whatsapp.net/pdf-viewer/",
            "https://user:pass@webtp.whatsapp.net/pdf-viewer/",
            "https://webtp.whatsapp.net/pdf-sharer/",
            "https://webtp.whatsapp.net/",
            "file:///pdf-viewer/",
            "data:text/html,fixture",
        ] {
            assert!(!document_frame(&value.parse().unwrap(), origin), "{value}");
        }
        assert!(!document_frame(
            &"https://webtp.whatsapp.net/pdf-viewer/".parse().unwrap(),
            "https://discord.com"
        ));
    }

    #[test]
    fn staging_is_absent_until_webkit_writes_and_completion_preserves_existing_file() {
        let root = tempfile::tempdir().unwrap();
        let target = root.path().join("report.txt");
        std::fs::write(&target, b"existing").unwrap();
        let transfer = prepare(&target, "test".into()).unwrap();
        let staging = transfer.staging.path().to_path_buf();
        assert_eq!(staging.metadata().unwrap().permissions().mode() & 0o077, 0);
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
