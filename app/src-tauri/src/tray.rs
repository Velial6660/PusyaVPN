//! System tray icon with a small menu.

use crate::vpn::{Vpn, VpnState};
use std::sync::{Arc, Mutex};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

const ICON_ON: &[u8] = include_bytes!("../icons/tray-on.png");
const ICON_OFF: &[u8] = include_bytes!("../icons/tray-off.png");

pub struct TrayItems {
    lang: Mutex<String>,
}

fn texts(lang: &str) -> [&'static str; 8] {
    // show, connect, disconnect, quit, tooltip on, tooltip off, cancel, auto
    if lang == "en" {
        ["Open PusyaVPN", "Connect", "Disconnect", "Quit", "PusyaVPN — connected", "PusyaVPN — not connected", "Cancel connection", "Select server automatically"]
    } else {
        ["Открыть PusyaVPN", "Подключиться", "Отключиться", "Выход", "PusyaVPN — подключено", "PusyaVPN — не подключено", "Отменить подключение", "Автовыбор сервера"]
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(target_os = "linux")]
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            let app = app.clone();
            if w.run_on_main_thread(move || crate::window_linux::present(&app)).is_ok() {
                return;
            }
        }
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn menu(app: &AppHandle, lang: &str, status: &str) -> tauri::Result<Menu<Wry>> {
    let t = texts(lang);
    let show = MenuItem::with_id(app, "show", t[0], true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", t[3], true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    if status == "off" {
        let settings = crate::settings::Settings::load();
        if let Some(token) = settings.token().and_then(|raw| crate::token::parse(&raw).ok()) {
            let connect = Submenu::with_id(app, "connect", t[1], true)?;
            let id = settings.active_key_id;
            let auto = MenuItem::with_id(app, format!("connect:{id}:auto"), t[7], true, None::<&str>)?;
            connect.append(&auto)?;
            for server in token.servers {
                let item = MenuItem::with_id(app, format!("connect:{id}:server:{}", server.name),
                    server.name.replace('&', "&&"), true, None::<&str>)?;
                connect.append(&item)?;
            }
            return Menu::with_items(app, &[&connect, &show, &sep, &quit]);
        }
    }
    let (id, label) = match status {
        "off" => ("show_for_key", t[1]),
        "on" => ("disconnect", t[2]),
        _ => ("disconnect", t[6]),
    };
    let action = MenuItem::with_id(app, id, label, true, None::<&str>)?;
    Menu::with_items(app, &[&action, &show, &sep, &quit])
}

pub fn create(app: &AppHandle, lang: &str) -> tauri::Result<()> {
    TrayIconBuilder::with_id("main")
        .icon(Image::from_bytes(ICON_OFF)?)
        .tooltip(texts(lang)[5])
        .menu(&menu(app, lang, "off")?)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" | "show_for_key" => show_main(app),
            "disconnect" => app.state::<Arc<Vpn>>().disconnect(),
            "quit" => crate::quit(app),
            id => {
                if let Some((key, choice)) = id.strip_prefix("connect:").and_then(|v| v.split_once(':')) {
                    let Ok(key) = key.parse() else { return; };
                    let Some(server) = (if choice == "auto" { Some("auto") } else { choice.strip_prefix("server:") }) else { return; };
                    let vpn = app.state::<Arc<Vpn>>();
                    if vpn.connect_to(app, Some((key, server))).is_err() {
                    show_main(app);
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } = event {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;

    app.manage(TrayItems { lang: Mutex::new(lang.to_string()) });
    Ok(())
}

pub fn update(app: &AppHandle, st: &VpnState) {
    let Some(items) = app.try_state::<TrayItems>() else { return };
    let lang = items.lang.lock().unwrap().clone();
    let t = texts(&lang);
    if let Some(tray) = app.tray_by_id("main") {
        if let Ok(menu) = menu(app, &lang, &st.status) {
            let _ = tray.set_menu(Some(menu));
        }
        let on = st.status == "on";
        if let Ok(img) = Image::from_bytes(if on { ICON_ON } else { ICON_OFF }) {
            let _ = tray.set_icon(Some(img));
        }
        let _ = tray.set_tooltip(Some(if on { t[4] } else { t[5] }));
    }
}

pub fn set_lang(app: &AppHandle, lang: &str) {
    let Some(items) = app.try_state::<TrayItems>() else { return };
    *items.lang.lock().unwrap() = lang.to_string();
    refresh(app);
}

pub fn refresh(app: &AppHandle) {
    let st = app.state::<Arc<Vpn>>().snapshot();
    update(app, &st);
}
