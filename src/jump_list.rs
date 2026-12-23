use crate::models::Track;

#[cfg(windows)]
use std::io::Write;

#[cfg(windows)]
const IPC_PIPE_NAME: &str = if crate::flavor::IS_TEST_BUILD {
    r"\\.\pipe\play-any-prueba-ipc-v1"
} else {
    r"\\.\pipe\play-any-desktop-ipc-v1"
};
#[cfg(windows)]
const APP_USER_MODEL_ID: &str = if crate::flavor::IS_TEST_BUILD {
    "io.github.playany.prueba"
} else {
    "io.github.playany.app"
};

/// Parse CLI args passed from the Windows Taskbar Jump List (or second launch).
pub fn parse_cli_command() -> Option<String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--action" if i + 1 < args.len() => {
                return Some(format!("action:{}", args[i + 1]));
            }
            "--play-track" if i + 1 < args.len() => {
                return Some(format!("play:{}", args[i + 1]));
            }
            _ => i += 1,
        }
    }
    None
}

/// If another Play Any instance is already running, forward the CLI command (or "show")
/// over our local Windows Named Pipe and return `true` so this helper process exits immediately.
pub fn try_forward_to_running_instance() -> bool {
    #[cfg(windows)]
    {
        let payload = parse_cli_command().unwrap_or_else(|| "show".to_string());
        if let Ok(mut pipe) = std::fs::OpenOptions::new().write(true).open(IPC_PIPE_NAME) {
            let _ = pipe.write_all(payload.as_bytes());
            let _ = pipe.flush();
            return true;
        }
    }
    false
}

/// Bind a consistent AppUserModelID so Windows attaches the Taskbar Jump List reliably.
pub fn set_app_user_model_id() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
        use windows::core::HSTRING;
        let id = HSTRING::from(APP_USER_MODEL_ID);
        let _ = SetCurrentProcessExplicitAppUserModelID(&id);
    }
}

