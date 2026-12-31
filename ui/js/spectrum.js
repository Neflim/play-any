// Visualizador de espectro de los modos Cine y Vinilo. Solo trabaja con la vista abierta, la
// ventana al frente y música sonando.
import { invoke } from "./backend.js";
import { state } from "./state.js";

const BANDS = 48;
const FRAME_MS = 33;

const levels = new Array(BANDS).fill(0);
let running = false;

export const spectrumHtml = () =>
  `<div class="spectrum" data-spectrum aria-hidden="true">${"<i></i>".repeat(BANDS)}</div>`;

const wanted = () =>
  (state.vinylMode || state.fullscreenCanvas) && !state.bgIdle && !document.hidden;

export async function syncSpectrum() {
  if (running || !wanted() || !state.playback.is_playing) return;
  running = true;
  try {
    // Al pausar sigue hasta que las barras terminan de bajar
    while (wanted() && (state.playback.is_playing || levels.some((l) => l > 0.01))) {
      const started = performance.now();
      const bands = state.playback.is_playing ? await invoke("get_spectrum") : [];
      for (let i = 0; i < BANDS; i++) {
        const target = (bands[i] || 0) / 255;
        // Sube enseguida y baja despacio, como los medidores de los equipos
        levels[i] += (target - levels[i]) * (target > levels[i] ? 0.65 : 0.16);
      }
      document.querySelectorAll(".open > [data-spectrum]").forEach((box) => {
        levels.forEach((level, i) => {
          box.children[i].style.transform = `scaleY(${Math.max(0.012, level).toFixed(3)})`;
        });
      });
      const rest = Math.max(4, FRAME_MS - (performance.now() - started));
      await new Promise((done) => setTimeout(done, rest));
    }
  } catch {
    // Sin motor de audio no hay nada que mostrar
  } finally {
    running = false;
  }
}
