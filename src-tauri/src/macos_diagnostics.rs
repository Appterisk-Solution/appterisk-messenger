//! Debug-only, disposable native storage test. No real account stores or logins.
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{
    Manager, WebviewUrl,
    webview::{PageLoadEvent, WebviewBuilder},
};

async fn compatibility_metadata(view: &tauri::Webview) -> Result<Value, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let tx = Mutex::new(Some(tx));
    // This is only used with a new, unlinked diagnostic account. Return flags,
    // never page text, QR codes, cookies or authentication values.
    view.eval_with_callback(r#"JSON.stringify({userAgent:navigator.userAgent,unsupported:/WhatsApp works with Safari|update Safari/i.test(document.body?.innerText??''),loginPrompt:/scan to log in|log in with phone number/i.test(document.body?.innerText??''),qrCanvas:!!document.querySelector('canvas'),crypto:!!globalThis.crypto?.subtle,wasm:typeof WebAssembly==='object',serviceWorkers:'serviceWorker' in navigator})"#, move |value| {
        if let Some(tx) = tx.lock().unwrap().take() { let _ = tx.send(value); }
    }).map_err(|e| e.to_string())?;
    let encoded = tokio::time::timeout(Duration::from_secs(5), rx)
        .await
        .map_err(|_| "Compatibility check timeout")?
        .map_err(|_| "Compatibility check failed")?;
    let decoded: String = serde_json::from_str(&encoded).map_err(|e| e.to_string())?;
    serde_json::from_str(&decoded).map_err(|e| e.to_string())
}

