//! The main window as the DJ wants it at the start: full screen, or filling its screen.

use crate::state::AppState;
use tauri::{AppHandle, Manager};
use tracing::warn;

pub fn start(app: &AppHandle) {
    let full = app.state::<AppState>().preferences.read(|p| p.ui.start_fullscreen);
    let Some(main) = app.get_webview_window("main") else { return };
    if full {
        // let go of filling the screen first, or Windows keeps that size full screen
        if let Err(e) = main.unmaximize().and_then(|()| main.set_fullscreen(true)) {
            warn!("not started full screen: {e}");
        }
    } else {
        #[cfg(windows)]
        no_resizing_borders(&main);
    }
}

/// Tauri's borders that resize a window without a frame of its own go once it is told it
/// is maximized: the main window, maximized before they were put on it, is told its size
/// again, else its top edge resizes it.
#[cfg(windows)]
fn no_resizing_borders(window: &tauri::WebviewWindow) {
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
