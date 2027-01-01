//! Managed Qt WebEngine call windows. Ubuntu WebKitGTK lacks RTCPeerConnection.
//! Each account has its own profile. No session data crosses browser engines.
use crate::{
    database::Account,
    desktop::{self, DesktopState},
};
use std::{
    collections::HashMap,
    io::{Read, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::Duration,
};
use tauri::{AppHandle, Manager};

#[derive(Default)]
pub struct Windows(Mutex<HashMap<String, Child>>);

fn directory(root: &Path, id: &str) -> Result<PathBuf, String> {
    if uuid::Uuid::parse_str(id)
        .map(|v| v.to_string())
        .ok()
        .as_deref()
        != Some(id)
    {
        return Err("Invalid call account.".into());
    }
    let root = root
        .canonicalize()
        .map_err(|_| "Account storage unavailable.")?;
    let mut path = root;
    for component in ["call-profiles", id] {
        path.push(component);
        if let Err(error) = std::fs::DirBuilder::new().mode(0o700).create(&path)
            && error.kind() != std::io::ErrorKind::AlreadyExists
        {
            return Err("Cannot create call profile.".into());
        }
        if !path.symlink_metadata().is_ok_and(|meta| meta.is_dir()) {
            return Err("Invalid call profile directory.".into());
        }
    }
    Ok(path)
}

fn tell(child: &mut Child, command: u8) -> bool {
    child.try_wait().is_ok_and(|status| status.is_none())
        && child
            .stdin
            .as_mut()
            .is_some_and(|input| input.write_all(&[command]).is_ok())
}

fn stop(mut child: Child) {
    tell(&mut child, b'q');
    child.stdin.take();
    for _ in 0..30 {
        if child.try_wait().is_ok_and(|s| s.is_some()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn close(app: &AppHandle, account: Option<&str>) {
    let Some(state) = app.try_state::<Windows>() else {
        return;
    };
    let mut windows = state.0.lock().unwrap();
    if let Some(id) = account {
        if let Some(child) = windows.remove(id) {
            stop(child)
        }
    } else {
        for (_, child) in windows.drain() {
            stop(child)
        }
    }
}

pub async fn open(app: &AppHandle, root: &Path, account: &Account) -> Result<(), String> {
    if account.platform != "whatsapp" {
        return Err("Calls require a WhatsApp account.".into());
    }
    let dir = directory(root, &account.id)?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    let pid = {
        let state = app.state::<Windows>();
        let mut windows = state.0.lock().unwrap();
        desktop::ensure_unlocked(app)?;
        if let Some(mut existing) = windows.remove(&account.id) {
            if tell(&mut existing, b's') {
                windows.insert(account.id.clone(), existing);
                return Ok(());
            }
            stop(existing);
        }
        let mut command = Command::new("/usr/bin/python3");
        command
            .args(["-I", "-c", include_str!("linux_calls.py")])
            .arg(dir)
            .arg(&account.name)
            .env_remove("QTWEBENGINE_DISABLE_SANDBOX")
            .env_remove("QTWEBENGINE_CHROMIUM_FLAGS")
            .env_remove("QTWEBENGINE_REMOTE_DEBUGGING")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        {
            let desktop = app.state::<DesktopState>();
            let data = desktop.0.lock().map_err(|_| "Account unavailable.")?;
            for p in &data.permissions {
                if p.account_id == account.id
                    && p.decision == "deny"
                    && matches!(p.kind.as_str(), "camera" | "microphone")
                {
                    command.arg(&p.kind);
                }
            }
        }
        let mut child = command
            .spawn()
            .map_err(|_| "Cannot start Appterisk Calls.")?;
        let mut output = child.stdout.take().unwrap();
        let pid = child.id();
        windows.insert(account.id.clone(), child);
        std::thread::spawn(move || {
            let mut marker = [0; 6];
            let _ = tx.send(output.read_exact(&mut marker).is_ok() && &marker == b"ready\n");
        });
        pid
    };
    if matches!(
        tokio::time::timeout(Duration::from_secs(15), rx).await,
        Ok(Ok(true))
    ) {
        return Ok(());
    }
    let state = app.state::<Windows>();
    let mut windows = state.0.lock().unwrap();
    if windows
        .get(&account.id)
        .is_some_and(|child| child.id() == pid)
        && let Some(child) = windows.remove(&account.id)
    {
        stop(child)
    }
    Err("Appterisk Calls could not start. Check that python3-pyside6.qtwebenginewidgets and qt6-wayland are installed.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_call_profiles_do_not_follow_links() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let root = tempfile::tempdir().unwrap();
        let one = uuid::Uuid::new_v4().to_string();
        let two = uuid::Uuid::new_v4().to_string();
        let path = directory(root.path(), &one).unwrap();
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o077, 0);
        assert_ne!(path, directory(root.path(), &two).unwrap());
        assert!(directory(root.path(), "../escape").is_err());
        let other = uuid::Uuid::new_v4().to_string();
        symlink(&path, path.parent().unwrap().join(&other)).unwrap();
        assert!(directory(root.path(), &other).is_err());
    }
}
