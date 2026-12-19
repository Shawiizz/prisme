//! The decks on a screen of their own, as on a laptop with two screens or a touch screen beside
//! it: a window of their own, without borders, full screen on the screen the DJ chose, with the
//! waveforms and the decks and nothing else; the main window keeps the library and goes where
//! it likes. Their screen unplugged, the window closes, and opens again once it is plugged back.

use crate::dto::ScreenDto;
use crate::error::{AppError, AppResult};
use crate::state::{lock, AppState};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::image::Image;
use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tracing::warn;

/// The window of the decks.
pub const DECKS: &str = "decks";
/// Tells the main window whether the decks' window is open.
const OPEN_EVENT: &str = "decks-open";
/// What the decks' window is called, in the taskbar and among the windows.
const DECKS_TITLE: &str = "Prisme Decks";
/// How often the screens plugged in are looked at.
const WATCH: Duration = Duration::from_secs(2);

/// The decks' window, as far as the DJ wants it: kept away until asked for again once closed,
/// whatever screen is chosen.
#[derive(Default)]
pub struct DecksWindow {
    away: AtomicBool,
    /// One thing at a time opens, moves or closes it.
    placing: Mutex<()>,
}

/// The decks' window as it is: closed, or on the screen of this id.
#[derive(Debug, PartialEq, Eq)]
enum Shown {
    Closed,
    On(Option<String>),
}

/// What the decks' window needs next.
#[derive(Debug, PartialEq, Eq)]
enum Step<'a> {
    Open(&'a str),
    Fill(&'a str),
    Close,
    Stay,
}

/// What to do of the decks' window given the screen `chosen` (an id), whether the DJ put it
/// `away`, the ids of the screens `plugged` in and the window as it is `shown`.
fn step<'a>(chosen: Option<&str>, away: bool, plugged: &'a [String], shown: &Shown) -> Step<'a> {
    let screen = chosen.filter(|_| !away).and_then(|id| plugged.iter().find(|p| *p == id));
    match (screen, shown) {
        (Some(screen), Shown::Closed) => Step::Open(screen),
        (Some(screen), Shown::On(on)) if on.as_deref() != Some(screen) => Step::Fill(screen),
        (None, Shown::On(_)) => Step::Close,
        _ => Step::Stay,
    }
}

/// What the system knows `monitor` by: on Windows the monitor's device (its model and the port
/// it is on, kept as the displays are numbered anew), elsewhere the name of its output
/// (`HDMI-1`), as it is told apart there.
fn screen_id(monitor: &Monitor) -> Option<String> {
    let name = monitor.name()?;
    #[cfg(windows)]
    return windows_screens::device_of(name);
    #[cfg(not(windows))]
    Some(name.clone())
}

fn monitors(app: &AppHandle) -> Vec<(String, Monitor)> {
    let all = app.available_monitors().inspect_err(|e| warn!("the screens not listed: {e}"));
    all.unwrap_or_default().into_iter().filter_map(|m| Some((screen_id(&m)?, m))).collect()
}

pub fn screens(app: &AppHandle) -> Vec<ScreenDto> {
    let main = app.get_webview_window("main").and_then(|w| w.current_monitor().ok().flatten());
    let main = main.as_ref().and_then(screen_id);
    monitors(app)
        .into_iter()
        .map(|(id, m)| {
            let (position, size) = (m.position(), m.size());
            ScreenDto {
                main: main.as_ref() == Some(&id),
                id,
                name: m.name().cloned().unwrap_or_default(),
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
            }
        })
        .collect()
}

pub fn is_open(app: &AppHandle) -> bool {
    app.get_webview_window(DECKS).is_some()
}

/// Looks at the screens plugged in, for good: the decks' window follows them.
pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("prisme-screens".into())
        .spawn(move || loop {
            if let Err(e) = place(&app) {
                warn!("the decks not put on their screen: {e}");
            }
            std::thread::sleep(WATCH);
        })
        .expect("cannot start the screens thread");
}

