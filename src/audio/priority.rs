//! Prioridad de audio de Windows (MMCSS). Afecta solo al hilo de Play Any que la pide.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioRole {
    /// Entrega el sonido a Windows cada pocos milisegundos.
    Output,
    /// Prepara música por adelantado.
    Decoder,
}

/// Devuelve `true` si Windows aceptó. Dura hasta que termina el hilo.
#[cfg(windows)]
pub fn raise_current_thread(role: AudioRole) -> bool {
    use windows::Win32::System::Threading::{
        AVRT_PRIORITY_HIGH, AVRT_PRIORITY_NORMAL, AvSetMmThreadCharacteristicsW,
        AvSetMmThreadPriority, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
        THREAD_PRIORITY_TIME_CRITICAL,
    };
    use windows::core::w;

    let (task, level, fallback) = match role {
        AudioRole::Output => (
            w!("Pro Audio"),
            AVRT_PRIORITY_HIGH,
            THREAD_PRIORITY_TIME_CRITICAL,
        ),
        AudioRole::Decoder => (w!("Audio"), AVRT_PRIORITY_NORMAL, THREAD_PRIORITY_HIGHEST),
    };
    let mut task_index = 0u32;
    unsafe {
        match AvSetMmThreadCharacteristicsW(task, &mut task_index) {
            Ok(handle) => {
                let _ = AvSetMmThreadPriority(handle, level);
                true
            }
            // El servicio multimedia puede estar apagado: prioridad común del hilo.
            Err(_) => SetThreadPriority(GetCurrentThread(), fallback).is_ok(),
        }
    }
}

/// Para trabajo de fondo: solo usa el procesador y el disco cuando nadie más los necesita.
pub fn lower_current_thread() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{
            GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN,
        };
        let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    }
}

#[cfg(not(windows))]
pub fn raise_current_thread(_role: AudioRole) -> bool {
    false
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn windows_accepts_audio_priority_for_both_roles() {
        for role in [AudioRole::Output, AudioRole::Decoder] {
            assert!(std::thread::spawn(move || raise_current_thread(role)).join().unwrap());
        }
    }
}
