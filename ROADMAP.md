# Play Any — Roadmap Oficial (PC + Android)

Reproductor de música nativo para **Opus** y **FLAC** en **Windows PC** (Rust + Tauri v2) y **Android** (Kotlin + Jetpack Compose + Media3), enfocado en ser liviano, rápido y sin opciones de más.

---

## Historial de versiones

- **v0.1.0 — v0.2.1**: Motor de audio puro en Rust (**Opus** 48 kHz + **FLAC** Hi-Res), UI moderna estilo Spotify, Canvas en loop (10s+) con recorte FFmpeg, integración con *Download Any*, SMTC compatible con *Mezcladora* y actualizador automático en 1 clic.
- **v0.3.0**: Ecualizador de 10 bandas, normalización, crossfade, portadas personalizadas + collage 2×2, selección múltiple, drag & drop, System Tray, Mini-reproductor (`Ctrl+M`), Discord Rich Presence, *Tu Resumen* y Descarga rápida.
- **v0.4.0**: **Modo Vinilo Retro** con disco giratorio 33⅓ RPM con inercia real, brazo animado, barra circular de punta a punta (270°) y scrubbing dual.
- **v0.5.0**: **Estudio de Apariencia** — 6 diseños reales de UI × 8 gamas de colores (incluida *Camaleón* reactiva a la portada).
- **v0.6.0 — v0.6.4**: **Play Any Android** (Vinilo Retro táctil, 4 layouts, 8 paletas, selector de carpetas nativo, filtro estricto anti-WhatsApp/videos, firma release permanente + auto-actualizador nativo en 1 toque), menú Tray + Jump List en Windows, y optimización profunda (**PC ~5,6 MB**, **Android ~2,0 MB**).
- **v1.0.0 — Lanzamiento Oficial (Completado)**:
  1. **Flyout Reproductor Multimedia flotante (PC)**: clic derecho en el ícono de la bandeja abre el reproductor flotante con gradiente ambiental de 2 tonos extraído de la portada, carátula grande, título/artista/álbum/códec, barra de progreso interactiva con tiempo transcurrido y restante (`-3:31`), controles completos (*Aleatorio · Anterior · Play/Pausa · Siguiente · Repetir*), botón **Pin** para dejarlo fijado y arrastrable encima de otras ventanas, y botón `<` para alternar con el menú rápido estilo Steam.
  2. **Botones en la miniatura de la barra de tareas de Windows (`ITaskbarList3`)**: controles nativos *Anterior · Play/Pausa · Siguiente* debajo de la vista previa al pasar el mouse sobre Play Any en la barra de tareas, con cambio de ícono Play/Pausa en vivo.
  3. **Widget 4×2 completo para Android**: widget redimensionable 4×2 con portada grande, códec, título/artista, botón *Me gusta*, barra de progreso con tiempos, controles de reproducción, vista previa nativa en el selector de widgets y botón **Agregar widget a mi pantalla** en 1 toque desde *Configuración*.
  4. **Instalador oficial de Windows (`Play-Any-1.0.0-Setup.exe`)**: instalador NSIS en español con accesos directos en Menú Inicio y Escritorio, cierre automático de instancias abiertas al actualizar y desinstalador limpio en Windows (publicado junto al `play-any.exe` portable y `play-any-android.apk` firmado).
- **v1.0.1**: Corrección de `WindowInsets` / barra de navegación de 3 botones en Android (`◀ ● ■`) para que los botones del sistema nunca tapen el contenido inferior, los controles ni los menús desplegables en ninguno de los 4 diseños.
- **v1.0.2**: Optimización profunda de CPU y GPU en PC (WebView2): eliminación de `backdrop-filter: blur(28px)` a pantalla completa en *Isla Flotante* / *Crimson* / barra superior, `eqBounce` por `transform: scaleY` sin reflow, `--audio-pulse` aislado del `:root` y **Modo Ahorro automático para juegos/segundo plano** (congela animaciones, Canvas y ticks cuando la ventana pierde foco o se minimiza a la bandeja).
- **v1.0.3**: Selección múltiple in-place sin saltos de scroll en PC (modal *Agregar canciones* con soporte `Shift+Clic`, vista *Todas las canciones* / playlists / artistas, barra lateral y cola mantienen exactamente la posición de scroll al elegir o agregar temas).
- **v1.0.4**: Audio sin cortes con el procesador exigido en PC: prioridad de audio de Windows, cola sin bloqueos entre decodificador y salida, unos 4 segundos de música preparada y reconexión automática de la salida en el mismo punto. La ventana deja de dibujar al minimizarla o cerrarla a la bandeja, y los Canvas en GIF se congelan cuando queda detrás de otra. Incluye un registro local de cortes (`registro-audio.jsonl`).
- **v1.0.5**: Widget de Android rehecho: 5 diseños que se adaptan al tamaño, portada sin deformar, *Me gusta* sincronizado con la app y botones que retoman la última canción aunque Android haya cerrado la app. **Videos en las canciones (Canvas) en el celu**: se unen solos desde una carpeta por nombre o ID de YouTube, se ven directo en el reproductor y se puede elegir qué parte se repite. En PC, botón *Exportar videos para el celu*.
- **v1.0.6**: **Descarga de playlists completas** en PC: muestra cuántas canciones trae y cuáles ya tenés, sigue si una falla, se puede cancelar o dejar en segundo plano y crea la misma playlist en Play Any. Completa el Canvas de las canciones que ya tenías y descarta los videos que son solo la tapa quieta. Opción **Dejar los videos listos para el celu**, que guarda los Canvas en la carpeta *Canvas* de tu música.
- **v1.0.7**: El Canvas automático busca el **videoclip oficial** cuando la canción es solo audio (la tapa quieta de YouTube Music). Las playlists bajan de a 3 canciones a la vez y solo el tramo del video que se usa. Al terminar informa cuántas quedaron sin videoclip y el motivo de las que fallaron. Limpieza de código repetido en PC y Android.
- **v1.0.8**: **Aleatorio de verdad**: mezcla la lista una vez y pasa por todas las canciones antes de repetir. *A continuación*, *Anterior* y *Reproducir a continuación* respetan ese orden, y al apagarlo vuelve el original. En Android el aleatorio ya no deja canciones sin sonar.
- **v1.0.9**: Las canciones con tildes y eñes ya no figuran como fallidas al descargarlas. Antes de bajar una playlist se revisa la carpeta, para no repetir lo que ya está. El Canvas automático acepta videos en vivo si están en el canal del artista y no hay un videoclip normal.
- **v2.0.0** (PC):
  1. **Sonido**: el limitador pasa a actuar después del volumen, el ecualizador deja margen para no distorsionar, el volumen parejo es una ganancia fija por canción (antes subía y bajaba dentro del tema) y el conversor de frecuencia es un filtro sinc de verdad.
  2. **Transiciones**: temas pegados sin pausa, silencios de las puntas salteados y la última canción de la cola ya no se corta con el crossfade activado.
  3. **Letras sincronizadas** en el panel y en los modos Cine y Vinilo.
  4. **Diseño**: espectro en vivo, portadas cuadradas y *Camaleón* con el color que más se ve en la tapa.
  5. **Playlists de a 5 canciones** a la vez, que se cortan solas si YouTube frena las descargas.
  6. **Código**: controles, ventanas y utilidades repetidas unificadas, y lo que no se usaba, afuera.