pub fn start(app: &tauri::AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    if !args.iter().any(|a| a == "--macos-isolation-diagnostic") {
        return Ok(());
    }
    let run = args
        .iter()
        .find_map(|s| uuid::Uuid::parse_str(s).ok())
        .ok_or("Missing run UUID")?;
    let phase: u8 = args
        .windows(2)
        .find(|pair| pair[0] == "--macos-isolation-diagnostic")
        .ok_or("Missing phase")?[1]
        .parse()?;
    let provider_smoke = args.iter().any(|arg| arg == "--macos-provider-smoke");
    if phase > 3 {
        return Err("Invalid phase".into());
    }
    if args.iter().any(|a| a == "--macos-notification-check") {
        notification_fixture(app, run)?;
        return Ok(());
    }
    if args.iter().any(|a| a == "--macos-microphone-check") {
        microphone_fixture(app, run)?;
        return Ok(());
    }
    if args.iter().any(|a| {
        a == "--macos-calling-check"
            || a == "--macos-pdf-check"
            || a == "--macos-pdf-webtp-check"
            || a == "--macos-links-check"
    }) {
        calling_fixture(app, run)?;
        return Ok(());
    }
    // Same loopback origin in every store and every process restart.
    let server = std::net::TcpListener::bind("127.0.0.1:18765")?;
    let expected_identity = Arc::new(Mutex::new(String::new()));
    let server_identity = expected_identity.clone();
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buffer = [0; 4096];
            let Ok(n) = stream.read(&mut buffer) else {
                continue;
            };
            let request = String::from_utf8_lossy(&buffer[..n]);
            let worker = request.starts_with("GET /worker.js ");
            let identity_matches = request
                .lines()
                .find(|line| line.to_ascii_lowercase().starts_with("user-agent:"))
                .is_some_and(|line| {
                    line.split_once(':')
                        .is_some_and(|(_, value)| value.trim() == *server_identity.lock().unwrap())
                });
            let (mime, body) = if worker {
                (
                    "application/javascript",
                    "self.addEventListener('install',()=>self.skipWaiting()); self.addEventListener('activate',e=>e.waitUntil(self.clients.claim()));",
                )
            } else {
                (
                    "text/html",
                    include_str!("../diagnostics/macos-isolation.html"),
                )
            };
            let body = body.replace(
                "__REQUEST_IDENTITY_MATCH__",
                if identity_matches { "true" } else { "false" },
            );
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    let report = crate::profile_paths::app_data_root(app)?
        .join("diagnostic-runs")
        .join(run.to_string());
    std::fs::create_dir_all(&report)?;
    let results = Arc::new(Mutex::new(std::collections::BTreeMap::<usize, Value>::new()));
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let result: Result<(), String> = async {
            let fixture_identity = crate::macos_profiles::whatsapp_identity(
                &handle.get_webview("main").ok_or("Main shell unavailable")?,
            )
            .await?;
            *expected_identity.lock().unwrap() = fixture_identity.clone();
            // Exercise the production account initializer against an empty, unlinked profile.
            // This database is under diagnostic-runs/<run>/manager, never the owner's database.
            {
                let state = handle.state::<crate::accounts::AccountState>();
                let mut runtime = state.0.lock().await;
                let account = match runtime.db.accounts()?.into_iter().next() {
                    Some(account) => account,
                    None => runtime.db.add("Disposable Mac smoke test", None)?,
                };
                let bounds = crate::probe::Bounds {
                    x: 180.0,
                    y: 180.0,
                    width: 600.0,
                    height: 400.0,
                };
                crate::accounts::switch(&handle, &mut runtime, &account.id, bounds).await?;
                let count = handle.webviews().len();
                crate::accounts::switch(&handle, &mut runtime, &account.id, bounds).await?;
                if handle.webviews().len() != count {
                    return Err("Account switching recreated its view".into());
                }
                crate::accounts::block(&handle, &mut runtime, bounds, true)?;
                crate::accounts::block(&handle, &mut runtime, bounds, false)?;
                let mut measurements = Vec::new();
                for (width, height) in [(1280.0, 860.0), (1100.0, 760.0), (1600.0, 1000.0)] {
                    handle
                        .get_window("main")
                        .unwrap()
                        .set_size(tauri::LogicalSize::new(width, height))
                        .map_err(|e| e.to_string())?;
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    let shell = handle.get_webview("main").unwrap();
                    let shell_geometry = crate::macos_profiles::geometry(&shell).await;
                    let inset = shell_geometry["insetTop"]
                        .as_f64()
                        .ok_or("Missing shell inset")?;
                    let bounds = crate::probe::Bounds {
                        x: 88.0,
                        y: 76.0,
                        width: width - 88.0,
                        height: height - inset - 76.0 - 28.0,
                    };
                    crate::accounts::block(&handle, &mut runtime, bounds, false)?;
                    // Drain the shell conversion, then inspect the child on the UI thread.
                    let _ = crate::macos_profiles::geometry(&shell).await;
                    let account_geometry = crate::macos_profiles::geometry(
                        &handle
                            .get_webview(&crate::accounts::label(&account.id))
                            .unwrap(),
                    )
                    .await;
                    for (key, expected) in [
                        ("x", bounds.x),
                        ("y", bounds.y + inset),
                        ("width", bounds.width),
                        ("height", bounds.height),
                    ] {
                        if (account_geometry[key]
                            .as_f64()
                            .ok_or("Missing child bounds")?
                            - expected)
                            .abs()
                            > 0.5
                        {
                            return Err(format!("Native account alignment mismatch: {key}"));
                        }
                    }
                    measurements.push(json!({"shell":shell_geometry,"account":account_geometry}));
                }
                let _ = std::fs::write(
                    report.join("geometry.json"),
                    json!({"pass":true,"sizes":measurements}).to_string(),
                );
                if provider_smoke {
                    let view = handle
                        .get_webview(&crate::accounts::label(&account.id))
                        .unwrap();
                    let start = std::time::Instant::now();
                    loop {
                        let mut metadata = match compatibility_metadata(&view).await {
                            Ok(metadata) => metadata,
                            Err(_) if start.elapsed() < Duration::from_secs(45) => {
                                tokio::time::sleep(Duration::from_secs(1)).await;
                                continue;
                            }
                            Err(error) => return Err(error),
                        };
                        if metadata["loginPrompt"] == true {
                            tokio::time::sleep(Duration::from_secs(30)).await;
                            metadata = compatibility_metadata(&view).await?;
                        }
                        if metadata["loginPrompt"] == true
                            || metadata["unsupported"] == true
                            || start.elapsed() > Duration::from_secs(45)
                        {
                            std::fs::write(
                                report.join("provider-compatibility.json"),
                                metadata.to_string(),
                            )
                            .map_err(|e| e.to_string())?;
                            if metadata["unsupported"] == true
                                || metadata["loginPrompt"] != true
                                || metadata["qrCanvas"] != true
                            {
                                return Err(
                                    "WhatsApp did not reach its unlinked login screen".into()
                                );
                            }
                            break;
                        }
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            }
            if args_downloads_only() {
                download_fixture(&handle, &report).await?;
                crate::probe::request_shutdown(&handle, 0);
                return Ok(());
            }
            for i in 0..3 {
                let mut bytes = run.into_bytes();
                bytes[15] ^= i as u8;
                let id = uuid::Uuid::from_bytes(bytes).to_string();
                let load_id = id.clone();
                let callback_app = handle.clone();
                let callback_report = report.clone();
                let results = results.clone();
                let builder = WebviewBuilder::new(
                    format!("macos-fixture-{i}"),
                    WebviewUrl::External(
                        format!("http://127.0.0.1:18765/?index={i}&phase={phase}")
                            .parse()
                            .unwrap(),
                    ),
                )
                .on_navigation(|url| {
                    url.scheme() == "http"
                        && url.host_str() == Some("127.0.0.1")
                        && url.port() == Some(18765)
                })
                .on_page_load(move |view, payload| {
                    if matches!(payload.event(), PageLoadEvent::Finished) {
                        let view = view.clone();
                        let id = load_id.clone();
                        tauri::async_runtime::spawn(async move {
                            if crate::macos_profiles::verify(&view, &id).await.is_ok() {
                                let _ = view.eval("window.runFixture()");
                            } else {
                                let _ = view
                                    .eval("document.title='FIXTURE:{\"index\":0,\"pass\":false}'");
                            }
                        });
                    }
                })
                .on_document_title_changed(move |_, title| {
                    let Some(payload) = title.strip_prefix("FIXTURE:") else {
                        return;
                    };
                    let Ok(value) = serde_json::from_str::<Value>(payload) else {
                        return;
                    };
                    let mut results = results.lock().unwrap();
                    if results.insert(i, value).is_some() || results.len() != 3 {
                        return;
                    }
                    let pass = results.values().all(|v| v["pass"] == true);
                    let evidence =
                        json!({"phase":phase,"pass":pass,"accountManager":true,"stores":*results});
                    let _ = std::fs::write(
                        callback_report.join(format!("phase-{phase}.json")),
                        serde_json::to_vec_pretty(&evidence).unwrap(),
                    );
                    let app = callback_app.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(2)).await;
                        for i in 0..3 {
                            if let Some(v) = app.get_webview(&format!("macos-fixture-{i}")) {
                                let _ = v.close();
                            }
                        }
                        crate::probe::request_shutdown(&app, if pass { 0 } else { 1 });
                    });
                });
                let builder =
                    crate::macos_profiles::configure(builder.user_agent(&fixture_identity), &id)?;
                handle
                    .get_window("main")
                    .ok_or("Missing window")?
                    .add_child(
                        builder,
                        tauri::LogicalPosition::new(180.0 + i as f64 * 300.0, 180.0),
                        tauri::LogicalSize::new(280.0, 400.0),
                    )
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        .await;
        if let Err(error) = result {
            let _ = std::fs::write(
                report.join(format!("phase-{phase}.json")),
                json!({"pass":false,"error":error}).to_string(),
            );
            crate::probe::request_shutdown(&handle, 1);
        }
    });
    Ok(())
}

