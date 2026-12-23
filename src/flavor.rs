//! Diferencias entre la app normal y la copia de prueba (`--features prueba`).
//!
//! La copia de prueba guarda todo en `datos-prueba`, al lado de su .exe. La primera vez copia
//! la configuración y la biblioteca de la app instalada; después nunca las vuelve a tocar.

use std::path::PathBuf;

pub const IS_TEST_BUILD: bool = cfg!(feature = "prueba");

fn installed_config_root() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("play-any")
}

fn installed_data_root() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("play-any")
}

fn test_root() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("datos-prueba")))
        .unwrap_or_else(|| PathBuf::from("datos-prueba"))
}

pub fn config_root() -> PathBuf {
    if IS_TEST_BUILD { test_root() } else { installed_config_root() }
}

pub fn data_root() -> PathBuf {
    if IS_TEST_BUILD { test_root() } else { installed_data_root() }
}

pub fn prepare_data() {
    if !IS_TEST_BUILD || test_root().exists() {
        return;
    }
    let to = test_root();
    let from = installed_data_root();
    let _ = std::fs::create_dir_all(&to);
    let _ = std::fs::copy(
        installed_config_root().join("config.json"),
        to.join("config.json"),
    );
    let _ = std::fs::copy(from.join("library_state.json"), to.join("library_state.json"));
    for dir in ["custom_art", "canvases"] {
        let _ = std::fs::create_dir_all(to.join(dir));
        for entry in std::fs::read_dir(from.join(dir)).into_iter().flatten().flatten() {
            if entry.path().is_file() {
                let _ = std::fs::copy(entry.path(), to.join(dir).join(entry.file_name()));
            }
        }
    }
}
