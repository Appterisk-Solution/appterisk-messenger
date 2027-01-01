//! Some WebKitGTK builds expose local file drops as links with no Files.
//! Cache the offered URI during motion, and read only on an explicit drop.
use crate::linux_profiles::active_origin;
use gtk::{
    gdk, gio,
    glib::{self, ToVariant},
    prelude::*,
};
use std::{cell::RefCell, collections::HashMap, io::Read, path::PathBuf, rc::Rc};
use tauri::{AppHandle, Emitter, Url};
use webkit2gtk::{WebView, WebViewExt};

const LIMIT: u64 = 32 * 1024 * 1024;

fn pdf_path(uri: &str) -> Option<PathBuf> {
    let url = Url::parse(uri).ok()?;
    if url.scheme() != "file"
        || url.host_str().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let path = url.to_file_path().ok()?;
    path.extension()?
        .to_str()?
        .eq_ignore_ascii_case("pdf")
        .then_some(path)
}

fn read_pdf(path: PathBuf) -> Option<(String, String)> {
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > LIMIT {
        return None;
    }
    let name = path.file_name()?.to_str()?.to_owned();
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > LIMIT || !bytes.starts_with(b"%PDF-") {
        return None;
    }
    Some((name, glib::base64_encode(&bytes).to_string()))
}

fn failed(app: &AppHandle, id: &str) {
    let _ = app.emit_to(
        "main", "account-error",
        serde_json::json!({
            "id":id,
            "message":"Could not attach the PDF. Use the attachment picker for large or unsupported files."
        }),
    );
}

pub fn attach(view: &WebView, app: AppHandle, id: String) {
    let pending = Rc::new(RefCell::new(None));
    let cache = pending.clone();
    view.connect_drag_data_received(move |_, ctx, _, _, data, _, _| {
        if data.target() != gdk::Atom::intern("text/uri-list")
            || ctx.drag_get_source_widget().is_some()
        {
            return;
        }
        let uris = data.uris();
        *cache.borrow_mut() = match uris.as_slice() {
            [uri] => pdf_path(uri).map(|path| (ctx.downgrade(), path)),
            _ => None,
        };
    });
    let cache = pending.clone();
    view.connect_drag_motion(move |_, ctx, _, _, time| {
        if cache
            .borrow()
            .as_ref()
            .is_some_and(|(weak, _)| weak.upgrade().as_ref() == Some(ctx))
            && ctx.actions().contains(gdk::DragAction::COPY)
        {
            ctx.drag_status(gdk::DragAction::COPY, time);
            return true;
        }
        false
    });
    view.connect_drag_drop(move |view, ctx, x, y, time| {
        let Some((weak, path)) = pending.borrow_mut().take() else {
            return false;
        };
        if weak.upgrade().as_ref() != Some(ctx) {
            return false;
        }
        let Some(expected) = active_origin(view, &app, &id) else {
            ctx.drag_finish(false, false, time);
            return true;
        };
        let page = view.uri();
        ctx.drag_finish(true, false, time);
        let weak = view.downgrade();
        let app = app.clone();
        let id = id.clone();
        glib::MainContext::default().spawn_local(async move {
            let result = gio::spawn_blocking(move || read_pdf(path)).await;
            let Some(view) = weak.upgrade() else { return };
            if view.uri() != page || active_origin(&view, &app, &id) != Some(expected) {
                return;
            }
            let Ok(Some((name, encoded))) = result else {
                return failed(&app, &id);
            };
            let zoom = view.zoom_level();
            let args = HashMap::from([
                ("expected", expected.to_variant()),
                ("name", name.to_variant()),
                ("encoded", encoded.to_variant()),
                ("x", (x as f64 / zoom).to_variant()),
                ("y", (y as f64 / zoom).to_variant()),
            ])
            .to_variant();
            view.call_async_javascript_function(
                concat!("return (", include_str!("linux_drop.js"), ");"),
                Some(&args),
                Some("appterisk-drop"),
                None,
                None::<&gio::Cancellable>,
                move |result| {
                    if std::env::args().any(|arg| arg == "--attachment-check") {
                        let route = result.as_ref().ok().map(|v| v.to_string());
                        let stage = match route.as_deref() {
                            Some("picker") => "inline-picker",
                            Some("menu-picker") => "menu-picker",
                            Some("document-picker") => "document-picker",
                            Some("document-activated") => "document-activated",
                            Some("drop-outside") => "drop-outside",
                            Some("no-attach") => "no-attach",
                            Some("no-document") => "no-document",
                            _ => "drop-interrupted",
                        };
                        eprintln!("Attachment check: {stage}");
                    }
                    if result.is_err() {
                        failed(&app, &id)
                    }
                },
            );
        });
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_local_pdf_uris_are_handled() {
        assert_eq!(
            pdf_path("file:///home/user/sample%20file.PDF"),
            Some(PathBuf::from("/home/user/sample file.PDF"))
        );
        for uri in [
            "https://example.org/test.pdf",
            "file://server/example.pdf",
            "file:///tmp/test.pdf.exe",
            "file:///tmp/test.txt?file.pdf",
        ] {
            assert_eq!(pdf_path(uri), None);
        }
    }

    #[test]
    fn drop_preserves_pdf_bytes_and_basename_and_rejects_invalid_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.pdf");
        let data = b"%PDF-1.7\n%\xff\n";
        std::fs::write(&path, data).unwrap();
        let (name, encoded) = read_pdf(path.clone()).unwrap();
        assert_eq!(name, "sample.pdf");
        assert_eq!(glib::base64_decode(&encoded).as_ref() as &[u8], data);
        let link = dir.path().join("link.pdf");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert!(read_pdf(link).is_none());
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(LIMIT + 1)
            .unwrap();
        assert!(read_pdf(path.clone()).is_none());
        std::fs::write(&path, b"not a PDF").unwrap();
        assert!(read_pdf(path).is_none());
    }
}