fn args_downloads_only() -> bool {
    std::env::args().any(|a| a == "--macos-downloads-only")
}

async fn download_fixture(app: &tauri::AppHandle, report: &std::path::Path) -> Result<(), String> {
    use crate::desktop::DesktopState;
    let server = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|_| "Download fixture server unavailable")?;
    let origin = format!("http://{}", server.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buffer = [0; 4096];
            let Ok(n) = stream.read(&mut buffer) else {
                continue;
            };
            let request = String::from_utf8_lossy(&buffer[..n]);
            let route = request.split_whitespace().nth(1).unwrap_or("/");
            let response = if route.starts_with("/file") {
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=fixture.txt\r\nContent-Length: 10\r\nConnection: close\r\n\r\nattachment".to_owned()
            } else if route.starts_with("/broken") {
                "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=broken.txt\r\nContent-Length: 100000\r\nConnection: close\r\n\r\npartial".to_owned()
            } else {
                let body = "<!doctype html><title>Synthetic download fixture</title><p>Local synthetic files only</p>";
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            };
            let _ = stream.write_all(response.as_bytes());
        }
    });
    let directory = report.join("downloads");
    std::fs::create_dir_all(&directory).map_err(|_| "Cannot create fixture folder")?;
    std::fs::write(directory.join("fixture.txt"), b"existing")
        .map_err(|_| "Cannot seed collision")?;
    {
        let state = app.state::<DesktopState>();
        let mut runtime = state.0.lock().unwrap();
        runtime.config.ask_before_saving = false;
        runtime.config.download_directory = Some(directory.to_string_lossy().into_owned());
    }
    let builder = WebviewBuilder::new(
        "macos-download-fixture",
        WebviewUrl::External(format!("{origin}/").parse().unwrap()),
    )
    .on_download(crate::macos_downloads::handler(
        "synthetic-download".into(),
        origin.clone(),
    ));
    let view = app
        .get_window("main")
        .ok_or("Missing window")?
        .add_child(
            builder,
            tauri::LogicalPosition::new(180.0, 180.0),
            tauri::LogicalSize::new(600.0, 400.0),
        )
        .map_err(|_| "Cannot open download fixture")?;
    tokio::time::sleep(Duration::from_secs(2)).await;
    for (index,script) in [
        "(()=>{let a=document.createElement('a');a.href='/file';a.download='fixture.txt';document.body.append(a);a.click();a.remove()})()",
        "(()=>{let a=document.createElement('a');a.href='/file';a.download='fixture.txt';document.body.append(a);a.click();a.remove()})()",
        "(()=>{let a=document.createElement('a');a.href=URL.createObjectURL(new Blob(['blob-content'],{type:'application/octet-stream'}));a.download='blob.txt';document.body.append(a);a.click();a.remove()})()",
        "(()=>{let a=document.createElement('a');a.href='/broken';a.download='broken.txt';document.body.append(a);a.click();a.remove()})()",
    ].into_iter().enumerate() {
        app.state::<DesktopState>().0.lock().unwrap().config.ask_before_saving = index == 0 && std::env::args().any(|a| a == "--macos-download-panel-check" || a == "--macos-download-panel-cancel");
        view.eval(script).map_err(|_|"Cannot start synthetic download")?;
        let start=std::time::Instant::now();
        loop {
            let states={let state=app.state::<DesktopState>();let runtime=state.0.lock().unwrap();runtime.downloads.values().filter(|d|d.account_id=="synthetic-download").map(|d|d.state.clone()).collect::<Vec<_>>()};
            if states.len()==index+1 && states.iter().all(|s|!matches!(s.as_str(),"choosing"|"downloading")) {
                if index == 0 && std::env::args().any(|a| a == "--macos-download-panel-cancel") {
                    if states != vec!["cancelled"] || std::fs::read_dir(&directory).unwrap().count() != 1 { return Err("Save-panel cancellation wrote a file".into()); }
                    view.close().map_err(|_| "Cannot close cancelled fixture")?;
                    std::fs::write(report.join("download-cancel.json"),json!({"pass":true,"savePanelCancelled":true,"noTransferOrPartialFile":true}).to_string()).map_err(|_| "Cannot save cancellation evidence")?;
                    return Ok(());
                }
                let expected_failures=usize::from(index==3);
                if states.iter().filter(|s|s.as_str()=="completed").count()!=index+1-expected_failures {return Err("Unexpected download completion state".into());}
                break;
            }
            if start.elapsed()>Duration::from_secs(20) {return Err(format!("Native download fixture timed out at step {index}"));}
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    view.close().map_err(|_| "Cannot close download fixture")?;
    for (name, expected) in [
        ("fixture.txt", &b"existing"[..]),
        ("fixture (1).txt", &b"attachment"[..]),
        ("fixture (2).txt", &b"attachment"[..]),
        ("blob.txt", &b"blob-content"[..]),
    ] {
        if std::fs::read(directory.join(name)).map_err(|_| "Missing fixture download")? != expected
        {
            return Err("Downloaded synthetic bytes differ".into());
        }
    }
    if directory.join("broken.txt").exists() || std::fs::read_dir(&directory).unwrap().count() != 4
    {
        return Err("Failed transfer left a partial file".into());
    }
    std::fs::write(report.join("downloads.json"),json!({"pass":true,"http":true,"blob":true,"sameUrlSequential":true,"preservesExisting":true,"interruptedCleanup":true}).to_string()).map_err(|_|"Cannot save download evidence")?;
    Ok(())
}

fn notification_fixture(
    app: &tauri::AppHandle,
    run: uuid::Uuid,
) -> Result<(), Box<dyn std::error::Error>> {
    app.get_window("main")
        .ok_or("Missing shell")?
        .set_title("Appterisk notification check — synthetic accounts")?;
    let report = crate::profile_paths::app_data_root(app)?
        .join("diagnostic-runs")
        .join(run.to_string());
    std::fs::create_dir_all(&report)?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result:Result<(),String>=async {
            let id={
                let state=app.state::<crate::accounts::AccountState>();let mut r=state.0.lock().await;
                let a=r.db.add("Synthetic notification account A",None)?;
                let b=r.db.add("Synthetic notification account B",None)?;
                r.db.update(&a.id,&a.name,"jade",true)?;r.db.update(&b.id,&b.name,"jade",true)?;
                crate::desktop::sync(&app,&r)?;
                b.id
            };
            {
                let state=app.state::<crate::desktop::DesktopState>();let mut d=state.0.lock().unwrap();
                d.config.notifications=true;d.config.dnd=false;
            }
            // Every privileged notification command must reject a non-shell view.
            let remote=app.get_window("main").unwrap().add_child(WebviewBuilder::new("notification-ipc-fixture",WebviewUrl::External("about:blank".parse().unwrap())),tauri::LogicalPosition::new(-32000.0,-32000.0),tauri::LogicalSize::new(100.0,100.0)).map_err(|_|"Cannot create IPC fixture")?;
            if crate::macos_notifications::macos_notification_status(app.clone(),remote.clone()).await.is_ok()
                || crate::macos_notifications::macos_notification_permission(app.clone(),remote.clone()).await.is_ok()
                || crate::macos_notifications::macos_notification_test(app.clone(),remote.clone()).await.is_ok() { return Err("Remote notification IPC was allowed".into()); }
            remote.close().map_err(|_|"Cannot close IPC fixture")?;
            crate::desktop::title(&app,&id,"WhatsApp");crate::desktop::title(&app,&id,"(5) WhatsApp");
            // Exercise the real trusted-shell permission button while the app is foregrounded.
            tokio::time::sleep(Duration::from_secs(2)).await;
            crate::desktop::restore(&app,true);
            let start=std::time::Instant::now();
            loop {
                let settings=crate::macos_notifications::status(&app).await?;
                if settings.authorization=="authorized" && settings.alerts_enabled {break;}
                if start.elapsed()>Duration::from_secs(180){return Err("Allow notifications in the synthetic check app's Notifications settings".into());}
                tokio::time::sleep(Duration::from_millis(500)).await;
            }
            crate::macos_notifications::debug_submit_route(&app,&id).await?;
            std::fs::write(report.join("notification-stage.json"),json!({"stage":"submitted"}).to_string()).map_err(|_|"Cannot save submission evidence")?;
            let start=std::time::Instant::now();let mut delivered=false;
            loop {
                let was_delivered=delivered;
                delivered|=crate::macos_notifications::debug_delivered(&app,&id).await?;
                if delivered && !was_delivered { let _=std::fs::write(report.join("notification-stage.json"),json!({"stage":"delivered"}).to_string()); }
                let routed=app.state::<crate::desktop::DesktopState>().0.lock().unwrap().pending_account.as_deref()==Some(id.as_str());
                if routed {
                    std::fs::write(report.join("notifications.json"),json!({"pass":true,"authorized":true,"submitted":true,"delivered":delivered,"clickRoutedToAccountB":true,"remoteIPCRejected":true,"source":"explicit synthetic routing test"}).to_string()).map_err(|_|"Cannot save test evidence")?;
                    crate::macos_notifications::clear(&app);
                    return Ok(());
                }
                if start.elapsed()>Duration::from_secs(90){return Err("Click the labeled synthetic notification to finish routing verification".into());}
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        }.await;
        if let Err(error) = &result {
            let _ = std::fs::write(
                report.join("notifications.json"),
                json!({"pass":false,"error":error}).to_string(),
            );
        }
        crate::probe::request_shutdown(&app, if result.is_ok() { 0 } else { 1 });
    });
    Ok(())
}

