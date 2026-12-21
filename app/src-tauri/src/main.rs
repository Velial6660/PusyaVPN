#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg_attr(target_os = "linux", path = "firewall_linux.rs")]
mod firewall;
mod diagnostics;
mod settings;
#[cfg_attr(target_os = "linux", path = "sys_linux.rs")]
mod sys;
mod token;
mod tray;
mod vpn;
#[cfg(target_os = "linux")]
mod window_linux;

use serde::{Deserialize, Serialize};
use settings::Settings;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager, State, WindowEvent};
use vpn::{Vpn, VpnState};

#[derive(Serialize)]
struct ServerView {
    name: String,
    host: String,
}

#[derive(Serialize)]
struct KeyView {
    id: u64,
    label: String,
}

#[derive(Serialize)]
struct SettingsView {
    has_token: bool,
    active_key_id: u64,
    saved_keys: Vec<KeyView>,
    key_page_linked: bool,
    token_masked: String,
    service_name: String,
    servers: Vec<ServerView>,
    lang: String,
    theme: String,
    server: String,
    kill_switch: bool,
    ad_block: bool,
    split_enabled: bool,
    split_mode: String,
    split_domains: String,
    bypass_method: String,
    sni: String,
    strategy: String,
    autostart: bool,
    connect_on_start: bool,
    version: String,
}

