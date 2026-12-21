use gtk::{gdk, glib, prelude::*, ApplicationWindow};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, OnceCell},
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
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
        let mapped = state.clone();
        window.connect_map(move |w| {
            let state = mapped.clone();
            let generation = state.lock().unwrap().generation;
            let frame = Cell::new(0);
            let placement = OnceCell::new();
            let start = Instant::now();
            w.add_tick_callback(move |w, _| {
                if state.lock().unwrap().generation != generation {
                    return glib::ControlFlow::Break;
                }
                frame.set(frame.get() + 1);
                if frame.get() == 1 {
                    return glib::ControlFlow::Continue;
                }
                if frame.get() == 2 {
                    w.set_resizable(true);
                    constrain(w, None);
                    let size = state.lock().unwrap().size;
                    if generation != 0 {
                        let _ = placement.set(restore_floating(size));
                        w.resize(size.width, size.height);
                    }
                    return glib::ControlFlow::Continue;
                }
                if let Some(task) = placement.get() {
                    let size = state.lock().unwrap().size;
                    let settled = task.is_finished() && w.size() == (size.width, size.height);
                    if !settled && start.elapsed() < Duration::from_millis(500) {
                        return glib::ControlFlow::Continue;
                    }
                }
                state.lock().unwrap().restoring = false;
                glib::ControlFlow::Break
            });
        });
    }

    window.connect_hide(move |_| {
        state.lock().unwrap().hidden(hyprland);
    });
}

pub fn present(app: &AppHandle) {
    let Some(webview) = app.get_webview_window("main") else {
        return;
    };
    let Ok(window) = webview.gtk_window() else {
        let _ = webview.show();
        return;
    };
    if !window.is_visible() {
        let state = app.state::<Arc<Mutex<WindowSize>>>();
        let size = state.lock().unwrap().size;
        window.set_resizable(false);
        prepare(&window, size, true);
        window.show_all();
    }
    window.present();
}

fn placement_script(pid: u32, size: Size) -> String {
    let Size { width, height } = size;
    format!(
        r#"
local w = hl.get_active_window()
if w and w.pid == {pid} and w.title == "PusyaVPN" and w.mapped and not w.floating then
    hl.dispatch(hl.dsp.window.float({{ action = "toggle" }}))
    hl.dispatch(hl.dsp.window.resize({{ x = {width}, y = {height}, exact = true }}))
    hl.dispatch(hl.dsp.window.center())
end"#
    )
}

fn restore_floating(size: Size) -> std::thread::JoinHandle<()> {
    let script = placement_script(std::process::id(), size);
    std::thread::spawn(move || {
        if let Err(e) = Command::new("hyprctl").args(["eval", &script]).output() {
            eprintln!("Restoring PusyaVPN window: {e}");
        }
    })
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
    generation: u64,
    restoring: bool,
}

impl WindowSize {
    fn new(path: PathBuf, size: Size) -> Self {
        Self {
            path,
            size,
            pending: None,
            generation: 0,
            restoring: false,
        }
    }

    fn changed(state: &Arc<Mutex<Self>>, next: Size) {
        let mut current = state.lock().unwrap();
        if current.restoring || !next.valid() || next == current.size {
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

    fn hidden(&mut self, hyprland: bool) {
        self.flush();
        self.generation += 1;
        self.restoring = hyprland;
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
    fn remapping_does_not_store_the_tile_dimensions() {
        let state = Arc::new(Mutex::new(WindowSize::new(PathBuf::new(), DEFAULT)));
        let tile = Size {
            width: 920,
            height: 479,
        };
        for generation in 1..=3 {
            state.lock().unwrap().hidden(true);
            WindowSize::changed(&state, tile);
            let mut s = state.lock().unwrap();
            assert_eq!(s.generation, generation);
            assert_eq!(s.size, DEFAULT);
            assert!(s.pending.is_none());
            s.restoring = false;
        }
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
