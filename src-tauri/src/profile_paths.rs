//! Keep canonical paths for validation, but pass ordinary absolute paths to Chromium.
use std::path::{Path, PathBuf};

/// Store data belongs to the package's LocalState folder. Never reuse or copy
/// standalone browser profiles to bypass Windows package storage rules.
pub fn app_data_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    #[cfg(all(windows, feature = "store-distribution"))]
    {
        static STORE_ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        if let Some(root) = STORE_ROOT.get() {
            return Ok(root.clone());
        }
        use windows::{ApplicationModel::Package, Management::Core::ApplicationDataManager};
        match Package::Current() {
            Ok(package) => {
                let family = package
                    .Id()
                    .and_then(|id| id.FamilyName())
                    .map_err(|_| "Cannot resolve current package identity")?;
                let local = ApplicationDataManager::CreateForPackageFamily(&family)
                    .and_then(|data| data.LocalFolder())
                    .and_then(|folder| folder.Path())
                    .map_err(|_| "Cannot resolve this package's local data folder")?;
                let root = store_root(Path::new(&local.to_string()))?;
                let _ = STORE_ROOT.set(root.clone());
                return Ok(root);
            }
            Err(_) => {
                // Debug fixtures use a disposable root; shipping Store binaries
                // require a genuine package identity and never fall back to user data.
                if !cfg!(debug_assertions) || !crate::accounts::synthetic_mode() {
                    return Err(
                        "Install the Store edition through Microsoft Store before opening it."
                            .into(),
                    );
                }
            }
        }
    }
    use tauri::Manager;
    app.path()
        .app_local_data_dir()
        .map_err(|_| "Cannot resolve application data location".into())
}

#[cfg(any(test, all(windows, feature = "store-distribution")))]
fn store_root(local_folder: &Path) -> Result<PathBuf, String> {
    if !local_folder.is_absolute() {
        return Err("Package local data folder must be absolute".into());
    }
    Ok(local_folder.join("AppteriskMessenger"))
}

pub fn browser_directory(canonical: &Path) -> Result<PathBuf, &'static str> {
    if !canonical.is_absolute() {
        return Err("Browser profile path must be absolute");
    }
    // Wry converts paths to UTF-8 for WebKitGTK. Refuse lossy profile aliases.
    #[cfg(target_os = "linux")]
    if canonical.to_str().is_none() {
        return Err("WebKit requires a UTF-8 profile directory");
    }
    let normal = dunce::simplified(canonical);
    #[cfg(windows)]
    if normal
        .as_os_str()
        .as_encoded_bytes()
        .starts_with(b"\\\\?\\")
    {
        return Err(
            "Profile path cannot be represented as an ordinary Windows path; existing data is unchanged",
        );
    }
    Ok(normal.to_path_buf())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn normalizes_verbatim_drive_without_changing_components() {
        assert_eq!(
            browser_directory(Path::new(r"\\?\C:\Users\Fixture\UserData")).unwrap(),
            PathBuf::from(r"C:\Users\Fixture\UserData")
        );
        assert_eq!(
            browser_directory(Path::new(r"C:\Users\Fixture\UserData")).unwrap(),
            PathBuf::from(r"C:\Users\Fixture\UserData")
        );
    }
    #[test]
    fn rejects_unrepresentable_verbatim_paths_and_relative_paths() {
        assert!(browser_directory(Path::new(r"\\?\UNC\server\share\UserData")).is_err());
        assert!(browser_directory(Path::new("UserData")).is_err());
    }
}

#[cfg(test)]
mod store_tests {
    use super::*;
    #[test]
    fn package_profile_root_is_stable_and_separate_from_standalone() {
        let package_local = std::env::temp_dir()
            .join("package-fixture")
            .join("LocalState");
        let first = store_root(&package_local).unwrap();
        assert_eq!(first, store_root(&package_local).unwrap());
        assert!(first.starts_with(&package_local));
        assert_eq!(first.file_name().unwrap(), "AppteriskMessenger");
        assert!(store_root(Path::new("relative/LocalState")).is_err());
    }
}
