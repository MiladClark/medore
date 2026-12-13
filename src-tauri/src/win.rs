//! Win32 pieces: the native window libmpv draws video into, placed above the
//! main web view while playing (and underneath when browsing the library),
//! synchronous overlay positioning during moves/resizes, and title-bar colours.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};

use windows::core::{w, BOOL, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE};
use windows::Win32::Graphics::Gdi::{ClientToScreen, GetStockObject, RedrawWindow, BLACK_BRUSH, HBRUSH, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, EnumChildWindows, GetClientRect, GetParent, GetWindowLongPtrW, GetWindowRect, IsIconic,
    IsWindowVisible, RegisterClassW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_STYLE, HWND_BOTTOM, HWND_TOP,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNA, WINDOWPOS, WINDOW_EX_STYLE, WM_NCDESTROY,
    WM_WINDOWPOSCHANGED, WNDCLASSW, WNDCLASS_STYLES, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
};

const CLASS: PCWSTR = w!("MedoreVideoHost");
static REGISTER: Once = Once::new();

unsafe extern "system" fn host_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, msg, w, l)
}

pub fn hwnd_from(raw: isize) -> HWND {
    HWND(raw as *mut _)
}

pub fn is_minimized(hwnd: isize) -> bool {
    if hwnd == 0 {
        return true;
    }
    unsafe { IsIconic(hwnd_from(hwnd)).as_bool() }
}

unsafe extern "system" fn add_clip_sibling(child: HWND, lparam: LPARAM) -> BOOL {
    let parent = HWND(lparam.0 as *mut _);
    if GetParent(child).ok() == Some(parent) {
        let style = GetWindowLongPtrW(child, GWL_STYLE);
        if (style & WS_CLIPSIBLINGS.0 as isize) == 0 {
            SetWindowLongPtrW(child, GWL_STYLE, style | WS_CLIPSIBLINGS.0 as isize);
        }
    }
    BOOL(1)
}

/// Ensure every direct child of `parent` (such as WebView2's host window)
/// clips sibling child windows so the library view never paints over video.
pub fn clip_child_siblings(parent: isize) {
    if parent == 0 {
        return;
    }
    unsafe {
        let _ = EnumChildWindows(Some(hwnd_from(parent)), Some(add_clip_sibling), LPARAM(parent));
    }
}

/// Create the black child window libmpv renders into, initially at the bottom
/// of the main window's z-order so the library web view stays on top.
pub fn create_video_host(parent: isize) -> Result<isize, String> {
    unsafe {
        let inst = GetModuleHandleW(None).map_err(|e| e.to_string())?;
        REGISTER.call_once(|| {
            let wc = WNDCLASSW {
                style: WNDCLASS_STYLES(0),
                lpfnWndProc: Some(host_proc),
                hInstance: inst.into(),
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassW(&wc);
        });
        let parent_h = hwnd_from(parent);
        let mut rc = RECT::default();
        let _ = GetClientRect(parent_h, &mut rc);
        let h = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS,
            w!(""),
            WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
            0,
            0,
            rc.right - rc.left,
            rc.bottom - rc.top,
            Some(parent_h),
            None,
            Some(inst.into()),
            None,
        )
        .map_err(|e| e.to_string())?;
        let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        clip_child_siblings(parent);
        Ok(h.0 as isize)
    }
}

/// Size the video host to the parent's client area and place it directly at
/// the right z-order (`HWND_TOP` in player mode, `HWND_BOTTOM` otherwise)
/// without flipping z-order between bottom and top.
pub fn fit_video_host(host: isize, parent: isize, on_top: bool) {
    if host == 0 || parent == 0 || is_minimized(parent) {
        return;
    }
    unsafe {
        let mut rc = RECT::default();
        if GetClientRect(hwnd_from(parent), &mut rc).is_err() {
            return;
        }
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        if cw <= 0 || ch <= 0 {
            return;
        }
        let mut hrc = RECT::default();
        let same_size = GetWindowRect(hwnd_from(host), &mut hrc).is_ok() && (hrc.right - hrc.left) == cw && (hrc.bottom - hrc.top) == ch;
        let z = if on_top { HWND_TOP } else { HWND_BOTTOM };
        let flags = if same_size { SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE } else { SWP_NOACTIVATE };
        let _ = SetWindowPos(hwnd_from(host), Some(z), 0, 0, cw, ch, flags);
    }
}

pub fn show_video_host(host: isize, show: bool) {
    if host == 0 {
        return;
    }
    unsafe {
        let _ = ShowWindow(hwnd_from(host), if show { SW_SHOWNA } else { SW_HIDE });
    }
}

