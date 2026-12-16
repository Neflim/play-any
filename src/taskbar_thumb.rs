/// Native Windows Taskbar Hover Thumbnail Toolbar (`ITaskbarList3`).
/// Adds Previous / Play-Pause / Next buttons directly underneath the live taskbar hover preview.
pub struct TaskbarThumbToolbar {
    #[cfg(windows)]
    hwnd_raw: isize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThumbAction {
    Previous,
    TogglePlayPause,
    Next,
}

impl TaskbarThumbToolbar {
    pub fn init<F>(hwnd_opt: Option<*mut std::ffi::c_void>, on_action: F) -> Option<Self>
    where
        F: Fn(ThumbAction) + Send + Sync + 'static,
    {
        #[cfg(windows)]
        {
            let hwnd_ptr = hwnd_opt?;
            let hwnd_raw = hwnd_ptr as isize;
            if hwnd_raw == 0 {
                return None;
            }
            unsafe {
                win_impl::install_toolbar(hwnd_raw, Box::new(on_action));
            }
            Some(Self { hwnd_raw })
        }
        #[cfg(not(windows))]
        {
            let _ = (hwnd_opt, on_action);
            None
        }
    }

    pub fn update_playing(&self, is_playing: bool) {
        #[cfg(windows)]
        unsafe {
            win_impl::post_update_playing(self.hwnd_raw, is_playing);
        }
        #[cfg(not(windows))]
        {
            let _ = is_playing;
        }
    }
}

#[cfg(windows)]
mod win_impl {
    use super::ThumbAction;
    use std::ffi::c_void;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, SetWindowSubclass, THBF_ENABLED, THB_FLAGS, THB_ICON,
        THB_TOOLTIP, THBN_CLICKED, THUMBBUTTON, TaskbarList,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, HICON, ICONINFO, PostMessageW, RegisterWindowMessageW, WM_APP,
        WM_COMMAND,
    };
    use windows::core::HSTRING;

    const SUBCLASS_ID: usize = 0x5041_5442; // "PATB"
    const BTN_PREV: u32 = 101;
    const BTN_TOGGLE: u32 = 102;
    const BTN_NEXT: u32 = 103;
    const WM_INIT_THUMBBAR: u32 = WM_APP + 41;
    const WM_SYNC_PLAYING: u32 = WM_APP + 42;

    struct SubclassState {
        taskbar_created_msg: u32,
        taskbar: Option<ITaskbarList3>,
        buttons_added: bool,
        is_playing: bool,
        icon_prev: HICON,
        icon_play: HICON,
        icon_pause: HICON,
        icon_next: HICON,
        callback: Box<dyn Fn(ThumbAction) + Send + Sync>,
    }