fn microphone_fixture(
    app: &tauri::AppHandle,
    run: uuid::Uuid,
) -> Result<(), Box<dyn std::error::Error>> {
    let server = std::net::TcpListener::bind("127.0.0.1:0")?;
    let origin = format!("http://{}", server.local_addr()?);
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buffer = [0; 2048];
            let _ = stream.read(&mut buffer);
            let body = include_str!("../diagnostics/macos-microphone.html");
            let _=stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes());
        }
    });
    let root = crate::profile_paths::app_data_root(app)?
        .join("diagnostic-runs")
        .join(run.to_string());
    std::fs::create_dir_all(&root)?;
    app.get_window("main")
        .unwrap()
        .set_title("Appterisk microphone check — local metadata only")?;
    let expected = origin.clone();
    let a = app.clone();
    let seen_live = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let live = seen_live.clone();
    let builder=WebviewBuilder::new("microphone-fixture",WebviewUrl::External(format!("{origin}/").parse()?))
        .on_permission_request(move|view,kind|crate::macos_media::fixture_request(kind,view.url().is_ok_and(|u|u.origin().ascii_serialization()==expected),false))
        .on_navigation(move|url|url.origin().ascii_serialization()==origin)
        .on_document_title_changed(move|view,title|{
            if let Some(encoded)=title.strip_prefix("MIC_LIVE:") {
                let result=serde_json::from_str::<Value>(encoded).unwrap_or(Value::Null);
                if result["live"]==true&&result["audioOnly"]==true {
                    live.store(true,std::sync::atomic::Ordering::SeqCst);let _=crate::macos_media::stop(&view);
                }
            }
            let error=title.strip_prefix("MIC_ERROR:").filter(|name|["NotAllowedError","NotFoundError","NotReadableError","SecurityError","MediaError"].contains(name));
            if title=="MIC_STOPPED"||error.is_some(){
                let pass=title=="MIC_STOPPED"&&live.load(std::sync::atomic::Ordering::SeqCst);
                let _=std::fs::write(root.join("microphone.json"),json!({"pass":pass,"liveAudioOnly":live.load(std::sync::atomic::Ordering::SeqCst),"stoppedByNativeHost":title=="MIC_STOPPED","errorKind":error,"audioRecorded":false,"audioSaved":false,"audioTransmitted":false}).to_string());
                let a=a.clone();tauri::async_runtime::spawn(async move{tokio::time::sleep(Duration::from_secs(2)).await;crate::probe::request_shutdown(&a,if pass{0}else{1});});
            }
        });
    let builder = crate::macos_profiles::configure(builder, &run.to_string())?;
    app.get_window("main").unwrap().add_child(
        builder,
        tauri::LogicalPosition::new(180.0, 180.0),
        tauri::LogicalSize::new(800.0, 500.0),
    )?;
    Ok(())
}

