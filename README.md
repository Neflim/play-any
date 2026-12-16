# Play Any

Reproductor de música de escritorio en **Rust** + **Tauri v2**, diseñado para aprovechar al máximo **Opus** y **FLAC** e integrarse con [Download Any](https://github.com/Leaandroo/download-any) y controles multimedia de Windows (SMTC / Mezcladora).

## Características principales (v0.5.0)

- **Estudio de Apariencia: 6 Diseños de UI reales × 8 Gamas de Colores (nuevo en v0.5.0)**:
  - **6 arquitecturas reales intercambiables al instante** (accesibles desde *Configuración* o el ícono de paleta en la barra superior):
    1. **Estudio Clásico**: 3 columnas flotantes y barra inferior estilo Spotify.
    2. **Barra Superior**: sin barra lateral izquierda; navegación + chips de playlists arriba y reproductor cápsula translúcido abajo.
    3. **Isla Flotante**: fondo atmosférico reactivo a la portada, rail flotante y reproductor cápsula suspendido.
    4. **Mesa de Estudio**: reproductor Hi-Fi protagonista **arriba**, bordes precisos, fuentes monoespaciadas y filas compactas de alta densidad.
    5. **Enfoque Canvas**: rail lateral compacto y panel derecho ancho para videos Canvas.
    6. **Vinilo Retro**: tocadiscos pantalla completa al elegir canción y discos de vinilo que asoman detrás de las portadas al pasar el mouse.
  - **8 gamas de colores independientes** combinables con cualquier diseño (*Spotify Verde, Apple Coral, Tidal OLED Cian, Ámbar Analógico, Amatista Synth, Rosa Sakura, Azul Zafiro* y **Camaleón**, que adapta toda la paleta dinámicamente a la portada de la canción que suena).
- **Modo Vinilo Retro (v0.4.0)**:
  - Elegí **Vinilo Retro** en *Configuración → Estilo de interfaz* (o presioná el botón de vinilo / tecla `V` desde cualquier estilo): al seleccionar una canción se abre la pantalla completa de tocadiscos con todos los controles de reproducción.
  - **Disco vinilo giratorio con portada circular** a 33⅓ RPM con inercia realista al pausar/reanudar, surcos, brillo y brazo animado.
  - **Barra de progreso circular de punta a punta (270°)** con tiempo transcurrido y restante en los extremos.
  - **Scrubbing táctil dual**: arrastrá sobre el **anillo circular** o **girá directamente el vinilo / portada** para adelantar o retroceder la canción (y tocá el disco para Play/Pausa rápido).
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
| `V` | Modo Vinilo Retro (pantalla completa giratoria) |
| `F` | Modo Cine (Canvas pantalla completa) |
| `L` | Me gusta |
| `M` | Silenciar |
| `/` | Buscar |
| `Ctrl+Clic` / `Shift+Clic` | Selección múltiple de canciones |
| `Esc` | Cerrar vista inmersiva, modales o selección |

## Play Any para Android (`android/` — nuevo en v0.6.0)

Versión nativa en **Kotlin + Jetpack Compose + Media3 (ExoPlayer)** dentro de [`android/`](android/):

- **Reproductor Vinilo Retro táctil**: al elegir una canción se abre la pantalla completa con portada circular dentro del disco vinilo giratorio a 33⅓ RPM (con inercia real al pausar/reanudar), brazo animado y **barra de progreso circular de punta a punta (270°)**. Arrastrá sobre el anillo o girá directamente la portada para adelantar/retroceder; tocá el disco para Play/Pausa.
- **4 diseños móviles + 8 gamas de colores** (intercambiables en vivo): *Vinilo Retro, Estudio Clásico, Isla Flotante, Barra Superior* + paleta dinámica **Camaleón (Portada)**.
- **Audio Opus & FLAC nativo en segundo plano** (`MediaSessionService`), ecualizador con 6 presets, playlists con collage 2×2, portadas y videos **Canvas en loop**, y **Widget de pantalla de inicio** (*Play Any · Reproductor*).

### Compilar APK de Android

```powershell
cd android
.\gradlew.bat testDebugUnitTest assembleRelease
```

## Compilar y ejecutar (Windows PC)

```powershell
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
.\target\release\play-any.exe
```
