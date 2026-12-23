//! WebView2 no se entera solo de que la ventana está minimizada, en la bandeja o detrás de otra
//! (por ejemplo, un juego): sin este aviso sigue dibujando animaciones y GIF que nadie ve.
//!
//! Se compara siempre contra el estado real, así un aviso perdido se corrige en la próxima vuelta.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

static MAIN_SHOWN: AtomicBool = AtomicBool::new(true);
static MAIN_IN_FRONT: AtomicBool = AtomicBool::new(true);
static TRAY_MENU_SHOWN: AtomicBool = AtomicBool::new(false);

pub fn main_shown() -> bool {
    MAIN_SHOWN.load(Ordering::Acquire)
}

pub fn main_in_front() -> bool {
    MAIN_IN_FRONT.load(Ordering::Acquire)
}

pub fn tray_menu_shown() -> bool {
    TRAY_MENU_SHOWN.load(Ordering::Acquire)
}

/// Se resuelve siempre en el hilo de la ventana, para que dos avisos no se pisen.
pub fn sync(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = handle.get_webview_window("main") {
            let shown = is_shown(&win);
            MAIN_SHOWN.store(shown, Ordering::Release);
            apply_shown(&win, shown);
            let in_front = shown && is_foreground(&win);
            if MAIN_IN_FRONT.swap(in_front, Ordering::AcqRel) != in_front {
                let _ = win.emit("window-power-state", in_front);
            }
        }
        if let Some(win) = handle.get_webview_window("tray-menu") {
            let shown = is_shown(&win);
            TRAY_MENU_SHOWN.store(shown, Ordering::Release);
            apply_shown(&win, shown);
        }
    });
}

fn is_shown(win: &WebviewWindow) -> bool {
    win.is_visible().unwrap_or(true) && !win.is_minimized().unwrap_or(false)
}

#[cfg(windows)]
fn apply_shown(win: &WebviewWindow, shown: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19,
    };
    use windows::core::{BOOL, Interface};

    let _ = win.with_webview(move |webview| unsafe {
        let controller = webview.controller();
        let mut current = BOOL::default();
        if controller.IsVisible(&mut current).is_ok() && current.as_bool() == shown {
            return;
        }
        let _ = controller.SetIsVisible(shown);
        // Falta en versiones viejas de WebView2: ahí se sigue sin esto.
        if let Ok(core) = controller
            .CoreWebView2()
            .and_then(|core| core.cast::<ICoreWebView2_19>())
        {
            let _ = core.SetMemoryUsageTargetLevel(if shown {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            });
        }
    });
}

#[cfg(not(windows))]
fn apply_shown(_win: &WebviewWindow, _shown: bool) {}

#[cfg(windows)]
fn is_foreground(win: &WebviewWindow) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    win.hwnd()
        .is_ok_and(|hwnd| hwnd.0 == unsafe { GetForegroundWindow() }.0)
}

#[cfg(not(windows))]
fn is_foreground(win: &WebviewWindow) -> bool {
    win.is_focused().unwrap_or(true)
}