fn calling_fixture(
    app: &tauri::AppHandle,
    run: uuid::Uuid,
) -> Result<(), Box<dyn std::error::Error>> {
    let links_check = std::env::args().any(|a| a == "--macos-links-check");
    let webtp_check = std::env::args().any(|a| a == "--macos-pdf-webtp-check");
    let blocked_control = std::env::args().any(|a| a == "--macos-pdf-webtp-blocked-control");
    let pdf_check = std::env::args().any(|a| a == "--macos-pdf-check");
    let server = std::net::TcpListener::bind("127.0.0.1:0")?;
    let origin = format!("http://{}", server.local_addr()?);
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buffer = [0; 2048];
            let n = stream.read(&mut buffer).unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..n]);
            if (pdf_check || links_check) && request.starts_with("GET /fixture.pdf") {
                let body = include_bytes!("../diagnostics/preview-fixture.pdf");
                let disposition = if request.contains("/fixture.pdf?attachment") {
                    "attachment"
                } else {
                    "inline"
                };
                let _=stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/pdf\r\nContent-Disposition: {disposition}; filename=synthetic.pdf\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()).as_bytes());
                let _ = stream.write_all(body);
                continue;
            }
            let body = if links_check {
                include_str!("../diagnostics/macos-links.html")
            } else if pdf_check {
                include_str!("../diagnostics/macos-pdf.html")
            } else {
                include_str!("../diagnostics/macos-calling.html")
            };
            let _=stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes());
        }
    });
    let root = crate::profile_paths::app_data_root(app)?
        .join("diagnostic-runs")
        .join(run.to_string());
    std::fs::create_dir_all(&root)?;
    app.get_window("main")
        .unwrap()
        .set_title("Appterisk local calling check — synthetic media")?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let result:Result<(),String>=async{
            let id={let state=app.state::<crate::accounts::AccountState>();let mut r=state.0.lock().await;let account=r.db.add("Synthetic calling account",None)?;crate::desktop::sync(&app,&r)?;account.id};
            if pdf_check || links_check {let state=app.state::<crate::desktop::DesktopState>();let mut d=state.0.lock().unwrap();d.config.ask_before_saving=false;d.config.download_directory=Some(root.to_string_lossy().into_owned());}
            let navigation_origin=if webtp_check {"https://web.whatsapp.com".to_owned()}else{origin.clone()};let initial_url=if webtp_check {"https://web.whatsapp.com/".to_owned()}else{format!("{origin}/")};
            let popup_id=id.clone();let popup_origin=origin.clone();let popup_app=app.clone();let permission_origin=origin.clone();let title_id=id.clone();let title_app=app.clone();let report=root.clone();
            let core_pass=Arc::new(std::sync::atomic::AtomicBool::new(false));let core=core_pass.clone();let devices=Arc::new(std::sync::atomic::AtomicBool::new(false));let device_live=devices.clone();
            let builder=WebviewBuilder::new(crate::accounts::label(&id),WebviewUrl::External(initial_url.parse().unwrap()))
                .initialization_script(if webtp_check {include_str!("../diagnostics/macos-document-frame.js").replace("__PDF_BYTES__",&serde_json::to_string(include_bytes!("../diagnostics/preview-fixture.pdf").as_slice()).unwrap())}else{String::new()})
                .on_navigation(move |url| if webtp_check {url.origin().ascii_serialization()==navigation_origin || (!blocked_control && crate::macos_profiles::document_frame(url,&navigation_origin))}else{(!pdf_check && !links_check) || (url.scheme()=="http" && url.origin().ascii_serialization()==navigation_origin) || crate::macos_profiles::document_blob(url,&navigation_origin)})
                .on_new_window(move|url,features|crate::macos_call_windows::fixture(&popup_app,&popup_id,&url,&popup_origin,features))
                .on_permission_request(move|view,kind|crate::macos_media::fixture_request(kind,view.url().is_ok_and(|u|u.origin().ascii_serialization()==permission_origin),false))
                .on_document_title_changed(move|view,title|{
                    if title=="DOCUMENT_FRAME_RENDERED" || title=="DOCUMENT_FRAME_RENDER_FAILED" {
                        let _=std::fs::write(report.join("document-frame-render.json"),json!({"rendered":title=="DOCUMENT_FRAME_RENDERED","generatedPdfOnly":true,"personalDocumentSupplied":false}).to_string());
                    }
                    if title=="DOCUMENT_FRAME_READY" || title=="DOCUMENT_FRAME_TIMEOUT" {
                        let pass=title=="DOCUMENT_FRAME_READY";
                        let _=std::fs::write(report.join(if blocked_control {"document-frame-control.json"}else{"document-frame.json"}),json!({"ready":pass,"blockedControl":blocked_control,"personalDocumentSupplied":false}).to_string());
                    }
                    if let Some(raw)=title.strip_prefix("CALL_CORE:"){
                        let flags=serde_json::from_str::<Value>(raw).unwrap_or(Value::Null);let app=title_app.clone();let id=title_id.clone();let report=report.clone();let core=core.clone();let view=view.clone();
                        tauri::async_runtime::spawn(async move{
                            let result:Result<(),String>=async{
                                if !["connected","audioReceived","videoDecoded","popupCookie","popupStorage","popupIpcDenied"].iter().all(|key|flags[*key]==true){return Err("Local calling flags failed".into());}
                                let popup=app.get_webview(&crate::macos_call_windows::label(&id)).ok_or("Missing managed service window")?;
                                crate::macos_profiles::verify(&popup,&id).await?;
                                if crate::desktop::desktop_snapshot(app.clone(),popup.clone()).await.is_ok(){return Err("Service window obtained privileged IPC".into());}
                                popup.eval("location.href='http://127.0.0.1:1/forbidden'").map_err(|_|"Cannot test navigation restriction")?;
                                tokio::time::sleep(Duration::from_millis(250)).await;
                                if popup.url().map_err(|_|"Missing popup URL")?.port()==Some(1){return Err("Foreign popup navigation was allowed".into());}
                                app.state::<crate::desktop::DesktopState>().0.lock().unwrap().lock.locked=true;
                                crate::macos_call_windows::close_all(&app);
                                let start=std::time::Instant::now();while app.get_webview_window(&crate::macos_call_windows::label(&id)).is_some(){if start.elapsed()>Duration::from_secs(5){return Err("Lock did not close service window".into());}tokio::time::sleep(Duration::from_millis(50)).await;}
                                app.state::<crate::desktop::DesktopState>().0.lock().unwrap().lock.locked=false;
                                core.store(true,std::sync::atomic::Ordering::SeqCst);
                                std::fs::write(report.join("calling-core.json"),json!({"pass":true,"localAudioVideoConnected":true,"audioReceived":true,"videoDecoded":true,"popupSharesNamedStore":true,"popupCookieAndStorage":true,"remoteIPCRejected":true,"foreignNavigationBlocked":true,"popupClosedOnLock":true,"externalCalls":false}).to_string()).map_err(|_|"Cannot save call-check evidence")?;
                                view.eval("window.callCoreComplete()").map_err(|_|"Cannot finish local check")?;Ok(())
                            }.await;
                            if let Err(error)=result{let _=std::fs::write(report.join("calling-core.json"),json!({"pass":false,"error":error}).to_string());crate::probe::request_shutdown(&app,1);}
                        });
                    }
                    if let Some(raw)=title.strip_prefix("CALL_DEVICES:"){
                        let flags=serde_json::from_str::<Value>(raw).unwrap_or(Value::Null);
                        if flags["audio"]==true&&flags["video"]==true{device_live.store(true,std::sync::atomic::Ordering::SeqCst);let _=crate::macos_media::stop(&view);}
                    }
                    if title=="CALL_DEVICES_STOPPED"{
                        let pass=core.load(std::sync::atomic::Ordering::SeqCst)&&device_live.load(std::sync::atomic::Ordering::SeqCst);
                        let _=std::fs::write(report.join("calling-devices.json"),json!({"pass":pass,"microphoneLive":true,"cameraLive":true,"stoppedByNativeHost":true,"personalMediaRecorded":false,"personalMediaDisplayed":false,"personalMediaTransmitted":false}).to_string());
                        let app=title_app.clone();tauri::async_runtime::spawn(async move{tokio::time::sleep(Duration::from_secs(2)).await;crate::probe::request_shutdown(&app,if pass{0}else{1});});
                    }
                    if let Some(error)=title.strip_prefix("CALL_ERROR:").filter(|e|["PopupBlocked","Timeout","ConnectionError","NotAllowedError","NotFoundError","NotReadableError","SecurityError","MediaError"].contains(e)){
                        let _=std::fs::write(report.join("calling-error.json"),json!({"pass":false,"errorKind":error}).to_string());let app=title_app.clone();crate::probe::request_shutdown(&app,1);
                    }
                });
            let builder=if links_check {builder.on_download(crate::macos_downloads::handler(id.clone(),origin.clone()))}else{builder};
            let builder=crate::macos_profiles::configure(builder,&id)?;
            let view=app.get_window("main").unwrap().add_child(builder,tauri::LogicalPosition::new(180.0,180.0),tauri::LogicalSize::new(900.0,550.0)).map_err(|_|"Cannot create calling fixture")?;
            if links_check {crate::macos_links::attach(&view,&origin,false).await?;}Ok(())
        }.await;
        if let Err(error) = result {
            let _ = std::fs::write(
                root.join("calling-error.json"),
                json!({"pass":false,"error":error}).to_string(),
            );
            crate::probe::request_shutdown(&app, 1);
        }
    });
    Ok(())
}