/// The decks' window kept away from the screen, or let go back to it; then placed.
pub fn put_away(app: &AppHandle, away: bool) -> AppResult<()> {
    app.state::<DecksWindow>().away.store(away, Ordering::SeqCst);
    place(app)
}

/// The decks' window of the DJ closed by its keys or the system: away until asked for again.
pub fn closed_by_the_dj(app: &AppHandle) {
    app.state::<DecksWindow>().away.store(true, Ordering::SeqCst);
    tell(app, false);
}

/// The main window closed: the decks' window with it.
pub fn close_with_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(DECKS) {
        let _ = window.destroy();
    }
}

fn failed(e: tauri::Error) -> AppError {
    AppError::Other(e.to_string())
}

/// The decks' window where the DJ chose: on its screen if it is plugged in, else closed.
fn place(app: &AppHandle) -> AppResult<()> {
    let windows = app.state::<DecksWindow>();
    let _placing = lock(&windows.placing);
    let chosen = app.state::<AppState>().preferences.read(|p| p.ui.decks_screen.clone());
    let monitors = monitors(app);
    let plugged: Vec<String> = monitors.iter().map(|(id, _)| id.clone()).collect();
    let window = app.get_webview_window(DECKS);
    let shown = match &window {
        Some(window) => Shown::On(window.current_monitor().map_err(failed)?.as_ref().and_then(screen_id)),
        None => Shown::Closed,
    };
    let screen = |id: &str| {
        let found = monitors.iter().find(|(m, _)| m == id);
        found.map(|(_, m)| m).ok_or_else(|| AppError::Other(format!("the screen {id} is gone")))
    };
    match (step(chosen.as_deref(), windows.away.load(Ordering::SeqCst), &plugged, &shown), window) {
        (Step::Open(id), None) => {
            let window = open(app)?;
            fill(&window, screen(id)?).map_err(failed)?;
            window.show().map_err(failed)?;
            tell(app, true);
        }
        (Step::Fill(id), Some(window)) => {
            fill(&window, screen(id)?).map_err(failed)?;
        }
        (Step::Close, Some(window)) => {
            window.destroy().map_err(failed)?;
            tell(app, false);
        }
        _ => {}
    }
    Ok(())
}

/// The decks' window, hidden until it fills its screen. It does not take the focus: the main
/// window keeps the keys while the decks come up by themselves.
fn open(app: &AppHandle) -> AppResult<WebviewWindow> {
    WebviewWindowBuilder::new(app, DECKS, WebviewUrl::App("index.html?view=decks".into()))
        .title(DECKS_TITLE)
        .icon(decks_icon())
        .map_err(failed)?
        .decorations(false)
        .visible(false)
        .focused(false)
        .disable_drag_drop_handler()
        .build()
        .map_err(failed)
        .inspect(button_apart)
}

/// Prisme's icon with a record in its corner, to tell the decks' window from the main one.
fn decks_icon() -> Image<'static> {
    Image::from_bytes(include_bytes!("../icons/decks.png")).expect("the decks' icon is a PNG")
}

