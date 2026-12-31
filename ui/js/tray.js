// Ventana que se abre con clic derecho en la bandeja: reproductor chico y accesos rápidos.
import { UI_PALETTES } from "./appearance.js";
import { invoke, listen } from "./backend.js";
import { coverPixels, updateAmbientFromCover } from "./colors.js";
import { bindTransport, syncTransport } from "./controls.js";
import { Icons } from "./icons.js";
import { state, setPlayback, coverHtml, mediaUrl, escapeHtml } from "./state.js";

const PIN = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17v5"/><path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/></svg>`;

const MENU = [
  ["home", "Inicio"],
  ["songs", "Biblioteca"],
  ["liked", "Tus Me Gusta"],
  ["stats", "Tu Resumen"],
  null,
  ["vinyl", "Modo Vinilo Retro"],
  ["mini", "Mini-reproductor"],
  ["settings", "Configuración"],
  null,
  ["quit", "Salir de Play Any"],
];

const root = document.getElementById("view-root");
const pinButton = document.getElementById("btn-pin");
const modeButton = document.getElementById("btn-mode-switch");
const style = document.documentElement.style;

let mode = "player"; // "player" | "menu"
let data = null;
let shownTrack = null;
let shownCover = null;

const runAction = (action, trackId = null) => invoke("tray_menu_action", { action, trackId });

const transport = {
  togglePlayPause: () => runAction("toggle"),
  prevTrack: () => runAction("prev"),
  nextTrack: () => runAction("next"),
  toggleShuffle: () => runAction("shuffle"),
  cycleRepeat: () => runAction("repeat"),
  seekTo: (positionSecs) => invoke("seek_to", { positionSecs }),
};

/** Fondo de dos tonos: el promedio de la mitad de arriba y el de la de abajo de la portada. */
async function updateGradient(url) {
  if (url === shownCover) return;
  shownCover = url;
  let halves = ["#1a2433", "#103b31"];
  try {
    const size = 16;
    const pixels = url ? await coverPixels(url, size) : [];
    const sums = [[0, 0, 0, 0], [0, 0, 0, 0]];
    for (let i = 0; i < pixels.length; i += 4) {
      const cell = i / 4;
      const sum = sums[Math.floor(cell / size) + (cell % size) < size ? 0 : 1];
      for (let c = 0; c < 3; c++) sum[c] += pixels[i + c];
      sum[3]++;
    }
    const dark = (v) => Math.round(Math.min(110, Math.max(18, v * 0.55)));
    if (url) halves = sums.map(([r, g, b, n]) => `rgb(${[r, g, b].map((v) => dark(v / n))})`);
  } catch {
    // Sin portada legible queda el fondo de siempre
  }
  if (url !== shownCover) return;
  style.setProperty("--grad-a", halves[0]);
  style.setProperty("--grad-b", halves[1]);
}

function renderHeader() {
  const inPlayer = mode === "player";
  modeButton.innerHTML = Icons.chevronLeft;
  modeButton.title = inPlayer ? "Ver accesos rápidos y últimas canciones" : "Volver al reproductor";
  document.getElementById("header-title").textContent = inPlayer
    ? "Reproductor multimedia"
    : "Play Any · Accesos rápidos";
  pinButton.innerHTML = PIN;
  pinButton.classList.toggle("pinned", data.pinned);
  pinButton.title = data.pinned ? "Desfijar reproductor" : "Fijar siempre encima";
}