/// Synchronously paint the black host background so no library UI shows
/// through before libmpv presents its first frame.
pub fn paint_now(host: isize) {
    if host == 0 {
        return;
    }
    unsafe {
        let _ = RedrawWindow(Some(hwnd_from(host)), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW);
    }
}

/// Position (and if needed, resize) the transparent overlay window in a single
/// Win32 `SetWindowPos` call so moving the main window never stalls or desyncs.
pub fn sync_overlay(main: isize, overlay: isize) {
    if main == 0 || overlay == 0 || is_minimized(main) {
        return;
    }
    unsafe {
        let m = hwnd_from(main);
        let o = hwnd_from(overlay);
        let mut rc = RECT::default();
        if GetClientRect(m, &mut rc).is_err() {
            return;
        }
        let cw = rc.right - rc.left;
        let ch = rc.bottom - rc.top;
        if cw <= 0 || ch <= 0 {
            return;
        }
        let mut tl = POINT { x: rc.left, y: rc.top };
        if !ClientToScreen(m, &mut tl).as_bool() {
            return;
        }
        let mut orc = RECT::default();
        let mut flags = SWP_NOACTIVATE | SWP_NOZORDER;
        if GetWindowRect(o, &mut orc).is_ok() {
            let ow = orc.right - orc.left;
            let oh = orc.bottom - orc.top;
            if orc.left == tl.x && orc.top == tl.y && ow == cw && oh == ch {
                return;
            }
            if ow == cw && oh == ch {
                flags |= SWP_NOSIZE;
            }
        }
        let _ = SetWindowPos(o, None, tl.x, tl.y, cw, ch, flags);
    }
}

struct SubclassState {
    host: isize,
    overlay: isize,
    in_player: Arc<AtomicBool>,
}

unsafe extern "system" fn main_subclass(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, data: usize) -> LRESULT {
    const WM_SYSCOMMAND: u32 = 0x0112;
    const SC_KEYMENU: usize = 0xF100;
    // A lone Alt press would put the title bar into "menu mode", during which
    // the web views stop updating. Alt+Space (lParam = ' ') still opens the
    // window menu; Alt+F4 is not SC_KEYMENU.
    if msg == WM_SYSCOMMAND && (w.0 & 0xFFF0) == SC_KEYMENU && l.0 == 0 {
        return LRESULT(0);
    }
    if msg == WM_WINDOWPOSCHANGED {
        let res = DefSubclassProc(h, msg, w, l);
        if data != 0 && l.0 != 0 {
            let st = &*(data as *const SubclassState);
            let wp = &*(l.0 as *const WINDOWPOS);
            let sized = (wp.flags.0 & SWP_NOSIZE.0) == 0;
            let playing = st.in_player.load(Ordering::Acquire);
            if sized && !is_minimized(h.0 as isize) {
                fit_video_host(st.host, h.0 as isize, playing);
            }
            if playing || IsWindowVisible(hwnd_from(st.overlay)).as_bool() {
                sync_overlay(h.0 as isize, st.overlay);
            }
        }
        return res;
    }
    if msg == WM_NCDESTROY {
        let res = DefSubclassProc(h, msg, w, l);
        if data != 0 {
            drop(Box::from_raw(data as *mut SubclassState));
        }
        return res;
    }
    DefSubclassProc(h, msg, w, l)
}

/// Stop a lone Alt key from entering menu mode and keep the video host and
/// overlay synchronised inside Win32 move/resize cycles without flicker.
pub fn install_main_subclass(main_hwnd: isize, host: isize, overlay: isize, in_player: Arc<AtomicBool>) {
    let data = Box::into_raw(Box::new(SubclassState { host, overlay, in_player })) as usize;
    unsafe {
        if !SetWindowSubclass(hwnd_from(main_hwnd), Some(main_subclass), 0x4D45, data).as_bool() {
            drop(Box::from_raw(data as *mut SubclassState));
        }
    }
}

/// Colour the native title bar (Windows 11; ignored on Windows 10).
pub fn set_caption_colors(hwnd: isize, caption: u32, text: u32) {
    unsafe {
        let h = hwnd_from(hwnd);
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(20), &dark as *const _ as _, 4); // immersive dark mode
        let c = COLORREF(caption);
        let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(35), &c as *const _ as _, 4); // caption colour
        let t = COLORREF(text);
        let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(36), &t as *const _ as _, 4); // caption text colour
    }
}
