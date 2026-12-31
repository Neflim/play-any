// Letra de la canción actual. La muestran a la vez el panel, el modo Cine y el Vinilo:
// cualquier elemento con `data-lyrics` se completa y se mueve solo.
import { invoke } from "./backend.js";
import { livePosition } from "./controls.js";
import { state, getCurrentTrack, escapeHtml } from "./state.js";

/** Después de mover la letra a mano, cuánto espera para volver a seguir la canción. */
const FOLLOW_AGAIN_MS = 4000;

let song = { trackId: null, status: "none", lines: [], timed: false };
let nextLineTimer = null;

const MESSAGES = {
  loading: "Buscando la letra...",
  missing: "No encontramos la letra de esta canción.",
  instrumental: "Instrumental",
  error: "No se pudo buscar la letra. Revisá la conexión.",
};

async function load(trackId) {
  song = { trackId, status: "loading", lines: [], timed: false };
  let next;
  try {
    const { synced, plain, instrumental } = await invoke("get_lyrics", { trackId });
    const timed = synced.length > 0;
    const lines = timed ? synced : plain.split("\n").map((text) => ({ text }));
    const status = timed || plain ? "ready" : instrumental ? "instrumental" : "missing";
    next = { trackId, status, lines, timed };
  } catch {
    next = { trackId, status: "error", lines: [], timed: false };
  }
  if (song.trackId !== trackId) return;
  song = next;
  syncLyrics();
}

/** Vuelve a buscarla, por ejemplo si se corrigió el nombre de la canción. */
export function forgetLyrics() {
  song.trackId = null;
}

function fill(box) {
  const shown = `${song.trackId}|${song.status}`;
  if (box.dataset.shown === shown) return;
  box.dataset.shown = shown;
  box.dataset.line = "";
  box.dataset.status = song.status;
  box.classList.toggle("timed", song.timed);
  box.innerHTML =
    song.status === "ready"
      ? song.lines
          .map((l, i) => `<p data-line-index="${i}">${escapeHtml(l.text) || "♪"}</p>`)
          .join("")
      : `<div class="lyrics-note">${MESSAGES[song.status] || ""}</div>`;
  box.scrollTop = 0;
}

function highlight(box, index) {
  if (box.dataset.line === String(index)) return;
  box.dataset.line = String(index);
  box.querySelector("p.now")?.classList.remove("now");
  const line = box.children[index];
  line?.classList.add("now");
  if (performance.now() - Number(box.dataset.touchedAt || -Infinity) < FOLLOW_AGAIN_MS) return;
  const top = line ? line.offsetTop - (box.clientHeight - line.offsetHeight) / 2 : 0;
  box.scrollTo({ top, behavior: "smooth" });
}

/** Prepara los elementos recién dibujados: clic en una línea = ir a ese momento. */
export function bindLyrics(root, callbacks) {
  root.querySelectorAll("[data-lyrics]").forEach((box) => {
    box.addEventListener("click", (e) => {
      const line = song.lines[e.target.closest("[data-line-index]")?.dataset.lineIndex];
      if (song.timed && line) callbacks.seekTo(line.secs);
    });
    box.addEventListener("wheel", () => (box.dataset.touchedAt = performance.now()), {
      passive: true,
    });
  });
}

export function syncLyrics() {
  clearTimeout(nextLineTimer);
  const boxes = document.querySelectorAll("[data-lyrics]");
  if (!boxes.length || state.bgIdle) return;
  const trackId = getCurrentTrack()?.id || null;
  if (trackId && song.trackId !== trackId) load(trackId);
  boxes.forEach(fill);
  if (!song.timed) return;

  const now = livePosition();
  const next = song.lines.findIndex((l) => l.secs > now);
  const index = (next < 0 ? song.lines.length : next) - 1;
  boxes.forEach((box) => highlight(box, index));
  // La próxima línea entra en su momento justo, sin esperar al próximo aviso
  const wait = next < 0 ? Infinity : song.lines[next].secs - now;
  if (state.playback.is_playing && wait < 1) {
    nextLineTimer = setTimeout(syncLyrics, wait * 1000 + 5);
  }
}
