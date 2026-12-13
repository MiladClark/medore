//! Windows: the main window (library, and the video host while playing) and
//! the player controls — a transparent window owned by the main window and
//! kept exactly over its client area. WebView2 cannot show a native video
//! window *underneath* itself in the same window, so the controls live in
//! their own window, like most players that embed libmpv.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use serde_json::json;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::win;

struct Saved {
    pos: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    maximized: bool,
}

#[derive(Clone, Copy)]
struct PipDrag {
    start_cursor: (i32, i32),
    start_win: (i32, i32, i32, i32),
}

pub struct Ui {
    app: AppHandle,
    pub main_hwnd: isize,
    pub host: isize,
    overlay_hwnd: isize,
    player: Arc<AtomicBool>,
    pip: Mutex<Option<Saved>>,
    pip_drag: Mutex<Option<PipDrag>>,
    on_top: AtomicBool,
}

impl Ui {
    pub fn create(app: &AppHandle) -> Result<Ui, String> {
        let main = app.get_webview_window("main").ok_or("no main window")?;
        let main_hwnd = main.hwnd().map_err(|e| e.to_string())?.0 as isize;
        win::set_caption_colors(main_hwnd, 0x00080808, 0x00FFFFFF);
        win::clip_child_siblings(main_hwnd);
        let host = win::create_video_host(main_hwnd)?;
        win::fit_video_host(host, main_hwnd, false);
        let overlay = WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("index.html#overlay".into()))
            .title("MEDORE")
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .visible(false)
            .parent(&main)
            .map_err(|e| e.to_string())?
            .build()
            .map_err(|e| e.to_string())?;
        let overlay_hwnd = overlay.hwnd().map_err(|e| e.to_string())?.0 as isize;
        let player = Arc::new(AtomicBool::new(false));
        win::install_main_subclass(main_hwnd, host, overlay_hwnd, player.clone());
        Ok(Ui {
            app: app.clone(),
            main_hwnd,
            host,
            overlay_hwnd,
            player,
            pip: Mutex::new(None),
            pip_drag: Mutex::new(None),
            on_top: AtomicBool::new(false),
        })
    }

    fn main(&self) -> Option<WebviewWindow> {
        self.app.get_webview_window("main")
    }
    fn overlay(&self) -> Option<WebviewWindow> {
        self.app.get_webview_window("overlay")
    }

    pub fn in_player(&self) -> bool {
        self.player.load(Ordering::Acquire)
    }

    /// Keep the video host and the controls exactly over the client area.
    pub fn sync(&self) {
        if win::is_minimized(self.main_hwnd) {
            return;
        }
        let on = self.in_player();
        win::fit_video_host(self.host, self.main_hwnd, on);
        win::sync_overlay(self.main_hwnd, self.overlay_hwnd);
    }

    /// Keep the controls window over the main window during pure moves
    /// without re-sizing or touching the child video host.
    pub fn sync_overlay_only(&self) {
        if win::is_minimized(self.main_hwnd) {
            return;
        }
        if self.in_player() {
            win::sync_overlay(self.main_hwnd, self.overlay_hwnd);
        }
    }

    pub fn focus_active(&self) {
        if self.in_player() {
            if let Some(o) = self.overlay() {
                let _ = o.set_focus();
                return;
            }
        }
        if let Some(m) = self.main() {
            let _ = m.set_focus();
        }
    }

    pub fn set_player(&self, on: bool) {
        let was = self.player.swap(on, Ordering::AcqRel);
        if was == on {
            if on {
                self.sync();
                if self.on_top.load(Ordering::Acquire) || self.pip() {
                    win::ensure_topmost(self.main_hwnd, self.overlay_hwnd);
                }
                if let Some(o) = self.overlay() {
                    let _ = o.set_focus();
                }
            }
            return;
        }
        if on {
            let _ = self.app.emit("ui://mode", json!({ "player": true }));
            win::clip_child_siblings(self.main_hwnd);
            win::fit_video_host(self.host, self.main_hwnd, true);
            win::show_video_host(self.host, true);
            win::paint_now(self.host);
            win::sync_overlay(self.main_hwnd, self.overlay_hwnd);
            if let Some(o) = self.overlay() {
                let _ = o.show();
                let top = self.on_top.load(Ordering::Acquire) || self.pip();
                if top {
                    let _ = o.set_always_on_top(true);
                    win::ensure_topmost(self.main_hwnd, self.overlay_hwnd);
                }
                let _ = o.set_focus();
            }
        } else {
            if self.pip.lock().is_some() {
                self.set_pip(false);
            }
            if let Some(m) = self.main() {
                if m.is_fullscreen().unwrap_or(false) {
                    let _ = m.set_fullscreen(false);
                }
            }
            if let Some(o) = self.overlay() {
                let _ = o.hide();
            }
            let _ = self.app.emit("ui://mode", json!({ "player": false }));
            win::show_video_host(self.host, false);
            win::fit_video_host(self.host, self.main_hwnd, false);
            if let Some(m) = self.main() {
                let _ = m.set_focus();
            }
        }
    }

    pub fn fullscreen(&self) -> bool {
        self.main().and_then(|m| m.is_fullscreen().ok()).unwrap_or(false)
    }

    pub fn set_fullscreen(&self, on: bool) {
        if on && self.pip.lock().is_some() {
            self.set_pip(false);
        }
        if let Some(m) = self.main() {
            let _ = m.set_fullscreen(on);
        }
        self.sync();
        let _ = self.app.emit("ui://fullscreen", on);
    }

    pub fn set_on_top(&self, on: bool) {
        self.on_top.store(on, Ordering::Release);
        let effective = on || self.pip();
        if let Some(m) = self.main() {
            let _ = m.set_always_on_top(effective);
        }
        if let Some(o) = self.overlay() {
            let _ = o.set_always_on_top(effective);
        }
        if effective {
            win::ensure_topmost(self.main_hwnd, self.overlay_hwnd);
        }
        let _ = self.app.emit("ui://ontop", on);
    }

    pub fn pip(&self) -> bool {
        self.pip.lock().is_some()
    }

    pub fn pip_drag(&self, action: &str) {
        if !self.pip() {
            self.pip_drag.lock().take();
            return;
        }
        match action {
            "start" => {
                if let (Some(cur), Some(win_rc)) = (win::cursor_pos(), win::window_rect(self.main_hwnd)) {
                    *self.pip_drag.lock() = Some(PipDrag { start_cursor: cur, start_win: win_rc });
                }
            }
            "move" => {
                let drag = *self.pip_drag.lock();
                if let (Some(d), Some((cx, cy))) = (drag, win::cursor_pos()) {
                    let nx = d.start_win.0 + (cx - d.start_cursor.0);
                    let ny = d.start_win.1 + (cy - d.start_cursor.1);
                    win::move_pip_topmost(self.main_hwnd, self.overlay_hwnd, nx, ny, d.start_win.2, d.start_win.3, cx, cy);
                }
            }
            _ => {
                self.pip_drag.lock().take();
            }
        }
    }

    /// Picture in picture: a small borderless window, always on top, in the
    /// bottom-right corner of the current screen.
    pub fn set_pip(&self, on: bool) {
        let Some(m) = self.main() else { return };
        let mut g = self.pip.lock();
        if on == g.is_some() {
            return;
        }
        if on {
            if m.is_fullscreen().unwrap_or(false) {
                let _ = m.set_fullscreen(false);
            }
            let maximized = m.is_maximized().unwrap_or(false);
            if maximized {
                let _ = m.unmaximize();
            }
            let saved = Saved {
                pos: m.outer_position().unwrap_or_default(),
                size: m.inner_size().unwrap_or(PhysicalSize::new(1280, 780)),
                maximized,
            };
            *g = Some(saved);
            drop(g);
            let scale = m.scale_factor().unwrap_or(1.0);
            let (w, h) = (480.0, 270.0);
            let _ = m.set_min_size(Some(Size::Logical(LogicalSize::new(240.0, 135.0))));
            let _ = m.set_decorations(false);
            let _ = m.set_size(Size::Logical(LogicalSize::new(w, h)));
            if let Ok(Some(mon)) = m.current_monitor() {
                let wa = mon.work_area();
                let x = wa.position.x + wa.size.width as i32 - (w * scale) as i32 - (24.0 * scale) as i32;
                let y = wa.position.y + wa.size.height as i32 - (h * scale) as i32 - (24.0 * scale) as i32;
                let _ = m.set_position(Position::Physical(PhysicalPosition::new(x, y)));
            }
            let _ = m.set_always_on_top(true);
            if let Some(o) = self.overlay() {
                let _ = o.set_always_on_top(true);
            }
            win::set_pip_corners(self.main_hwnd, true);
            win::ensure_topmost(self.main_hwnd, self.overlay_hwnd);
        } else {
            self.pip_drag.lock().take();
            win::set_pip_corners(self.main_hwnd, false);
            let saved = g.take();
            drop(g);
            let _ = m.set_decorations(true);
            let _ = m.set_min_size(Some(Size::Logical(LogicalSize::new(720.0, 460.0))));
            let top = self.on_top.load(Ordering::Acquire);
            let _ = m.set_always_on_top(top);
            if let Some(o) = self.overlay() {
                let _ = o.set_always_on_top(top);
            }
            if let Some(s) = saved {
                let _ = m.set_size(Size::Physical(s.size));
                let _ = m.set_position(Position::Physical(s.pos));
                if s.maximized {
                    let _ = m.maximize();
                }
            }
        }
        self.sync();
        let _ = self.app.emit("ui://pip", on);
    }
}
