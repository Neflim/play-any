# Play Any

Reproductor de música de escritorio en **Rust** + **Tauri v2**, diseñado como compañero **2x1** de [Download Any](https://github.com/Leaandroo/download-any).

## Características principales

- **Motor de audio nativo en Rust puro** (`symphonia 0.6` + `symphonia-opus` + `cpal`):
  - Reproducción nativa de **Opus** (48 kHz sin remuestreo cuando coincide con la salida de Windows) y **FLAC** (16-bit y 24-bit Hi-Res), además de soporte extra para M4A, MP3, WAV y OGG.
  - Seek preciso, curva de volumen perceptual, controles multimedia nativos de Windows (`souvlaki`) y medidor RMS en tiempo real.
- **UI moderna estilo Spotify Desktop**:
  - Tema oscuro flotante con **glow ambiental dinámico** extraído de la carátula de cada canción.
  - Organización automática por **Inicio, Canciones, Artistas, Álbumes, Tus Me Gusta, Playlists y Cola** leyendo metadatos y portadas incrustadas con `lofty` (incluyendo limpieza automática de sufijos `- Topic` de YouTube Music).
  - Badges visuales de formato (`OPUS · 160 kbps`, `FLAC · 24-bit / 96 kHz`).
- **Canvas en loop (10s+) estilo Spotify**:
  - Panel lateral **Ahora suena** con video en loop mudo + **Modo Cine** a pantalla completa (`F`).
  - **Estudio de Canvas** integrado: elegí o arrastrá cualquier video/GIF a la ventana, previsualizá en vivo el segmento exacto (10s, 12s, 15s o 20s) y recortalo automáticamente usando el `ffmpeg` empaquetado de **Download Any**.
  - **Auto-detección por ID de YouTube**: si descargaste el audio y el video con el mismo `[ID]` en Download Any, Play Any los vincula automáticamente.
- **Integración 2x1 con Download Any**:
  - Detecta `%APPDATA%\download-any\config.json` y vigila tu carpeta de descargas en vivo para que cada canción nueva aparezca sola.
  - Permite cambiar el formato de audio de Download Any a **Opus** en un clic desde Configuración o el banner de inicio.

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
cargo test
cargo build --release
.\target\release\play-any.exe
```
