use gtk::{gdk, glib, prelude::*, ApplicationWindow};
use serde::{Deserialize, Serialize};
use std::{cell::Cell, fs, path::Path, rc::Rc, time::Duration};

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

    fn restore(path: &Path, area: Size) -> Self {
        let saved = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .filter(|s| s.valid())
            .unwrap_or(DEFAULT);
        Self {
            width: saved.width.min(area.width.max(MIN.width)),
            height: saved.height.min(area.height.max(MIN.height)),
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
    let area = monitor
        .map(|m| m.workarea())
        .map(|r| Size {
            width: r.width(),
            height: r.height(),
        })
        .unwrap_or(DEFAULT);
    let initial = Size::restore(&path, area);
    let size = Rc::new(Cell::new(initial));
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

    let pending = Rc::new(Cell::new(None::<glib::SourceId>));
    let timer = pending.clone();
    let current = size.clone();
    let file = path.clone();
    window.connect_configure_event(move |w, event| {
        let (width, height) = event.size();
        let next = Size {
            width: width as i32,
            height: height as i32,
        };
        let blocked = gdk::WindowState::MAXIMIZED
            | gdk::WindowState::FULLSCREEN
            | gdk::WindowState::TILED
            | gdk::WindowState::ICONIFIED;
        if !w.is_mapped()
            || !next.valid()
            || next == current.get()
            || w.window()
                .is_none_or(|native| native.state().intersects(blocked))
        {
            return false;
        }
        current.set(next);
        if let Some(id) = timer.take() {
            id.remove();
        }
        let clear = timer.clone();
        let path = file.clone();
        timer.set(Some(glib::timeout_add_local_once(
            Duration::from_millis(350),
            move || {
                clear.take();
                if let Err(e) = next.save(&path) {
                    eprintln!("Saving window size: {e}");
                }
            },
        )));
        false
    });
    window.connect_hide(move |w| {
        if let Some(id) = pending.take() {
            id.remove();
            if let Err(e) = size.get().save(&path) {
                eprintln!("Saving window size: {e}");
            }
        }
        prepare(w, size.get(), hyprland);
    });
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
        assert_eq!(Size::restore(&path, monitor), DEFAULT);
        let saved = Size {
            width: 355,
            height: 640,
        };
        saved.save(&path).unwrap();
        assert_eq!(Size::restore(&path, monitor), saved);
        let smaller = Size {
            width: 310,
            height: 510,
        };
        assert_eq!(Size::restore(&path, smaller), smaller);
        assert_eq!(Size::restore(&path, monitor), saved);
        fs::write(&path, r#"{"width":0,"height":-1}"#).unwrap();
        assert_eq!(Size::restore(&path, monitor), DEFAULT);
        fs::write(&path, "{").unwrap();
        assert_eq!(Size::restore(&path, monitor), DEFAULT);
        fs::remove_dir_all(dir).unwrap();
    }
}
