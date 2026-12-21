use gtk::{gdk, glib, prelude::*, ApplicationWindow};
use serde::{Deserialize, Serialize};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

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
        self.width >= MIN.width && self.height >= MIN.height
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

pub fn setup(window: &ApplicationWindow) {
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
    let state = Rc::new(WindowSize::new(path, initial));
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

    let resizing = state.clone();
    window.connect_size_allocate(move |w, allocation| {
        if w.is_mapped() {
            resizing.changed(allocation.width(), allocation.height(), window_state(w));
        }
    });
    window.connect_hide(move |w| {
        let size = state.hide(w.allocated_width(), w.allocated_height(), window_state(w));
        prepare(w, size, hyprland);
    });
}

fn window_state(window: &ApplicationWindow) -> gdk::WindowState {
    window
        .window()
        .map(|w| w.state())
        .unwrap_or_else(gdk::WindowState::empty)
}

struct WindowSize {
    path: PathBuf,
    size: Cell<Size>,
    pending: Cell<Option<glib::SourceId>>,
}

impl WindowSize {
    fn new(path: PathBuf, initial: Size) -> Self {
        Self {
            path,
            size: Cell::new(initial),
            pending: Cell::new(None),
        }
    }

    fn update(&self, width: i32, height: i32, flags: gdk::WindowState) -> bool {
        let next = Size { width, height };
        let blocked = gdk::WindowState::MAXIMIZED
            | gdk::WindowState::FULLSCREEN
            | gdk::WindowState::ICONIFIED;
        if !next.valid() || flags.intersects(blocked) || next == self.size.get() {
            return false;
        }
        self.size.set(next);
        true
    }

    fn cancel(&self) {
        if let Some(id) = self.pending.take() {
            id.remove();
        }
    }

    fn save(&self) {
        if let Err(e) = self.size.get().save(&self.path) {
            eprintln!("Saving window size: {e}");
        }
    }

    fn changed(self: &Rc<Self>, width: i32, height: i32, flags: gdk::WindowState) {
        if !self.update(width, height, flags) {
            return;
        }
        self.cancel();
        let state = self.clone();
        self.pending.set(Some(glib::timeout_add_local_once(
            Duration::from_millis(350),
            move || {
                state.pending.take();
                state.save();
            },
        )));
    }

    fn hide(&self, width: i32, height: i32, flags: gdk::WindowState) -> Size {
        self.cancel();
        self.update(width, height, flags);
        self.save();
        self.size.get()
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
        let state = Rc::new(WindowSize::new(path.clone(), DEFAULT));
        let flags = gdk::WindowState::TILED;
        state.changed(290, 520, flags);
        let context = glib::MainContext::default();
        let start = std::time::Instant::now();
        while !path.exists() && start.elapsed() < Duration::from_secs(2) {
            context.iteration(false);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            Size::restore(&path, None),
            Size {
                width: 290,
                height: 520
            }
        );
        state.changed(300, 540, flags);
        state.changed(330, 580, flags);
        let last = Size {
            width: 350,
            height: 610,
        };
        assert_eq!(state.hide(350, 610, flags), last);
        assert!(state.pending.take().is_none());
        assert_eq!(Size::restore(&path, None), last);
        assert_eq!(state.hide(1, 1, gdk::WindowState::empty()), last);
        assert_eq!(state.hide(1920, 1080, gdk::WindowState::FULLSCREEN), last);
        let reopened = WindowSize::new(path.clone(), Size::restore(&path, None));
        assert_eq!(reopened.size.get(), last);
        reopened.hide(400, 660, gdk::WindowState::empty());
        assert_eq!(
            Size::restore(&path, None),
            Size {
                width: 400,
                height: 660
            }
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
