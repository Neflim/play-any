# Play Any

Reproductor de música de escritorio en **Rust** + **Tauri v2**, diseñado para aprovechar al máximo **Opus** y **FLAC** e integrarse de forma transparente con [Download Any](https://github.com/Leaandroo/download-any).

## Características principales

- **Motor de audio nativo en Rust puro** (`symphonia 0.6` + `symphonia-opus` + `cpal`):
  - Reproducción nativa de **Opus** (48 kHz sin remuestreo cuando coincide con la salida de Windows) y **FLAC** (16-bit y 24-bit Hi-Res), además de M4A, MP3, WAV y OGG.
  - Pausa y reanudación instantánea por estado atómico con *fade* anti-chasquido (~8 ms), seek preciso, curva de volumen perceptual y teclas multimedia de Windows (`souvlaki`).
- **4 estilos de interfaz intercambiables en vivo** desde **Configuración**:
  - **Spotify Dark** (clásico flotante), **Apple Glass** (cristal translúcido), **Tidal Hi-Fi** (OLED audiófilo cian) y **Enfoque Canvas** (barra lateral compacta + Canvas protagonizando la vista).
- **Canvas en loop (10s+) estilo Spotify**:
  - Panel lateral **Ahora suena** + **Modo Cine** a pantalla completa (`F`).
  - **Estudio de Canvas** con vista previa en loop y recorte de 10–20 s usando el `ffmpeg` de Download Any, arrastrar y soltar videos/GIFs, y auto-detección por `[ID]` de YouTube.
- **Actualizador automático integrado**:
  - Comprueba GitHub Releases (`Neflim/play-any`) automáticamente al iniciar o bajo demanda desde **Configuración**, descarga el nuevo `play-any.exe`, valida su integridad y se reinicia actualizado en 1 clic.
- **Biblioteca ultrarrápida con caché incremental**:
  - Escaneo incremental por fecha/tamaño en `metadata_cache.json` + *watcher* en vivo de tu carpeta de descargas.

## Atajos de teclado

| Tecla | Acción |
| :--- | :--- |
| `Espacio` | Reproducir / Pausar |
| `←` / `→` | Retroceder / Adelantar 5 s |
| `Ctrl + ←` / `Ctrl + →` | Canción anterior / siguiente |
| `F` | Modo Cine (Canvas pantalla completa) |
| `L` | Me gusta |
| `M` | Silenciar |
| `/` | Buscar |
| `Esc` | Cerrar vista inmersiva o modales |

## Compilar y ejecutar

```powershell
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
.\target\release\play-any.exe
```
