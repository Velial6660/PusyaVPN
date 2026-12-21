use gtk::{gdk, glib, prelude::*, ApplicationWindow};
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct Size {
    width: i32,
    height: i32,
}

const MIN: Size = Size {
    width: 250,
    height: 360,
};
const DEFAULT: Size = Size {
    width: 270,
    height: 480,
};

impl Size {
    fn valid(self) -> bool {
        (MIN.width..=16384).contains(&self.width) && (MIN.height..=16384).contains(&self.height)
    }

    fn restore(path: &Path, area: Option<Size>) -> Self {
        let saved = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .filter(|s| s.valid())
            .unwrap_or(DEFAULT);
        let Some(area) = area.filter(|s| s.valid()) else {
            return saved;
        };
        Self {
            width: saved.width.min(area.width),
            height: saved.height.min(area.height),
        }
    }

    fn save(self, path: &Path) -> std::io::Result<()> {
        let temp = path.with_extension("tmp");
        fs::write(&temp, serde_json::to_vec(&self)?)?;
        fs::rename(temp, path)
    }
}

fn constrain(window: &ApplicationWindow, fixed: Option<Size>) {
    let size = fixed.unwrap_or(MIN);
    let mut hints = gdk::WindowHints::MIN_SIZE;
    if fixed.is_some() {
        hints |= gdk::WindowHints::MAX_SIZE;
    }
    let geometry = gdk::Geometry::new(
        size.width,
        size.height,
        size.width,
        size.height,
        0,
        0,
        0,
        0,
        0.0,
        0.0,
        gdk::Gravity::Center,
    );
    window.set_geometry_hints(None::<&gtk::Widget>, Some(&geometry), hints);
}

fn prepare(window: &ApplicationWindow, size: Size, hyprland: bool) {
    if hyprland {
        constrain(window, Some(size));
    }
    window.set_default_size(size.width, size.height);
    window.resize(size.width, size.height);
}

pub fn restore_config(config: &mut tauri::Config) {
    if let Some(window) = config.app.windows.iter_mut().find(|w| w.label == "main") {
        let size = Size::restore(&crate::settings::data_dir().join("window.json"), None);
        window.width = size.width.into();
        window.height = size.height.into();
    }
}

pub fn setup(app: &AppHandle, window: &ApplicationWindow) {
    let path = crate::settings::data_dir().join("window.json");
    let display = window.display();
    let monitor = window
        .window()
        .and_then(|w| display.monitor_at_window(&w))
        .or_else(|| display.primary_monitor())
        .or_else(|| display.monitor(0));
    let area = monitor.map(|m| m.workarea()).map(|r| Size {
        width: r.width(),
        height: r.height(),
    });
    let initial = Size::restore(&path, area);
    let state = Arc::new(Mutex::new(WindowSize::new(path, initial)));
    app.manage(state.clone());
    let hyprland = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some();
    window.set_position(gtk::WindowPosition::Center);
    prepare(window, initial, hyprland);

    if hyprland {
        // Keep equal size hints through the first frame so Hyprland maps a floating window.
        window.connect_map(|w| {
            let first = Cell::new(true);
            w.add_tick_callback(move |w, _| {
                if first.replace(false) {
                    return glib::ControlFlow::Continue;
                }
                constrain(w, None);
                glib::ControlFlow::Break
            });
        });
    }

    window.connect_hide(move |w| {
        let size = state.lock().unwrap().flush();
        prepare(w, size, hyprland);
    });
}

pub fn remember(app: &AppHandle, width: i32, height: i32) {
    if let Some(state) = app.try_state::<Arc<Mutex<WindowSize>>>() {
        WindowSize::changed(state.inner(), Size { width, height });
    }
}

struct WindowSize {
    path: PathBuf,
    size: Size,
    pending: Option<glib::SourceId>,
}

impl WindowSize {
    fn new(path: PathBuf, size: Size) -> Self {
        Self {
            path,
            size,
            pending: None,
        }
    }

    fn changed(state: &Arc<Mutex<Self>>, next: Size) {
        let mut current = state.lock().unwrap();
        if !next.valid() || next == current.size {
            return;
        }
        current.size = next;
        if current.pending.is_none() {
            let state = state.clone();
            current.pending = Some(glib::timeout_add_once(
                Duration::from_millis(250),
                move || {
                    let mut current = state.lock().unwrap();
                    current.pending.take();
                    current.save();
                },
            ));
        }
    }

    fn save(&self) {
        if let Err(e) = self.size.save(&self.path) {
            eprintln!("Saving window size: {e}");
        }
    }

    fn flush(&mut self) -> Size {
        if let Some(id) = self.pending.take() {
            id.remove();
            self.save();
        }
        self.size
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_normal_size_and_limits_it_to_the_work_area() {
        let dir = std::env::temp_dir().join(format!("pusyavpn-window-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("window.json");
        let monitor = Size {
            width: 1920,
            height: 1040,
        };
        assert_eq!(Size::restore(&path, Some(monitor)), DEFAULT);
        let saved = Size {
            width: 355,
            height: 640,
        };
        saved.save(&path).unwrap();
        assert_eq!(Size::restore(&path, Some(monitor)), saved);
        let smaller = Size {
            width: 310,
            height: 510,
        };
        assert_eq!(Size::restore(&path, Some(smaller)), smaller);
        assert_eq!(Size::restore(&path, Some(monitor)), saved);
        fs::write(&path, r#"{"width":0,"height":-1}"#).unwrap();
        assert_eq!(Size::restore(&path, Some(monitor)), DEFAULT);
        fs::write(&path, "{").unwrap();
        assert_eq!(Size::restore(&path, Some(monitor)), DEFAULT);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hiding_flushes_the_latest_size_and_cancels_stale_writes() {
        let dir = std::env::temp_dir().join(format!("pusyavpn-hide-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("window.json");
        let state = Arc::new(Mutex::new(WindowSize::new(path.clone(), DEFAULT)));
        let first = Size {
            width: 290,
            height: 520,
        };
        WindowSize::changed(&state, first);
        let context = glib::MainContext::default();
        let start = std::time::Instant::now();
        while !path.exists() && start.elapsed() < Duration::from_secs(2) {
            context.iteration(false);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(Size::restore(&path, None), first);
        let last = Size {
            width: 350,
            height: 610,
        };
        WindowSize::changed(
            &state,
            Size {
                width: 300,
                height: 540,
            },
        );
        WindowSize::changed(&state, last);
        WindowSize::changed(
            &state,
            Size {
                width: 0,
                height: 0,
            },
        );
        let mut saved = state.lock().unwrap();
        assert_eq!(saved.flush(), last);
        assert!(saved.pending.is_none());
        assert_eq!(saved.flush(), last);
        assert_eq!(Size::restore(&path, None), last);
        fs::remove_dir_all(dir).unwrap();
    }
}
