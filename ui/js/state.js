import { Icons } from "./icons.js";

// Reactive central state for Play Any
export const state = {
  library: {
    tracks: [],
    artists: [],
    albums: [],
    playlists: [],
    folders: [],
    download_any_detected: false,
    download_any_running: false,
    download_any_output_dir: null,
    download_any_audio_format: null,
    preferred_download_any_format: null,
    ffmpeg_available: false,
    ffmpeg_path: null,
    ytdlp_available: false,
    media_base_url: "http://media.localhost",
    app_version: "",
  },
  config: {
    folders: [],
    sync_download_any_folder: true,
    auto_match_canvas_by_id: true,
    canvas_in_music_folder: false,
    preferred_download_any_format: null,
    ui_layout: "spotify",
    ui_palette: "emerald",
    auto_check_updates: true,
    volume: 0.72,
    muted: false,
    shuffle: false,
    repeat_mode: "off",
    show_canvas_panel: true,
    eq_enabled: false,
    eq_preset: "flat",
    eq_bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    loudness_normalize: false,
    crossfade_secs: 0,
    skip_silence: true,
    online_lyrics: true,
    minimize_to_tray: false,
    discord_rpc_enabled: true,
  },
  playback: {
    seq: 0,
    track_id: null,
    is_playing: false,
    position_secs: 0,
    duration_secs: 0,
    volume: 0.72,
    muted: false,
    shuffle: false,
    repeat_mode: "off",
    queue: [],
    queue_index: null,
    rms_left: 0,
    rms_right: 0,
    sample_rate: 48000,
    codec_active: null,
  },
  /** Momento en que llegó el último aviso de reproducción. */
  playbackAt: 0,
  bgIdle: false,
  updateInfo: null,
  updateChecking: false,
  updateInstalling: false,
  updateProgress: null,
  tracksById: new Map(),
  view: { type: "home", param: null },
  history: [],
  historyIndex: -1,
  searchQuery: "",
  formatFilter: "ALL", // ALL | OPUS | FLAC | CANVAS
  rightDrawerMode: "canvas", // canvas | queue | hidden
  fullscreenCanvas: false,
  vinylMode: false,
  miniPlayer: false,
  // v0.3.0 Multi-select & Sorting
  selectMode: false,
  selectedTrackIds: new Set(),
  lastSelectedId: null,
  sortBy: "default", // default | title | artist | album | codec | duration
  sortDir: "asc", // asc | desc
  // Quick download live state
  downloading: false,
  downloadProgress: null,
};

export function setLibrary(snapshot) {
  state.library = snapshot;
  state.tracksById = new Map();
  for (const t of snapshot.tracks) {
    state.tracksById.set(t.id, t);
  }
}

/** Los avisos periódicos vienen sin la cola: se conserva la que ya estaba. */
export function setPlayback(status) {
  state.playback = { ...status, queue: status.queue || state.playback.queue };
  state.playbackAt = performance.now();
}

export function getTrack(id) {
  return id ? state.tracksById.get(id) || null : null;
}

export function getCurrentTrack() {
  return getTrack(state.playback.track_id);
}

export function mediaUrl(relPath) {
  if (!relPath) return null;
  if (relPath.startsWith("http://") || relPath.startsWith("https://") || relPath.startsWith("media://")) {
    return relPath;
  }
  const base = (state.library.media_base_url || "http://media.localhost").replace(/\/+$/, "");
  return `${base}${relPath.startsWith("/") ? relPath : `/${relPath}`}`;
}

export function coverHtml(coverRel, icon = Icons.music) {
  return coverRel
    ? `<img src="${mediaUrl(coverRel)}" loading="lazy" alt="" />`
    : `<div class="art-placeholder">${icon}</div>`;
}

/** Cambia cuando cambia algo de la canción que se ve en pantalla. */
export function trackKey(track) {
  if (!track) return "";
  const { id, liked, title, artist, album, cover_url, canvas_url } = track;
  return JSON.stringify([id, liked, title, artist, album, cover_url, canvas_url]);
}

export const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;

export function formatTime(secs) {
  if (!Number.isFinite(secs) || secs < 0) return "0:00";
  const total = Math.floor(secs);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) {
    return `${h}:${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  }
  return `${m}:${String(s).padStart(2, "0")}`;
}

export function formatTotalDuration(secs) {
  if (!Number.isFinite(secs) || secs <= 0) return "0 min";
  const totalMin = Math.round(secs / 60);
  if (totalMin < 60) return `${totalMin} min`;
  const h = Math.floor(totalMin / 60);
  const m = totalMin % 60;
  return m > 0 ? `${h} h ${m} min` : `${h} h`;
}

export function formatBytes(bytes) {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let idx = 0;
  let val = bytes;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return `${val.toFixed(idx >= 2 ? 1 : 0)} ${units[idx]}`;
}

export function escapeHtml(str) {
  if (str == null) return "";
  return String(str)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

export function codecClass(codec) {
  const c = (codec || "").toUpperCase();
  if (c === "FLAC") return "badge-flac";
  if (c === "OPUS") return "badge-opus";
  if (c === "WAV" || c === "AIFF") return "badge-lossless";
  return "badge-std";
}

export function getFilteredTracks(tracks) {
  let list = tracks;
  if (state.formatFilter === "OPUS") {
    list = list.filter((t) => t.codec === "OPUS");
  } else if (state.formatFilter === "FLAC") {
    list = list.filter((t) => t.codec === "FLAC");
  } else if (state.formatFilter === "CANVAS") {
    list = list.filter((t) => Boolean(t.canvas_url));
  }
  const q = state.searchQuery.trim().toLowerCase();
  if (q) {
    list = list.filter(
      (t) =>
        t.title.toLowerCase().includes(q) ||
        t.artist.toLowerCase().includes(q) ||
        t.album.toLowerCase().includes(q) ||
        t.codec.toLowerCase().includes(q)
    );
  }
  return list;
}

export function navigate(type, param = null, pushHistory = true) {
  if (pushHistory) {
    state.history = state.history.slice(0, state.historyIndex + 1);
    state.history.push({ type, param });
    state.historyIndex = state.history.length - 1;
  }
  state.view = { type, param };
}

export function canGoBack() {
  return state.historyIndex > 0;
}

export function canGoForward() {
  return state.historyIndex >= 0 && state.historyIndex < state.history.length - 1;
}

export function goBack() {
  if (!canGoBack()) return false;
  state.historyIndex -= 1;
  state.view = { ...state.history[state.historyIndex] };
  return true;
}

export function goForward() {
  if (!canGoForward()) return false;
  state.historyIndex += 1;
  state.view = { ...state.history[state.historyIndex] };
  return true;
}

/** Fila de configuración: título, descripción y un control a la derecha (interruptor por defecto). */
export function toggleRow({ id, on, title, desc, control, disabled = false }) {
  return `
    <div class="toggle-row">
      <div>
        <div style="font-size:13px;font-weight:700;">${title}</div>
        <div style="font-size:12px;color:var(--text-secondary);">${desc}</div>
      </div>
      ${control || `<button id="${id}" class="switch ${on ? "on" : ""}" role="switch" aria-checked="${Boolean(on)}" aria-label="${title}" ${disabled ? "disabled" : ""}></button>`}
    </div>`;
}

/** Ancho de una barra de progreso; nunca queda vacía, para que se note que arrancó. */
export function progressWidth(percent) {
  return `${Math.min(100, Math.max(2, percent))}%`;
}

/** Copia mezclada de la lista (Fisher-Yates), con todas las posiciones igual de probables. */
export function shuffled(list) {
  const out = [...list];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(Math.random() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}
