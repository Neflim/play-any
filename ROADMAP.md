# Play Any — Roadmap Oficial (PC + Android)

Hoja de ruta consolidada para llevar **Play Any** (Windows PC en Rust + Tauri v2 y Android en Kotlin + Jetpack Compose) desde la v0.6.x hasta una **v1.0.0 comercial** junto a [Download Any](https://github.com/Leaandroo/download-any).

---

## Completado hasta v0.6.4

- **v0.1.0 — v0.2.1**: Motor de audio nativo en Rust puro (**Opus** 48 kHz + **FLAC** Hi-Res), UI estilo Spotify, Canvas en loop (10s+) con recorte por FFmpeg, auto-detección por `[ID]` de YouTube, SMTC compatible con *Mezcladora*, caché incremental de metadatos y actualizador automático en 1 clic desde GitHub Releases.
- **v0.3.0**: Ecualizador gráfico de 10 bandas en Rust puro, normalización de volumen, crossfade equal-power, portadas personalizadas + collage 2×2, selección múltiple en lote, reordenar arrastrando, System Tray, Mini-reproductor flotante (`Ctrl+M`), Discord Rich Presence nativo, *Tu Resumen* y Descarga rápida integrada.
- **v0.4.0**: **Modo Vinilo Retro** a pantalla completa con disco giratorio 33⅓ RPM con inercia real, brazo animado, barra circular de progreso de punta a punta (270°) y scrubbing dual (anillo o girando la portada).
- **v0.5.0**: **Estudio de Apariencia** — separación total entre **6 Diseños reales de UI** (*Estudio Clásico, Barra Superior, Isla Flotante, Mesa de Estudio, Enfoque Canvas, Vinilo Retro*) y **8 Gamas de Colores** combinables, incluida **Camaleón (Portada)**.
- **v0.6.0 — v0.6.2**:
  - **Play Any Android** (`android/`, Kotlin + Jetpack Compose + Media3/ExoPlayer) con **Vinilo Retro táctil**, 4 layouts móviles, 8 paletas (incluida Camaleón), ecualizador, Canvas de video, **Widget de pantalla de inicio**, **selector de carpetas nativo** y filtro estricto de solo audio musical (sin WhatsApp ni videos).
  - **Windows PC**: menú personalizado estilo Steam en System Tray + **Jump List nativo** en la barra de tareas con instancia única por Named Pipe IPC.

- **v0.6.3 — Optimización profunda (PC + Android)**:
  - **PC (`play-any.exe`)**: reducido de **11,41 MB → 5,59 MB (-51%)** (`opt-level="z"`, Fat LTO, `codegen-units=1`, `panic="abort"`), menú Tray en carga *lazy* (sin proceso WebView2 secundario al arrancar), ticks de reproducción livianos sin clonar la cola entera, caché de `ffmpeg`/`yt-dlp`, `rAF` en 0% al pausar el vinilo y limpieza de CSS/JS legado.
  - **Android (`play-any-android.apk`)**: reducido de **2,75 MB → 2,01 MB (-27%)** (`resources.arsc` -94% filtrando idiomas `es`/`en`, reemplazo de `media3-ui` por `TextureView` nativo, eliminación de `coroutines-guava` y metadatos muertos), 0% GPU/VSync al pausar el vinilo, polling en reposo 6× menor, caché LRU de colores de portada y decodificación asíncrona con caché en el Widget.

- **v0.6.4 — Firma permanente + Auto-actualizador nativo en Android**:
  - Certificado de release propio (`play-any-release.jks`, RSA 2048 válido 25 años) sincronizado por **GitHub Actions Secrets** para que cada compilación local o en la nube firme con la misma identidad.
  - Descarga directa del APK dentro de la app con barra de progreso + `FileProvider` + disparo automático del instalador nativo de Android (conservando playlists, portadas y carpetas).

---

## Próximas versiones

### v0.7.0 — Sincronización Wi-Fi PC ↔ Android + Flyout Multimedia en Barra de Tareas
- **Flyout Reproductor Multimedia en Windows (clic en/derecho barra de tareas / bandeja)**:
  - Panel flotante compacto sobre el reloj/barra de tareas estilo reproductor multimedia moderno:
    - Cabecera con `< Reproductor multimedia` y botón **Fijar (Pin)** para dejarlo anclado en pantalla.
    - Fondo con gradiente ambiental extraído de la portada actual + portada grande a la izquierda y **Título / Artista / Álbum** a la derecha.
    - Barra de progreso interactiva (`0:00` / `-3:31`) y controles completos (**Aleatorio · Anterior · Play/Pausa · Siguiente · Repetir**).
    - Alternable con el menú estilo Steam de accesos rápidos y últimas 5 canciones.
- **Sincronización Wi-Fi local PC → Android (sin cables)**:
  - Servidor HTTP liviano en Play Any PC con autodetección UDP local / código QR.
  - Desde Play Any Android: explorar tu biblioteca de PC y bajar **canciones sueltas, playlists completas o "Sincronizar todo lo que me falta"** directo a `Music/PlayAny`, trayendo también **playlists, portadas personalizadas y videos Canvas (10s+)**.

### v0.8.0 — Experiencia Audiófila y Calidad de Vida (PC + Android)
- **Reproducción Gapless** (transición sin micro-pausa entre pistas en álbumes continuos / en vivo).
- **Temporizador de apagado (*Sleep Timer*)** en Android y PC (*15 / 30 / 60 min* o *al terminar esta canción*).
- **Controles en la miniatura de la barra de tareas de Windows (`ITaskbarList3`)**: botones nativos *Anterior / Play-Pausa / Siguiente* al pasar el mouse sobre el ícono en la barra de tareas.
- **Exportar / Importar Backup** (`.json` / `.m3u8`) de playlists, Me Gusta y portadas personalizadas.
- **PC**: abrir archivos `.opus`/`.flac`/`.mp3` directo con doble clic (*"Abrir con Play Any"*) + opción *Iniciar con Windows*.
- **Android**: Widget dual (**4×1 compacto** + **4×2 expandido** con barra de progreso y botón *Me gusta*) + Tile de ajustes rápidos + soporte básico de Android Auto.

### v1.0.0 — Lanzamiento Público y Distribución
- **Instalador oficial de Windows** (`.exe` NSIS / `.msi`) con accesos directos, asociación de formatos de audio y desinstalador limpio (además del `.exe` portable).
- **Landing page oficial (GitHub Pages)** con capturas interactivas de PC + Android, guía del combo con *Download Any* y botones de descarga conectados automáticamente al último Release de `Neflim/play-any`.

---

## Backlog (Pendientes de baja prioridad)
- **Letras sincronizadas (LRCLIB / archivos `.lrc`)** en vista lateral y pantalla completa (pospuesto por ahora hasta cerrar funciones principales).
- **Visualizador de espectro reactivo al audio** en modo *Mesa de Estudio* y *Modo Cine*.