    pub unsafe fn install_toolbar(
        hwnd_raw: isize,
        callback: Box<dyn Fn(ThumbAction) + Send + Sync>,
    ) {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        let msg_name = HSTRING::from("TaskbarButtonCreated");
        let taskbar_created_msg = unsafe { RegisterWindowMessageW(&msg_name) };

        let state = Box::new(SubclassState {
            taskbar_created_msg,
            taskbar: None,
            buttons_added: false,
            is_playing: false,
            icon_prev: unsafe { create_glyph_icon(Glyph::Prev) },
            icon_play: unsafe { create_glyph_icon(Glyph::Play) },
            icon_pause: unsafe { create_glyph_icon(Glyph::Pause) },
            icon_next: unsafe { create_glyph_icon(Glyph::Next) },
            callback,
        });

        let state_ptr = Box::into_raw(state) as usize;
        let ok = unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, state_ptr) };
        if ok.as_bool() {
            // Trigger initial setup on the UI thread immediately
            let _ = unsafe { PostMessageW(Some(hwnd), WM_INIT_THUMBBAR, WPARAM(0), LPARAM(0)) };
        }
    }

    pub unsafe fn post_update_playing(hwnd_raw: isize, is_playing: bool) {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        let _ = unsafe {
            PostMessageW(
                Some(hwnd),
                WM_SYNC_PLAYING,
                WPARAM(usize::from(is_playing)),
                LPARAM(0),
            )
        };
    }

    unsafe extern "system" fn subclass_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _uid: usize,
        ref_data: usize,
    ) -> LRESULT {
        if ref_data != 0 {
            let state = unsafe { &mut *(ref_data as *mut SubclassState) };

            if msg == WM_INIT_THUMBBAR || (state.taskbar_created_msg != 0 && msg == state.taskbar_created_msg) {
                unsafe { ensure_buttons_added(hwnd, state, msg == state.taskbar_created_msg) };
            } else if msg == WM_SYNC_PLAYING {
                let playing = wparam.0 != 0;
                state.is_playing = playing;
                unsafe { sync_play_pause_button(hwnd, state) };
                return LRESULT(0);
            } else if msg == WM_COMMAND {
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                let id = (wparam.0 & 0xFFFF) as u32;
                if code == THBN_CLICKED {
                    match id {
                        BTN_PREV => (state.callback)(ThumbAction::Previous),
                        BTN_TOGGLE => (state.callback)(ThumbAction::TogglePlayPause),
                        BTN_NEXT => (state.callback)(ThumbAction::Next),
                        _ => {}
                    }
                    return LRESULT(0);
                }
            }
        }
        unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
    }

    unsafe fn ensure_buttons_added(hwnd: HWND, state: &mut SubclassState, force_readd: bool) {
        if force_readd {
            state.buttons_added = false;
            state.taskbar = None;
        }
        if state.buttons_added {
            return;
        }
        let Ok(tb) = (unsafe { CoCreateInstance::<_, ITaskbarList3>(&TaskbarList, None, CLSCTX_INPROC_SERVER) }) else {
            return;
        };
        if unsafe { tb.HrInit() }.is_err() {
            return;
        }

        let buttons = [
            make_button(BTN_PREV, state.icon_prev, "Canción anterior"),
            make_button(
                BTN_TOGGLE,
                if state.is_playing { state.icon_pause } else { state.icon_play },
                if state.is_playing { "Pausar" } else { "Reproducir" },
            ),
            make_button(BTN_NEXT, state.icon_next, "Siguiente canción"),
        ];

        if unsafe { tb.ThumbBarAddButtons(hwnd, &buttons) }.is_ok() {
            state.taskbar = Some(tb);
            state.buttons_added = true;
        }
    }

    unsafe fn sync_play_pause_button(hwnd: HWND, state: &mut SubclassState) {
        if !state.buttons_added {
            unsafe { ensure_buttons_added(hwnd, state, false) };
        }
        let Some(ref tb) = state.taskbar else {
            return;
        };
        let btn = make_button(
            BTN_TOGGLE,
            if state.is_playing { state.icon_pause } else { state.icon_play },
            if state.is_playing { "Pausar" } else { "Reproducir" },
        );
        let _ = unsafe { tb.ThumbBarUpdateButtons(hwnd, &[btn]) };
    }

    fn make_button(id: u32, icon: HICON, tooltip: &str) -> THUMBBUTTON {
        let mut tip = [0u16; 260];
        for (dst, src) in tip.iter_mut().zip(tooltip.encode_utf16()) {
            *dst = src;
        }
        THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: id,
            iBitmap: 0,
            hIcon: icon,
            szTip: tip,
            dwFlags: THBF_ENABLED,
        }
    }

    #[derive(Clone, Copy)]
    enum Glyph {
        Prev,
        Play,
        Pause,
        Next,
    }

    /// Generates crisp 24x24 white RGBA transport icons directly in memory (zero external assets).
    unsafe fn create_glyph_icon(glyph: Glyph) -> HICON {
        const SIZE: i32 = 24;
        let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];

        let mut set_px = |x: i32, y: i32| {
            if (0..SIZE).contains(&x) && (0..SIZE).contains(&y) {
                let idx = ((y * SIZE + x) * 4) as usize;
                pixels[idx] = 248;     // B
                pixels[idx + 1] = 248; // G
                pixels[idx + 2] = 250; // R
                pixels[idx + 3] = 255; // A
            }
        };

        for y in 0..SIZE {
            for x in 0..SIZE {
                let draw = match glyph {
                    Glyph::Play => {
                        let dy = (y - 12).abs();
                        (7..=19).contains(&x) && (x - 7) * 2 <= (16 - dy * 2)
                    }
                    Glyph::Pause => {
                        (5..=18).contains(&y) && ((6..=9).contains(&x) || (14..=17).contains(&x))
                    }
                    Glyph::Prev => {
                        let bar = (5..=18).contains(&y) && (4..=6).contains(&x);
                        let dy = (y - 12).abs();
                        let tri = (8..=18).contains(&x) && (18 - x) * 2 <= (14 - dy * 2);
                        bar || tri
                    }
                    Glyph::Next => {
                        let bar = (5..=18).contains(&y) && (17..=19).contains(&x);
                        let dy = (y - 12).abs();
                        let tri = (5..=15).contains(&x) && (x - 5) * 2 <= (14 - dy * 2);
                        bar || tri
                    }
                };
                if draw {
                    set_px(x, y);
                }
            }
        }

        let mask_bits = vec![0u8; ((SIZE * SIZE) / 8) as usize];
        let hbm_color: HBITMAP = unsafe { CreateBitmap(SIZE, SIZE, 1, 32, Some(pixels.as_ptr() as *const c_void)) };
        let hbm_mask: HBITMAP = unsafe { CreateBitmap(SIZE, SIZE, 1, 1, Some(mask_bits.as_ptr() as *const c_void)) };
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: hbm_mask,
            hbmColor: hbm_color,
        };
        let icon = unsafe { CreateIconIndirect(&info) }.unwrap_or_default();
        unsafe {
            let _ = DeleteObject(hbm_color.into());
            let _ = DeleteObject(hbm_mask.into());
        }
        icon
    }
}