/// The decks' window, a button of its own in the taskbar, beside Prisme's: Windows groups an
/// application's windows under one button otherwise, with Prisme's icon.
fn button_apart(window: &WebviewWindow) {
    #[cfg(windows)]
    {
        let apart = window.hwnd().map_err(|e| e.to_string()).and_then(|hwnd| {
            prisme_update::windows::taskbar_button_apart(
                hwnd.0 as isize,
                &prisme_update::Identity::current(),
                DECKS,
            )
            .map_err(|e| e.to_string())
        });
        if let Err(e) = apart {
            warn!("the decks' window grouped with the main one in the taskbar: {e}");
        }
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// The decks' window, if there is one, shown in front of the others: a program put over it, or
/// the window minimised.
pub fn bring_to_front(app: &AppHandle) -> AppResult<()> {
    let Some(window) = app.get_webview_window(DECKS) else { return Ok(()) };
    window.unminimize().map_err(failed)?;
    window.show().map_err(failed)?;
    window.set_focus().map_err(failed)
}

/// The window full screen on `screen`.
fn fill(window: &WebviewWindow, screen: &Monitor) -> tauri::Result<()> {
    window.set_fullscreen(false)?;
    window.set_position(*screen.position())?;
    window.set_size(*screen.size())?;
    window.set_fullscreen(true)
}

fn tell(app: &AppHandle, open: bool) {
    if let Err(e) = app.emit_to("main", OPEN_EVENT, open) {
        warn!("the main window not told whether the decks are open: {e}");
    }
}

#[cfg(windows)]
mod windows_screens {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
    use windows_sys::Win32::UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME;

    /// The monitor shown on the display `display` (`\\.\DISPLAY2`): its device's interface,
    /// which holds its model and the port it is on (`\\?\DISPLAY#GSM5B7F#5&…&UID4353#{…}`).
    pub fn device_of(display: &str) -> Option<String> {
        let display: Vec<u16> = display.encode_utf16().chain(Some(0)).collect();
        // SAFETY: the name is terminated and outlives the call, and the structure is the size
        // it says it is
        let device = unsafe {
            let mut device: DISPLAY_DEVICEW = std::mem::zeroed();
            device.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
            (EnumDisplayDevicesW(display.as_ptr(), 0, &mut device, EDD_GET_DEVICE_INTERFACE_NAME) != 0)
                .then_some(device)?
        };
        let id = &device.DeviceID;
        let end = id.iter().position(|&c| c == 0).unwrap_or(id.len());
        (end > 0).then(|| String::from_utf16_lossy(&id[..end]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugged() -> Vec<String> {
        vec!["left".into(), "right".into()]
    }

    fn on(id: &str) -> Shown {
        Shown::On(Some(id.into()))
    }

    #[test]
    fn the_window_opens_on_the_screen_chosen_once_it_is_plugged_in() {
        assert_eq!(step(Some("right"), false, &plugged(), &Shown::Closed), Step::Open("right"));
        assert_eq!(step(Some("right"), false, &plugged()[..1], &Shown::Closed), Step::Stay);
        assert_eq!(step(Some("right"), false, &[], &Shown::Closed), Step::Stay);
    }

    #[test]
    fn the_window_goes_with_the_screen_unplugged_and_back_with_it() {
        assert_eq!(step(Some("right"), false, &plugged()[..1], &on("right")), Step::Close);
        assert_eq!(step(Some("right"), false, &plugged(), &Shown::Closed), Step::Open("right"));
    }

    #[test]
    fn the_window_follows_the_screen_chosen_and_stays_where_it_is_on_it() {
        assert_eq!(step(Some("right"), false, &plugged(), &on("right")), Step::Stay);
        assert_eq!(step(Some("right"), false, &plugged(), &on("left")), Step::Fill("right"));
        assert_eq!(step(Some("right"), false, &plugged(), &Shown::On(None)), Step::Fill("right"));
    }

    #[test]
    fn no_screen_chosen_closes_the_window_and_leaves_it_closed() {
        assert_eq!(step(None, false, &plugged(), &on("right")), Step::Close);
        assert_eq!(step(None, false, &plugged(), &Shown::Closed), Step::Stay);
    }

    #[test]
    fn a_window_put_away_stays_closed_whatever_screen_is_chosen_and_plugged() {
        assert_eq!(step(Some("right"), true, &plugged(), &Shown::Closed), Step::Stay);
        assert_eq!(step(Some("right"), true, &plugged(), &on("right")), Step::Close);
    }

    #[test]
    fn a_screen_is_matched_by_its_id_not_by_its_place_in_the_list() {
        let reordered = vec!["right".to_string(), "left".to_string()];
        assert_eq!(step(Some("right"), false, &reordered, &on("right")), Step::Stay);
        assert_eq!(step(Some("middle"), false, &plugged(), &Shown::Closed), Step::Stay);
    }
}