/// Starts a background listener on `\\.\pipe\play-any-desktop-ipc-v1` to receive Jump List
/// commands and single-instance focus requests cleanly.
pub fn start_ipc_server<F>(on_command: F)
where
    F: Fn(String) + Send + Sync + 'static,
{
    #[cfg(windows)]
    {
        std::thread::Builder::new()
            .name("play-any-ipc".to_string())
            .spawn(move || {
                use windows::Win32::Foundation::{CloseHandle, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
                use windows::Win32::Storage::FileSystem::{PIPE_ACCESS_INBOUND, ReadFile};
                use windows::Win32::System::Pipes::{
                    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe,
                    PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
                };
                use windows::core::HSTRING;

                let pipe_name = HSTRING::from(IPC_PIPE_NAME);
                loop {
                    let handle = unsafe {
                        CreateNamedPipeW(
                            &pipe_name,
                            PIPE_ACCESS_INBOUND,
                            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                            4,
                            1024,
                            1024,
                            0,
                            None,
                        )
                    };
                    if handle == INVALID_HANDLE_VALUE {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        continue;
                    }

                    let connected = unsafe {
                        match ConnectNamedPipe(handle, None) {
                            Ok(()) => true,
                            Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
                        }
                    };

                    if connected {
                        let mut buf = [0u8; 512];
                        let mut bytes_read = 0u32;
                        let ok = unsafe { ReadFile(handle, Some(&mut buf), Some(&mut bytes_read), None) };
                        if ok.is_ok() && bytes_read > 0 {
                            let cmd = String::from_utf8_lossy(&buf[..bytes_read as usize])
                                .trim()
                                .to_string();
                            if !cmd.is_empty() {
                                on_command(cmd);
                            }
                        }
                        unsafe {
                            let _ = DisconnectNamedPipe(handle);
                        }
                    }

                    unsafe {
                        let _ = CloseHandle(handle);
                    }
                }
            })
            .ok();
    }
    #[cfg(not(windows))]
    {
        let _ = on_command;
    }
}

/// Updates the native Windows Taskbar right-click Jump List with the last 5 played tracks
/// plus Steam-inspired quick playback & navigation shortcuts.
pub fn update_windows_jump_list(recent_tracks: &[Track]) {
    #[cfg(windows)]
    {
        let items: Vec<(String, String)> = recent_tracks
            .iter()
            .take(5)
            .map(|t| (t.id.clone(), format!("{} — {}", t.title, t.artist)))
            .collect();

        std::thread::Builder::new()
            .name("play-any-jumplist".to_string())
            .spawn(move || {
                let _ = update_jump_list_com(&items);
            })
            .ok();
    }
    #[cfg(not(windows))]
    {
        let _ = recent_tracks;
    }
}

#[cfg(windows)]
fn update_jump_list_com(recent_tracks: &[(String, String)]) -> windows::core::Result<()> {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW,
        ShellLink,
    };
    use windows::core::{GUID, HSTRING, Interface};

    let Ok(exe_path) = std::env::current_exe() else {
        return Ok(());
    };
    let exe_str = exe_path.to_string_lossy().to_string();

    // PKEY_Title: {F29F85E0-4FF9-1068-AB91-08002B27B3D9}, PID 2
    let pkey_title = PROPERTYKEY {
        fmtid: GUID::from_u128(0xF29F85E0_4FF9_1068_AB91_08002B27B3D9),
        pid: 2,
    };

    let build_shell_link = |title: &str, args: &str, desc: &str| -> windows::core::Result<IShellLinkW> {
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let exe_h = HSTRING::from(exe_str.as_str());
            let args_h = HSTRING::from(args);
            let desc_h = HSTRING::from(desc);
            link.SetPath(&exe_h)?;
            link.SetArguments(&args_h)?;
            link.SetDescription(&desc_h)?;
            link.SetIconLocation(&exe_h, 0)?;

            let store: IPropertyStore = link.cast()?;
            let prop = PROPVARIANT::from(title);
            store.SetValue(&pkey_title, &prop)?;
            store.Commit()?;
            Ok(link)
        }
    };

    unsafe {
        let init_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = init_hr.is_ok();

        let res = (|| -> windows::core::Result<()> {
            let dest_list: ICustomDestinationList =
                CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER)?;
            let app_id = HSTRING::from(APP_USER_MODEL_ID);
            let _ = dest_list.SetAppID(&app_id);

            let mut max_slots = 0u32;
            let _removed: IObjectArray = dest_list.BeginList(&mut max_slots)?;

            // Category 1: Escuchadas recientemente (just like Steam's recent games!)
            if !recent_tracks.is_empty() {
                let recent_col: IObjectCollection =
                    CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
                for (id, label) in recent_tracks.iter().take(5) {
                    if let Ok(link) = build_shell_link(
                        label,
                        &format!("--play-track {id}"),
                        &format!("Reproducir {label}"),
                    ) {
                        let _ = recent_col.AddObject(&link);
                    }
                }
                let recent_arr: IObjectArray = recent_col.cast()?;
                let cat_name = HSTRING::from("Escuchadas recientemente");
                let _ = dest_list.AppendCategory(&cat_name, &recent_arr);
            }

            // Category 2: Quick Playback & Navigation Tasks
            let tasks_col: IObjectCollection =
                CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)?;
            let tasks = [
                ("Reproducir / Pausar", "--action toggle", "Pausar o reanudar música"),
                ("Siguiente canción", "--action next", "Ir a la siguiente canción"),
                ("Canción anterior", "--action prev", "Volver a la canción anterior"),
                ("Modo Vinilo Retro", "--action vinyl", "Abrir tocadiscos Vinilo a pantalla completa"),
                ("Mini-reproductor", "--action mini", "Abrir o cerrar mini-reproductor flotante"),
                ("Configuración", "--action settings", "Abrir configuración y apariencia"),
            ];
            for (title, args, desc) in tasks {
                if let Ok(link) = build_shell_link(title, args, desc) {
                    let _ = tasks_col.AddObject(&link);
                }
            }
            let tasks_arr: IObjectArray = tasks_col.cast()?;
            dest_list.AddUserTasks(&tasks_arr)?;
            dest_list.CommitList()?;
            Ok(())
        })();

        if should_uninit {
            CoUninitialize();
        }
        res
    }
}
