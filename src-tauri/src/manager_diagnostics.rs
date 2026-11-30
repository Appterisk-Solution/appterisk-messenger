//! Debug-only integration exercise. Separate disposable profiles, no real credentials.
use crate::{accounts, database, diagnostics::evaluate, probe::Bounds};
use serde_json::{Value, json};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};
use tauri::{Manager, Webview};
use windows::core::BOOL;
type Result<T> = std::result::Result<T, String>;

fn visible(view: &Webview) -> Result<bool> {
    let (tx, rx) = mpsc::channel();
    view.with_webview(move |native| {
        let mut flag = BOOL(0);
        let result = unsafe { native.controller().IsVisible(&mut flag) }
            .map(|()| flag.as_bool())
            .map_err(|_| "Native visibility getter failed".into());
        let _ = tx.send(result);
    })
    .map_err(|_| "Cannot schedule visibility check")?;
    rx.recv_timeout(Duration::from_secs(5))
        .map_err(|_| "Visibility check timed out")?
}
fn ready(view: &Webview, origin: &str) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(45) {
        if evaluate(
            view,
            &format!(
                "location.origin === {} && document.readyState === 'complete'",
                serde_json::to_string(origin).unwrap()
            ),
        )
        .unwrap_or(Value::Null)
            == true
        {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Err("Official remote origin did not finish loading; network test is inconclusive.".into())
}
fn remote_denial(view: &Webview, origin: &str) -> Result<Value> {
    evaluate(
        view,
        r#"window.__appteriskIpcDiagnostic=null;void(async()=>{const out={origin:location.origin};for(const command of ['chat_link_pending','chat_link_submit','chat_link_open','chat_link_defaults','account_snapshot','account_add','restart_mode','reload_probe','desktop_snapshot','desktop_save','desktop_unlock','desktop_password','desktop_permission','desktop_permission_reply','update_snapshot','update_preferences','update_check','update_download','update_cancel','update_install']){if(!window.__TAURI_INTERNALS__?.invoke){out[command]='no-bridge';continue;}try{await window.__TAURI_INTERNALS__.invoke(command,{});out[command]='ACCEPTED';}catch(e){out[command]=/forbidden|not allowed|denied/i.test(String(e))?'denied':'unexpected-error';}}window.__appteriskIpcDiagnostic=out;})();true"#,
    )?;
    for _ in 0..100 {
        let result = evaluate(view, "window.__appteriskIpcDiagnostic ?? null")?;
        if !result.is_null() {
            if result["origin"] != origin
                || [
                    "chat_link_pending",
                    "chat_link_submit",
                    "chat_link_open",
                    "chat_link_defaults",
                    "account_snapshot",
                    "account_add",
                    "restart_mode",
                    "reload_probe",
                    "desktop_snapshot",
                    "desktop_save",
                    "desktop_unlock",
                    "desktop_password",
                    "desktop_permission",
                    "desktop_permission_reply",
                    "update_snapshot",
                    "update_preferences",
                    "update_check",
                    "update_download",
                    "update_cancel",
                    "update_install",
                ]
                .iter()
                .any(|c| !matches!(result[*c].as_str(), Some("denied" | "no-bridge")))
            {
                return Err(format!("Remote IPC denial failed: {result}"));
            }
            return Ok(result);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err("Remote IPC diagnostic timed out".into())
}
pub fn start(app: &tauri::AppHandle) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let Some(index) = args.iter().position(|a| a == "--manager-diagnostic") else {
        return Ok(());
    };
    let stage = args.get(index + 1).ok_or("Missing manager stage")?.clone();
    let run = args.get(index + 2).ok_or("Missing run ID")?.clone();
    if !matches!(
        stage.as_str(),
        "seed" | "verify" | "remove" | "telegram-first-load" | "chat-links"
    ) || uuid::Uuid::parse_str(&run).is_err()
    {
        return Err("Invalid manager diagnostic arguments".into());
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let result = tauri::async_runtime::block_on(execute(&app, &stage));
        let report = match result {
            Ok(value) => value,
            Err(error) => json!({"passed":false,"error":error}),
        };
        if let Ok(root) = app.path().app_local_data_dir() {
            let _ = std::fs::write(
                root.join("diagnostic-runs")
                    .join(&run)
                    .join(format!("manager-{stage}.json")),
                report.to_string(),
            );
        }
        println!("{report}");
        app.exit(if report["passed"] == true { 0 } else { 1 });
    });
    Ok(())
}
async fn execute(app: &tauri::AppHandle, stage: &str) -> Result<Value> {
    if stage == "chat-links" {
        return link_checks(app).await;
    }
    let state = app.state::<accounts::AccountState>();
    let mut r = state.0.lock().await;
    if stage == "telegram-first-load" {
        let account = match r.db.accounts()?.into_iter().next() {
            Some(account) => account,
            None => {
                r.db.add_platform("Fresh Telegram fixture", None, "telegram")?
            }
        };
        let bounds = Bounds {
            x: 90.0,
            y: 90.0,
            width: 850.0,
            height: 600.0,
        };
        accounts::switch(app, &mut r, &account.id, bounds).await?;
        let view = app
            .get_webview(&accounts::label(&account.id))
            .ok_or("Missing Telegram view")?;
        ready(&view, "https://web.telegram.org")?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(40) {
            if evaluate(
                &view,
                "Array.from(document.querySelectorAll('input,button,canvas')).some(e=>e.getBoundingClientRect().width>0 && e.getBoundingClientRect().height>0)",
            )? == true
            {
                evaluate(&view, "window.__appteriskTelegramReuse=true;true")?;
                accounts::switch(app, &mut r, &account.id, bounds).await?;
                if evaluate(&view, "window.__appteriskTelegramReuse===true")? != true {
                    return Err("Telegram selection reloaded the document".into());
                }
                return Ok(
                    json!({"passed":true,"telegram_first_load_rendered":true,"reload":false,"account_id":account.id}),
                );
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let metadata = evaluate(
            &view,
            "({ready:document.readyState,bodyChildren:document.body?.children.length,visibility:document.visibilityState})",
        )?;
        return Err(format!("Telegram first load remained blank: {metadata}"));
    }
    let manifest = r.root.join("expected-ids.json");
    if stage == "seed" {
        let legacy = r
            .root
            .join("compatibility-profiles")
            .join(database::LEGACY_IDS[0]);
        std::fs::create_dir_all(&legacy).map_err(|_| "Cannot prepare synthetic adoption")?;
        std::fs::write(
            legacy.join("synthetic-adoption-marker.txt"),
            b"public fixture only",
        )
        .map_err(|_| "Cannot write public marker")?;
        r.db.add("Adopted fixture", Some(database::LEGACY_IDS[0]))?;
        r.db.add("Second fixture", None)?;
        r.db.add("Third fixture", None)?;
        r.db.add_platform("Telegram fixture", None, "telegram")?;
        r.db.add_platform("Discord fixture", None, "discord")?;
        let ids: Vec<_> =
            r.db.accounts()?
                .iter()
                .rev()
                .map(|a| a.id.clone())
                .collect();
        r.db.reorder(&ids)?;
        std::fs::write(
            &manifest,
            serde_json::to_vec(&ids).map_err(|_| "Cannot encode fixture IDs")?,
        )
        .map_err(|_| "Cannot record fixture IDs")?;
    }
    let ids: Vec<String> =
        serde_json::from_slice(&std::fs::read(&manifest).map_err(|_| "Missing fixture IDs")?)
            .map_err(|_| "Invalid fixture IDs")?;
    let accounts = r.db.accounts()?;
    if accounts.iter().map(|a| a.id.clone()).collect::<Vec<_>>() != ids {
        return Err("Account identifiers/order were not preserved across restart".into());
    }
    if stage != "seed" && r.db.settings()?.last_active_account.as_ref() != ids.last() {
        return Err("Last selected account was not restored in SQLite".into());
    }
    let bounds = Bounds {
        x: 90.0,
        y: 90.0,
        width: 850.0,
        height: 600.0,
    };
    let resized = Bounds {
        width: 700.0,
        height: 480.0,
        ..bounds
    };
    let mut remote_results = Vec::new();
    for account in &accounts {
        accounts::switch(app, &mut r, &account.id, bounds).await?;
        let view = app
            .get_webview(&accounts::label(&account.id))
            .ok_or("Missing initialized view")?;
        let platform = crate::platforms::available(&account.platform)?;
        ready(&view, platform.origin)?;
        evaluate(
            &view,
            "window.__appteriskManagerFixture = 'synthetic-no-reload-marker';true",
        )?;
        remote_results.push(remote_denial(&view, platform.origin)?);
    }
    // Provider service workers can replace a cached startup document after its
    // load event. Establish a quiet baseline before measuring switches; a
    // replacement during the actual switch assertions must still fail.
    let started = Instant::now();
    let mut quiet = Instant::now();
    loop {
        for account in &accounts {
            let view = app
                .get_webview(&accounts::label(&account.id))
                .ok_or("Missing baseline view")?;
            if evaluate(
                &view,
                "document.readyState === 'complete' && window.__appteriskManagerFixture === 'synthetic-no-reload-marker'",
            )? != true
            {
                quiet = Instant::now();
                evaluate(
                    &view,
                    "window.__appteriskManagerFixture = 'synthetic-no-reload-marker';true",
                )?;
            }
        }
        if quiet.elapsed() >= Duration::from_secs(3) {
            break;
        }
        if started.elapsed() >= Duration::from_secs(45) {
            return Err("Provider startup did not settle; switch test is inconclusive".into());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    for account in &accounts {
        accounts::switch(app, &mut r, &account.id, resized).await?;
        for other in &accounts {
            let view = app
                .get_webview(&accounts::label(&other.id))
                .ok_or("Missing reused view")?;
            if visible(&view)? != (other.id == account.id) {
                return Err("Switch showed more than the selected native view".into());
            }
            if evaluate(
                &view,
                "window.__appteriskManagerFixture === 'synthetic-no-reload-marker'",
            )? != true
            {
                return Err(format!(
                    "Switch recreated/reloaded a {} document (selected platform: {})",
                    other.platform, account.platform
                ));
            }
        }
    }
    accounts::block(app, &mut r, resized, true)?;
    for account in &accounts {
        if visible(
            &app.get_webview(&accounts::label(&account.id))
                .ok_or("Missing view")?,
        )? {
            return Err("Dialog failed to hide a native view".into());
        }
    }
    accounts::block(app, &mut r, resized, false)?;
    let active = app
        .get_webview(&accounts::label(ids.last().ok_or("Missing last ID")?))
        .ok_or("Missing active view")?;
    let size = active.size().map_err(|_| "Cannot inspect resized view")?;
    let scale = app
        .get_window("main")
        .ok_or("Missing main")?
        .scale_factor()
        .map_err(|_| "No DPI scale")?;
    if (f64::from(size.width) / scale - resized.width).abs() > 1.0
        || (f64::from(size.height) / scale - resized.height).abs() > 1.0
    {
        return Err("Native resize did not match logical content bounds".into());
    }
    // A locked trusted shell must not be able to show a native account either.
    {
        let s = app.state::<crate::desktop::DesktopState>();
        let mut d = s.0.lock().map_err(|_| "Desktop unavailable")?;
        d.lock.hash = Some(crate::app_lock::hash("public synthetic lock fixture")?);
    }
    drop(r);
    crate::desktop::lock_now(app).await?;
    for account in &accounts {
        if visible(
            &app.get_webview(&accounts::label(&account.id))
                .ok_or("Missing locked view")?,
        )? {
            return Err("Application lock left a native view visible".into());
        }
    }
    let caller = app.get_webview("main").ok_or("No trusted shell")?;
    if accounts::account_switch(
        app.clone(),
        caller.clone(),
        app.state::<accounts::AccountState>(),
        ids[0].clone(),
        resized,
    )
    .await
    .is_ok()
    {
        return Err("Locked trusted shell could switch accounts".into());
    }
    crate::desktop::desktop_unlock(app.clone(), caller, "public synthetic lock fixture".into())
        .await?;
    {
        let s = app.state::<crate::desktop::DesktopState>();
        s.0.lock().map_err(|_| "Desktop unavailable")?.lock.hash = None;
    }
    let mut r = state.0.lock().await;
    if stage == "remove" {
        let removed = &accounts[0];
        let path = database::profile_path(&r.root, removed)?;
        accounts::remove_account(app, &mut r, &removed.id, true)?;
        if !path.is_dir() || r.db.accounts()?.len() != accounts.len() - 1 {
            return Err("Removal changed profile storage or sibling metadata".into());
        }
        for a in accounts.iter().skip(1) {
            if app.get_webview(&accounts::label(&a.id)).is_none() {
                return Err("Removal destroyed another account view".into());
            }
        }
    }
    let legacy = r
        .root
        .join("compatibility-profiles")
        .join(database::LEGACY_IDS[0])
        .join("synthetic-adoption-marker.txt");
    if std::fs::read(&legacy).map_err(|_| "Adoption moved original profile")?
        != b"public fixture only"
    {
        return Err("Adoption changed original fixture".into());
    }
    drop(r);
    // Exercise the same centralized close path as X/Exit. RunEvent waits for acknowledgments.
    Ok(
        json!({"passed":true,"stage":stage,"account_ids":ids,"remote_origin_ipc":remote_results,"single_visible_view":true,"switch_without_reload":true,"dialog_hidden":true,"native_resize":true,"adoption_in_place":true,"lock_hides_native_views":true,"locked_command_rejected":true,"password_unlock_restores_account":true,"scope":"Disposable profiles only. No real login, notification or media claims."}),
    )
}

async fn link_checks(app: &tauri::AppHandle) -> Result<Value> {
    use crate::deep_links;
    let caller = app.get_webview("main").ok_or("Missing trusted shell")?;
    ready(&caller, "http://tauri.localhost")?;
    let cold = deep_links::chat_link_pending(app.clone(), caller.clone())?
        .ok_or("Cold-start link was lost")?;
    // Metadata sent to the shell deliberately excludes the destination URL.
    let cold = serde_json::to_value(cold).map_err(|_| "Cannot encode pending metadata")?;
    if cold["platform"] != "telegram" || cold.as_object().is_none_or(|o| o.len() != 2) {
        return Err("Unexpected pending link metadata".into());
    }
    let bounds = Bounds {
        x: 90.0,
        y: 90.0,
        width: 850.0,
        height: 600.0,
    };
    let state = app.state::<accounts::AccountState>();
    let (tg, wa) = {
        let mut r = state.0.lock().await;
        (
            r.db.add_platform("Link Telegram fixture", None, "telegram")?,
            r.db.add("Link WhatsApp fixture", None)?,
        )
    };
    crate::desktop::sync(app, &*state.0.lock().await)?;
    let request_id = cold["id"].as_str().ok_or("Missing request ID")?.to_string();
    if deep_links::chat_link_open(
        app.clone(),
        caller.clone(),
        request_id.clone(),
        Some(wa.id.clone()),
        bounds,
    )
    .await
    .is_ok()
    {
        return Err("Wrong-platform account accepted a link".into());
    }
    deep_links::chat_link_open(
        app.clone(),
        caller.clone(),
        request_id.clone(),
        Some(tg.id.clone()),
        bounds,
    )
    .await?;
    let view = app
        .get_webview(&accounts::label(&tg.id))
        .ok_or("No Telegram view")?;
    ready(&view, "https://web.telegram.org")?;
    let url = view
        .url()
        .map_err(|_| "Cannot inspect public fixture URL")?;
    // Telegram consumes the tgaddr fragment during startup; it need not remain in the address.
    if url.origin().ascii_serialization() != "https://web.telegram.org" || url.path() != "/a/" {
        return Err("Link was not routed into the pinned official Telegram client".into());
    }
    let remote = remote_denial(&view, "https://web.telegram.org")?;
    if remote["chat_link_open"] != "denied" && remote["chat_link_open"] != "no-bridge" {
        return Err("Remote page could invoke link commands".into());
    }
    crate::desktop::second_instance(app, vec!["tg://resolve?domain=telegram".into()]);
    let warm = serde_json::to_value(
        deep_links::chat_link_pending(app.clone(), caller.clone())?.ok_or("Warm link lost")?,
    )
    .map_err(|_| "Cannot encode pending metadata")?;
    if deep_links::chat_link_open(app.clone(), caller.clone(), request_id, None, bounds)
        .await
        .is_ok()
    {
        return Err("Stale request accepted".into());
    }
    {
        let desktop = app.state::<crate::desktop::DesktopState>();
        desktop.0.lock().map_err(|_| "Desktop busy")?.lock.locked = true;
    }
    if deep_links::chat_link_pending(app.clone(), caller.clone())?.is_some() {
        return Err("Locked shell exposed pending link".into());
    }
    let warm_id = warm["id"].as_str().ok_or("No warm ID")?.to_string();
    if deep_links::chat_link_open(
        app.clone(),
        caller.clone(),
        warm_id.clone(),
        Some(tg.id),
        bounds,
    )
    .await
    .is_ok()
    {
        return Err("Link bypassed lock".into());
    }
    {
        let desktop = app.state::<crate::desktop::DesktopState>();
        desktop.0.lock().map_err(|_| "Desktop busy")?.lock.locked = false;
    }
    deep_links::chat_link_open(app.clone(), caller, warm_id, None, bounds).await?;
    Ok(
        json!({"passed":true,"cold_start":true,"warm_activation":true,"official_client_navigation":true,"account_mismatch_rejected":true,"stale_request_rejected":true,"lock_enforced":true,"remote_ipc_denied":true}),
    )
}