fn view(s: &Settings) -> SettingsView {
    let raw = s.token();
    let parsed = raw.as_deref().and_then(|t| token::parse(t).ok());
    let key_view = |id, token: &token::Token| KeyView {
        id,
        label: if token.service_name.is_empty() { token.username.clone() }
            else { format!("{} · {}", token.username, token.service_name) },
    };
    let mut saved_keys: Vec<_> = s.saved_keys.iter().filter_map(|key| {
        let raw = Settings::unprotect(&key.token_enc)?;
        Some(key_view(key.id, &token::parse(&raw).ok()?))
    }).collect();
    if let Some(active) = &parsed { saved_keys.push(key_view(s.active_key_id, active)); }
    saved_keys.sort_by_key(|key| key.id);
    SettingsView {
        has_token: parsed.is_some(),
        active_key_id: s.active_key_id,
        saved_keys,
        key_page_linked: !s.key_page_enc.is_empty(),
        token_masked: raw.as_deref().map(token::mask).unwrap_or_default(),
        service_name: parsed.as_ref().map(|t| t.service_name.clone()).unwrap_or_default(),
        servers: parsed
            .map(|t| {
                t.servers
                    .into_iter()
                    .map(|s| ServerView { name: s.name, host: s.host })
                    .collect()
            })
            .unwrap_or_default(),
        lang: s.lang.clone(),
        theme: s.theme.clone(),
        server: s.server.clone(),
        kill_switch: s.kill_switch,
        ad_block: s.ad_block,
        split_enabled: s.split_enabled,
        split_mode: s.split_mode.clone(),
        split_domains: s.split_domains.clone(),
        bypass_method: s.bypass_method.clone(),
        sni: s.sni.clone(),
        strategy: s.strategy.clone(),
        autostart: s.autostart,
        connect_on_start: s.connect_on_start,
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

#[tauri::command]
fn get_settings() -> SettingsView {
    view(&Settings::load())
}

#[derive(Deserialize)]
struct SettingsPatch {
    lang: Option<String>,
    theme: Option<String>,
    server: Option<String>,
    kill_switch: Option<bool>,
    ad_block: Option<bool>,
    split_enabled: Option<bool>,
    split_mode: Option<String>,
    split_domains: Option<String>,
    bypass_method: Option<String>,
    sni: Option<String>,
    strategy: Option<String>,
    autostart: Option<bool>,
    connect_on_start: Option<bool>,
}

#[tauri::command]
fn save_settings(app: AppHandle, patch: SettingsPatch) -> Result<SettingsView, String> {
    if let Some(v) = patch.autostart { sys::set_autostart(v)?; }
    let language_changed = patch.lang.is_some();
    let updated = Settings::update(|s| {
    if let Some(v) = patch.lang { s.lang = v; }
    if let Some(v) = patch.theme {
        if matches!(v.as_str(), "dark" | "light" | "gradient" | "pink" | "mono") { s.theme = v; }
    }
    if let Some(v) = patch.server { s.server = v; }
    if let Some(v) = patch.kill_switch { s.kill_switch = v; }
    if let Some(v) = patch.ad_block { s.ad_block = v; }
    if let Some(v) = patch.split_enabled { s.split_enabled = v; }
    if let Some(v) = patch.split_mode { s.split_mode = v; }
    if let Some(v) = patch.split_domains { s.split_domains = v; }
    if let Some(v) = patch.bypass_method { s.bypass_method = v; }
    if let Some(v) = patch.sni { s.sni = v; }
    if let Some(v) = patch.strategy { s.strategy = v; }
    if let Some(v) = patch.connect_on_start { s.connect_on_start = v; }
    if let Some(v) = patch.autostart { s.autostart = v; }
    view(s)
    }).map_err(|_| "store".to_string())?;
    if language_changed { tray::set_lang(&app, &updated.lang); }
    Ok(updated)
}

#[tauri::command]
fn set_token(app: AppHandle, token: String) -> Result<SettingsView, String> {
    let clean = token::sanitize(&token);
    let parsed = token::parse(&clean)?;
    let encrypted = Settings::protect(&clean).ok_or("store")?;
    let updated = Settings::update(|s| {
        if s.token().and_then(|raw| token::parse(&raw).ok()).is_none_or(|old| old.username != parsed.username) {
            s.key_page_enc.clear();
            s.key_page_revision = 0;
        }
        s.token_enc = encrypted;
        s.server = "auto".into();
        s.resolved.clear();
        view(s)
    }).map_err(|_| "store".to_string())?;
    tray::refresh(&app);
    Ok(updated)
}

#[tauri::command]
fn add_saved_key(access_key: String) -> Result<SettingsView, String> {
    let clean = token::sanitize(&access_key);
    token::parse(&clean)?;
    let encrypted = Settings::protect(&clean).ok_or("store")?;
    Settings::update(|s| {
        if s.saved_keys.len() >= 23 { return Err("key_limit".into()); }
        if s.token().as_deref() == Some(clean.as_str()) || s.saved_keys.iter().any(|key| {
            Settings::unprotect(&key.token_enc).as_deref() == Some(clean.as_str())
        }) { return Err("duplicate_key".into()); }
        if s.token_enc.is_empty() { s.token_enc = encrypted; } else { s.add_key(encrypted); }
        Ok(view(s))
    }).map_err(|_| "store".to_string())?
}

#[tauri::command]
fn select_saved_key(app: AppHandle, id: u64, vpn: State<Arc<Vpn>>) -> Result<SettingsView, String> {
    let updated = vpn.while_disconnected(|| {
        Settings::update(|s| {
            if !s.select_key(id) { return Err("not_found".into()); }
            Ok(view(s))
        }).map_err(|_| "store".to_string())?
    })?;
    tray::refresh(&app);
    Ok(updated)
}

#[derive(Serialize)]
struct KeyPageContext {
    key_id: u64,
    username: String,
    secret: Option<String>,
}

#[tauri::command]
fn key_page_context() -> Result<KeyPageContext, String> {
    let s = Settings::load();
    let tok = s.token().and_then(|raw| token::parse(&raw).ok()).ok_or("no_key")?;
    Ok(KeyPageContext { key_id: s.active_key_id, username: tok.username, secret: Settings::unprotect(&s.key_page_enc) })
}

#[derive(Serialize)]
struct KeyPageUpdate {
    settings: SettingsView,
    updated: bool,
}

#[tauri::command]
fn apply_page_key(app: AppHandle, key_id: u64, secret: String, access_key: String, revision: u64, link: bool) -> Result<KeyPageUpdate, String> {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
    if secret.len() != 43 || !URL_SAFE_NO_PAD.decode(&secret).is_ok_and(|bytes| bytes.len() == 32) {
        return Err("invalid_link".into());
    }
    let clean = token::sanitize(&access_key);
    let next = token::parse(&clean).map_err(|_| "invalid_data".to_string())?;
    let result = Settings::update(|s| -> Result<KeyPageUpdate, String> {
        if s.active_key_id != key_id { return Err("source_changed".into()); }
        let raw = s.token().ok_or("no_key")?;
        let current = token::parse(&raw).map_err(|_| "no_key")?;
        if current.username != next.username { return Err("account_missing".into()); }
        if !link && Settings::unprotect(&s.key_page_enc).as_deref() != Some(secret.as_str()) {
            return Err("source_changed".into());
        }
        if !link && revision < s.key_page_revision { return Err("stale".into()); }
        let new_source = if link { Some(Settings::protect(&secret).ok_or("store")?) } else { None };
        let updated = raw != clean;
        let encrypted_key = if updated { Some(Settings::protect(&clean).ok_or("store")?) } else { None };
        if let Some(new_source) = new_source { s.key_page_enc = new_source; }
        s.key_page_revision = revision;
        if let Some(encrypted_key) = encrypted_key {
            s.token_enc = encrypted_key;
            if !next.servers.iter().any(|server| server.name == s.server) { s.server = "auto".into(); }
            s.resolved.clear();
        }
        Ok(KeyPageUpdate { settings: view(s), updated })
    }).map_err(|_| "store".to_string())??;
    if result.updated { tray::refresh(&app); }
    Ok(result)
}

#[tauri::command]
fn unlink_key_page(key_id: u64) -> Result<SettingsView, String> {
    Settings::update(|s| {
        if s.active_key_id != key_id { return Err("source_changed".into()); }
        s.key_page_enc.clear();
        s.key_page_revision = 0;
        Ok(view(s))
    }).map_err(|_| "store".to_string())?
}

#[derive(Serialize)]
struct Ping {
    name: String,
    ms: Option<u32>,
}

#[tauri::command]
async fn ping_servers() -> Vec<Ping> {
    let Some(tok) = Settings::load().token().and_then(|t| token::parse(&t).ok()) else {
        return vec![];
    };
    let handles: Vec<_> = tok
        .servers
        .into_iter()
        .map(|s| {
            std::thread::spawn(move || {
                let ms = sys::resolve(&s.host, s.port).and_then(sys::tcp_ping);
                Ping { name: s.name, ms }
            })
        })
        .collect();
    tauri::async_runtime::spawn_blocking(move || {
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
fn connect(app: AppHandle, vpn: State<Arc<Vpn>>) -> Result<(), String> {
    vpn.inner().connect(&app)
}

#[tauri::command]
fn disconnect(vpn: State<Arc<Vpn>>) {
    vpn.disconnect();
}

#[tauri::command]
fn get_state(vpn: State<Arc<Vpn>>) -> VpnState {
    vpn.snapshot()
}

#[tauri::command]
fn get_stats(vpn: State<Arc<Vpn>>) -> vpn::Stats {
    vpn.stats()
}

#[tauri::command]
async fn restore_internet(app: AppHandle, vpn: State<'_, Arc<Vpn>>) -> Result<(), String> {
    let vpn = vpn.inner().clone();
    tauri::async_runtime::spawn_blocking(move || vpn.restore_internet(&app))
        .await.map_err(|_| "firewall_restore".to_string())?
}

#[tauri::command]
async fn run_diagnostics(app: AppHandle, vpn: State<'_, Arc<Vpn>>) -> Result<diagnostics::Report, String> {
    let vpn = vpn.inner().clone();
    tauri::async_runtime::spawn_blocking(move || diagnostics::check(&app, &vpn))
        .await.map_err(|_| "diagnostics".to_string())
}

#[tauri::command]
fn open_logs() {
    let _ = std::process::Command::new(if cfg!(windows) { "explorer.exe" } else { "xdg-open" })
        .arg(settings::data_dir())
        .spawn();
}

#[cfg(target_os = "linux")]
#[tauri::command]
fn open_key_bot() -> Result<(), String> {
    std::process::Command::new("xdg-open").arg("https://t.me/MyPayAmnezia_bot")
        .spawn().map(|_| ()).map_err(|_| "open".into())
}

#[cfg(windows)]
#[tauri::command]
fn open_key_bot() -> Result<(), String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

    let url: Vec<u16> = "https://t.me/MyPayAmnezia_bot\0".encode_utf16().collect();
    let result = unsafe {
        ShellExecuteW(null_mut(), null(), url.as_ptr(), null(), null(), SW_SHOWNORMAL)
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err("open".into())
    }
}

#[tauri::command]
fn remember_window_size(app: AppHandle, width: i32, height: i32) {
    #[cfg(target_os = "linux")]
    window_linux::remember(&app, width, height);
    #[cfg(not(target_os = "linux"))]
    let _ = (app, width, height);
}

#[tauri::command]
fn hide_window(app: AppHandle, width: Option<i32>, height: Option<i32>) {
    if let (Some(width), Some(height)) = (width, height) {
        remember_window_size(app.clone(), width, height);
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

pub fn quit(app: &AppHandle) {
    let vpn = app.state::<Arc<Vpn>>().inner().clone();
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    let app = app.clone();
    std::thread::spawn(move || {
        vpn.disconnect_and_wait(Duration::from_secs(12));
        // Safety net: never leave the internet blocked after exit.
        if firewall::is_engaged() && !vpn.is_active() && firewall::release().is_ok() {
            let _ = Settings::update(|s| s.kill_switch_engaged = false);
        }
        app.exit(0);
    });
}

fn main() {
    if std::env::args().any(|a| a == "--cleanup") {
        firewall::cleanup_at_logon();
        return;
    }
    let minimized = std::env::args().any(|a| a == "--minimized");

    let context = tauri::generate_context!();
    #[cfg(target_os = "linux")]
    let context = {
        let mut context = context;
        window_linux::restore_config(context.config_mut());
        context
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main(app);
        }))
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(Arc::new(Vpn::default()))
        .setup(move |app| {
            let handle = app.handle().clone();
            let mut s = Settings::load();

            // Recover from a crash while the kill switch was engaged.
            if (s.kill_switch_engaged || firewall::is_engaged()) && firewall::release().is_ok() {
                s.kill_switch_engaged = false;
                s.save();
            }
            // Keep the stored flag in sync with the real scheduled task.
            let real = sys::autostart_enabled();
            if real != s.autostart {
                s.autostart = real;
                s.save();
            }

            tray::create(&handle, &s.lang)?;
            {
                let vpn = handle.state::<Arc<Vpn>>();
                let mut st = vpn.state.lock().unwrap();
                st.status = "off".into();
            }

            if let Some(w) = app.get_webview_window("main") {
                #[cfg(target_os = "linux")]
                window_linux::setup(&handle, &w.gtk_window()?);
                if !minimized {
                    let _ = w.show();
                }
            }
            if s.connect_on_start && s.token().is_some() && !firewall::is_engaged() {
                let vpn = handle.state::<Arc<Vpn>>().inner().clone();
                let _ = vpn.connect(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // The close button hides the window to the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            set_token,
            add_saved_key,
            select_saved_key,
            key_page_context,
            apply_page_key,
            unlink_key_page,
            ping_servers,
            connect,
            disconnect,
            get_state,
            get_stats,
            run_diagnostics,
            restore_internet,
            open_logs,
            open_key_bot,
            remember_window_size,
            hide_window
        ])
        .run(context)
        .expect("error while running PusyaVPN");
}