function renderPlayer() {
  const track = data.current_track;
  const key = `${track?.id}|${track?.cover_url}`;
  updateGradient(mediaUrl(track?.cover_url));
  if (key !== shownTrack) {
    shownTrack = key;
    root.className = "player-view";
    root.innerHTML = `
      <div class="hero-stage">
        <div class="hero-cover" data-act="home" title="Abrir Play Any">${coverHtml(track?.cover_url)}</div>
        <div class="hero-meta">
          <div class="hero-title" data-act="home" title="Abrir Play Any">${escapeHtml(track?.title ?? "Sin reproducción")}</div>
          <div class="hero-artist">${escapeHtml(track?.artist ?? "Elegí una canción")}</div>
          <div class="hero-album">${escapeHtml(track?.album ?? "Play Any · Opus & FLAC")}</div>
          ${track ? `<span class="hero-badge">${escapeHtml(track.codec)}</span>` : ""}
        </div>
      </div>
      <div class="controls-deck">
        <div class="seek-row">
          <span class="time-txt" id="fly-time-cur"></span>
          <input id="fly-seek" class="range-slider" type="range" min="0" max="1000" value="0" />
          <span class="time-txt right" id="fly-time-rem"></span>
        </div>
        <div class="transport-row">
          <button class="t-btn" id="fly-shuffle" title="Aleatorio">${Icons.shuffle}</button>
          <button class="t-btn main-ctrl" id="fly-prev" title="Anterior">${Icons.prev}</button>
          <button class="t-btn play-main" id="fly-play" title="Reproducir / Pausar"></button>
          <button class="t-btn main-ctrl" id="fly-next" title="Siguiente">${Icons.next}</button>
          <button class="t-btn" id="fly-repeat"></button>
        </div>
      </div>`;
    bindTransport("fly", transport);
  }
  syncTransport("fly");
}

function renderMenu() {
  shownTrack = null;
  root.className = "menu-view";
  const recent = data.recent_tracks.map(
    (t) => `
      <button class="menu-item ${data.current_track?.id === t.id ? "playing" : ""}" data-play-track="${escapeHtml(t.id)}" title="${escapeHtml(t.title)} — ${escapeHtml(t.artist)}">
        <span class="track-thumb">${coverHtml(t.cover_url)}</span>
        <span class="track-label">${escapeHtml(t.title)}</span>
        <span class="menu-badge">${escapeHtml(t.codec)}</span>
      </button>`
  );
  const separator = `<div class="menu-sep"></div>`;
  const items = MENU.map((item) =>
    item ? `<button class="menu-item" data-act="${item[0]}">${item[1]}</button>` : separator
  );
  root.innerHTML = [...recent, recent.length ? separator : "", ...items].join("");
}

function render() {
  if (!data) return;
  renderHeader();
  if (mode === "player") renderPlayer();
  else renderMenu();
}

function setMode(next) {
  mode = next;
  render();
}

async function loadData() {
  data = await invoke("get_tray_menu_data");
  state.library.media_base_url = data.media_base_url;
  setPlayback({ ...data, track_id: data.current_track?.id ?? null });
  const palette = UI_PALETTES.find((p) => p.id === data.ui_palette);
  style.setProperty("--accent", palette?.isAdaptive ? "var(--dyn-accent, #1ed760)" : palette?.swatches[2]);
  updateAmbientFromCover(mediaUrl(data.current_track?.cover_url));
  render();
}

root.addEventListener("click", (e) => {
  const trackId = e.target.closest("[data-play-track]")?.dataset.playTrack;
  const action = e.target.closest("[data-act]")?.dataset.act;
  if (trackId) {
    runAction("play_track", trackId);
    setMode("player");
  } else if (action) {
    runAction(action);
  }
});

modeButton.addEventListener("click", () => setMode(mode === "player" ? "menu" : "player"));

pinButton.addEventListener("click", async () => {
  data.pinned = await invoke("set_tray_pinned", { pinned: !data.pinned });
  renderHeader();
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") runAction("hide");
});

listen("tray-menu-refresh", loadData);
listen("playback-tick", ({ payload }) => {
  if (document.hidden || !data || mode !== "player") return;
  if ((data.current_track?.id ?? null) !== (payload.track_id ?? null)) {
    loadData();
    return;
  }
  setPlayback(payload);
  syncTransport("fly");
});

loadData();
