# Play Any v2.0.0

Reproductor de música nativo para **Opus** y **FLAC** en **Windows PC** (Rust + Tauri v2) y **Android** (Kotlin + Jetpack Compose + Media3), diseñado para integrarse con [Download Any](https://github.com/Leaandroo/download-any) y controles multimedia de Windows (SMTC / Mezcladora).

## Descargas oficiales (v2.0.0)

Desde [GitHub Releases](https://github.com/Neflim/play-any/releases/latest):

- **Windows (Instalador oficial):** `Play-Any-2.0.0-Setup.exe` — instalador en español con Menú Inicio, acceso directo en Escritorio y desinstalador limpio (sin UAC).
- **Windows (Portable):** `play-any.exe` — ejecutable único sin instalación (~7,9 MB).
- **Android:** `play-any-android.apk` — APK firmado permanentemente (~2,0 MB) con actualización automática en 1 toque desde la app.

## Características principales

### Windows PC
- **Flyout Reproductor Multimedia flotante (v1.0.0)**: clic derecho en la bandeja del sistema abre una tarjeta flotante con gradiente ambiental extraído de la portada, carátula grande, barra de progreso interactiva, *Aleatorio · Anterior · Play/Pausa · Siguiente · Repetir*, botón **Pin** para dejarlo fijado y arrastrable, y `<` para alternar con el menú rápido estilo Steam (últimas 5 canciones + accesos).
- **Botones en la miniatura de la barra de tareas (`ITaskbarList3`, v1.0.0)** + **Jump List nativa**: controles *Anterior · Play/Pausa · Siguiente* al pasar el mouse sobre el ícono de Play Any en la barra de tareas.
- **Estudio de Apariencia — 6 Diseños de UI reales × 8 Gamas de Colores**:
  1. **Estudio Clásico** (3 columnas estilo Spotify)
  2. **Barra Superior** (navegación arriba + cápsula inferior)
  3. **Isla Flotante** (fondo atmosférico + controles flotantes)
  4. **Mesa de Estudio** (reproductor Hi-Fi protagonista arriba)
  5. **Enfoque Canvas** (panel ancho para videos en bucle)
  6. **Vinilo Retro** (tocadiscos giratorio 33⅓ RPM con inercia real, brazo animado y barra circular de 270° con scrubbing dual)
  - Combinables al instante con **8 paletas** (*Spotify Verde, Apple Coral, Tidal OLED Cian, Ámbar Analógico, Amatista Synth, Rosa Sakura, Azul Zafiro* y **Camaleón**).
- **Motor de audio nativo en Rust puro** (`symphonia 0.6` + `symphonia-opus` + `cpal`):
  - **Opus** (48 kHz sin remuestreo) y **FLAC** (16/24-bit Hi-Res), además de M4A, MP3, WAV y OGG.
  - **Volumen parejo entre canciones**: mide cada tema una vez (EBU R128) y le aplica una ganancia fija, sin alterar su dinámica.
  - **Ecualizador gráfico de 10 bandas** con 6 presets: baja el nivel general lo mismo que suben las bandas, así no distorsiona. En *Plano* no toca el sonido.
  - **Transiciones sin pausas**: los temas van pegados muestra a muestra o con **crossfade**, y se saltean los silencios de las puntas.
  - Conversión de frecuencia por **filtro sinc** (error por debajo de -95 dB) para archivos que no son de 48 kHz.
  - Controles multimedia de Windows (`souvlaki`, compatible con **Mezcladora**).
- **Letras sincronizadas**: del archivo `.lrc`, de la etiqueta de la canción o de [LRCLIB](https://lrclib.net) (se puede apagar en *Configuración*). Clic en un renglón para ir a ese momento.
- **Visualizador de espectro** en los modos Cine y Vinilo.
- **Personalización, Canvas y Escritorio**:
  - Portadas personalizadas para Playlists, Artistas y Canciones + collage 2×2 automático, selección múltiple (`Ctrl+Clic` / `Shift+Clic`), Drag & Drop y sugerencias de recientes.
  - **Canvas en loop (10s+)** con Modo Cine (`F`) y Estudio de Canvas vía `ffmpeg` de Download Any, **exportación de los videos para el celu**, **Mini-reproductor flotante** (`Ctrl+M`), **Discord Rich Presence**, **Descarga rápida de canciones y playlists completas** y **Actualizador en 1 clic**.

### Play Any para Android (`android/`)
- **Widget 4×2 completo (v1.0.0)**: redimensionable con portada grande, insignia de códec, título/artista, botón **Me gusta**, barra de progreso + tiempos, controles *Anterior · Play/Pausa · Siguiente* que retoman la última canción aunque Android haya cerrado la app, 5 diseños que se adaptan al tamaño y botón **Agregar widget a mi pantalla** en 1 toque desde *Configuración*.
- **Reproductor Vinilo Retro táctil**: disco giratorio a 33⅓ RPM con inercia real, brazo animado y barra circular de 270° con scrubbing sobre el anillo o girando la portada.
- **4 diseños móviles × 8 gamas de colores** (incluida *Camaleón*), **selector nativo de carpetas** con filtro estricto de solo audio (ignora notas de voz de WhatsApp y videos), ecualizador con 6 presets, playlists, **videos en las canciones (Canvas)** unidos solos desde una carpeta por nombre o ID de YouTube y con recorte de la parte que se repite, y **actualización automática en 1 toque** con firma release permanente.

## Atajos de teclado (PC)

| Tecla | Acción |
| :--- | :--- |
| `Espacio` | Reproducir / Pausar |
| `←` / `→` | Retroceder / Adelantar 5 s |
| `Ctrl + ←` / `Ctrl + →` | Canción anterior / siguiente |
| `Ctrl + M` | Mini-reproductor flotante (*Always on Top*) |
| `V` | Modo Vinilo Retro (pantalla completa giratoria) |
| `F` | Modo Cine (Canvas pantalla completa) |
| `L` | Me gusta |
| `T` | Mostrar u ocultar la letra en los modos Cine y Vinilo |
| `M` | Silenciar |
| `/` | Buscar |
| `Ctrl+Clic` / `Shift+Clic` | Selección múltiple de canciones |
| `Esc` | Cerrar vista inmersiva, modales o selección |

## Compilar desde código fuente

### Windows PC + Instalador NSIS
```powershell
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
makensis /INPUTCHARSET UTF8 /DAPP_VERSION=2.0.0 installer\play-any.nsi
```

### Android APK
```powershell
cd android
.\gradlew.bat testDebugUnitTest assembleRelease
```
