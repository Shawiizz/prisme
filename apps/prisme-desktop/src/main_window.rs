//! The main window as the DJ wants it at the start: full screen, or filling its screen.

use crate::state::AppState;
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager, WebviewWindow};
use tracing::warn;

pub fn start(app: &AppHandle) {
    let full = app.state::<AppState>().preferences.read(|p| p.ui.start_fullscreen);
    let Some(main) = app.get_webview_window("main") else { return };
    if full {
        if let Err(e) = fill_screen(&main, true) {
            warn!("not started full screen: {e}");
        }
    } else {
        #[cfg(windows)]
        no_resizing_borders(&main);
    }
}

/// The main window was maximized before it went full screen.
#[cfg(windows)]
static WAS_MAXIMIZED: AtomicBool = AtomicBool::new(false);

/// `window` full screen, or back as it was: maximized, or at its place.
pub fn fill_screen(window: &WebviewWindow, full: bool) -> tauri::Result<()> {
    #[cfg(windows)]
    let _still = Still::new(window);
    #[cfg(windows)]
    if !full && WAS_MAXIMIZED.swap(false, Ordering::Relaxed) {
        // before it leaves full screen, or it has the edges of a smaller window for a moment
        window.maximize()?;
    }
    window.set_fullscreen(full)?;
    #[cfg(windows)]
    if full && window.is_maximized()? {
        WAS_MAXIMIZED.store(true, Ordering::Relaxed);
        let_go_of_maximized(window);
    }
    Ok(())
}

/// A window full screen that was maximized keeps the size it had, the taskbar's place left
/// empty: it is given its screen as the place it has when it is not maximized, in one move, with
/// no smaller window in between. The way back gives it the place it had.
#[cfg(windows)]
fn let_go_of_maximized(window: &WebviewWindow) {
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, SetWindowPlacement, SW_SHOWNORMAL, WINDOWPLACEMENT,
    };

    let Ok(hwnd) = window.hwnd() else { return };
    // SAFETY: the handle of `window`, alive while it is; plain structures, their sizes given
    unsafe {
        let mut screen: MONITORINFO = std::mem::zeroed();
        screen.cbSize = size_of::<MONITORINFO>() as u32;
        let mut placement: WINDOWPLACEMENT = std::mem::zeroed();
        placement.length = size_of::<WINDOWPLACEMENT>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(hwnd.0, MONITOR_DEFAULTTONEAREST), &mut screen) == 0
            || GetWindowPlacement(hwnd.0, &mut placement) == 0
        {
            return;
        }
        // a placement counts from the room the taskbar leaves
        let (whole, room) = (screen.rcMonitor, screen.rcWork);
        let (x, y) = (room.left - whole.left, room.top - whole.top);
        placement.rcNormalPosition.left = whole.left - x;
        placement.rcNormalPosition.top = whole.top - y;
        placement.rcNormalPosition.right = whole.right - x;
        placement.rcNormalPosition.bottom = whole.bottom - y;
        placement.showCmd = SW_SHOWNORMAL as u32;
        SetWindowPlacement(hwnd.0, &placement);
    }
}

/// While it lives, Windows does not animate the window: maximized or let go of on its way to full
/// screen, it would shrink or grow meanwhile.
#[cfg(windows)]
struct Still(windows_sys::Win32::Foundation::HWND);

#[cfg(windows)]
impl Still {
    fn new(window: &WebviewWindow) -> Option<Self> {
        let hwnd = window.hwnd().ok()?.0;
        still(hwnd, true);
        Some(Self(hwnd))
    }
}

#[cfg(windows)]
impl Drop for Still {
    fn drop(&mut self) {
        still(self.0, false);
    }
}

#[cfg(windows)]
fn still(hwnd: windows_sys::Win32::Foundation::HWND, on: bool) {
    use windows_sys::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};

    let on = i32::from(on);
    // SAFETY: a BOOL read during the call, with its size
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED as u32,
            (&raw const on).cast(),
            size_of::<i32>() as u32,
        );
    }
}

/// Tauri's borders that resize a window without a frame of its own go once it is told it
/// is maximized: the main window, maximized before they were put on it, is told its size
/// again, else its top edge resizes it.
#[cfg(windows)]
fn no_resizing_borders(window: &WebviewWindow) {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, SendMessageW, SIZE_MAXIMIZED, WM_SIZE};

    let (Ok(true), Ok(hwnd)) = (window.is_maximized(), window.hwnd()) else { return };
    let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: the handle of `window`, alive while it is; WM_SIZE tells it the size it has
    unsafe {
        if GetClientRect(hwnd.0, &mut client) != 0 {
            let size = (client.right as u32 & 0xffff) | (client.bottom as u32 & 0xffff) << 16;
            SendMessageW(hwnd.0, WM_SIZE, SIZE_MAXIMIZED as usize, size as isize);
        }
    }
}
