# Play Any

Reproductor de música de escritorio en **Rust** + **Tauri v2**, diseñado para aprovechar al máximo **Opus** y **FLAC** e integrarse con [Download Any](https://github.com/Leaandroo/download-any) y controles multimedia de Windows (SMTC / Mezcladora).

## Características principales (v0.3.0)

- **Motor de audio nativo en Rust puro** (`symphonia 0.6` + `symphonia-opus` + `cpal`):
  - **Opus** (48 kHz sin remuestreo cuando coincide con la salida de Windows) y **FLAC** (16/24-bit Hi-Res), además de M4A, MP3, WAV y OGG.
  - **Ecualizador gráfico de 10 bandas** en tiempo real con 6 presets (*Plano, Bass Boost, Vocal, Electrónica, Rock, Noche suave*) + limitador suave anti-distorsión.
  - **Normalización de volumen opcional** (estilo ReplayGain) + **Crossfade equal-power** (0–8 s).
  - Controles multimedia de Windows (`souvlaki`) con título, artista, carátula y timeline en vivo (compatible con **Mezcladora**).
- **Personalización y Playlists estilo Spotify**:
  - **Fotos personalizadas** para Playlists, Artistas y Canciones + **collage automático 2×2** en playlists sin portada custom.
  - **Selección múltiple de canciones** (`Ctrl+Clic`, `Shift+Clic`, modo *Seleccionar varias* con barra flotante y modal *Agregar canciones* en lote dentro de cada playlist).
  - **Reordenar arrastrando** (Drag & Drop) en Playlists y Cola + encabezados cliqueables para ordenar columnas.
  - Sugerencias de **Escuchadas recientemente** (últimas 5+) dentro de cada playlist.
- **Canvas en loop (10s+) y Escritorio**:
  - Panel lateral **Ahora suena** con video en loop + **Modo Cine** (`F`) + **Estudio de Canvas** (recorte de 10–20 s con el `ffmpeg` de Download Any) + auto-detección por `[ID]` de YouTube.
  - **Bandeja del sistema (System Tray)**, **Mini-reproductor flotante** *Always on Top* (`Ctrl+M`), **Discord Rich Presence** nativo y vista **Tu Resumen** (estadísticas locales).
  - **Descarga rápida** integrada usando el runtime (`yt-dlp` + `ffmpeg`) de Download Any, con opción de generar Canvas de 10 s automático.
  - **Actualizador automático** en 1 clic desde GitHub Releases (`Neflim/play-any`).

## Atajos de teclado

| Tecla | Acción |
| :--- | :--- |
| `Espacio` | Reproducir / Pausar |
| `←` / `→` | Retroceder / Adelantar 5 s |
| `Ctrl + ←` / `Ctrl + →` | Canción anterior / siguiente |
| `Ctrl + M` | Mini-reproductor flotante (*Always on Top*) |
| `F` | Modo Cine (Canvas pantalla completa) |
| `L` | Me gusta |
| `M` | Silenciar |
| `/` | Buscar |
| `Ctrl+Clic` / `Shift+Clic` | Selección múltiple de canciones |
| `Esc` | Cerrar vista inmersiva, modales o selección |

## Compilar y ejecutar

```powershell
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
.\target\release\play-any.exe
```
