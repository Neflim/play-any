import { Icons } from "./icons.js";
import {
  state,
  getTrack,
  getCurrentTrack,
  mediaUrl,
  formatTime,
  formatBytes,
  escapeHtml,
  codecClass,
} from "./state.js";

const colorCache = new Map();
let lastRenderedCanvasKey = "";
let lastCinemaTrackKey = "";
let lastCinemaPlayState = null;

// Extracts a vibrant ambient color from the current track's album cover (just like Spotify Desktop!)
export function updateAmbientFromCover(coverRelUrl) {
  if (!coverRelUrl) {
    applyAmbient([30, 215, 96]);
    return;
  }
  if (colorCache.has(coverRelUrl)) {
    applyAmbient(colorCache.get(coverRelUrl));
    return;
  }
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.onload = () => {
    try {
      const c = document.createElement("canvas");
      c.width = 24;
      c.height = 24;
      const ctx = c.getContext("2d");
      ctx.drawImage(img, 0, 0, 24, 24);
      const data = ctx.getImageData(0, 0, 24, 24).data;
      let bestR = 30, bestG = 215, bestB = 96;
      let bestScore = -1;
      for (let i = 0; i < data.length; i += 4) {
        const r = data[i], g = data[i + 1], b = data[i + 2];
        const max = Math.max(r, g, b);
        const min = Math.min(r, g, b);
        const sat = max === 0 ? 0 : (max - min) / max;
        const lum = (0.299 * r + 0.587 * g + 0.114 * b) / 255;
        if (lum < 0.14 || lum > 0.88) continue;
        const score = sat * 1.6 + (1 - Math.abs(lum - 0.5)) * 0.5;
        if (score > bestScore) {
          bestScore = score;
          bestR = r;
          bestG = g;
          bestB = b;
        }
      }
      const rgb = [bestR, bestG, bestB];
      colorCache.set(coverRelUrl, rgb);
      applyAmbient(rgb);
    } catch {
      applyAmbient([30, 215, 96]);
    }
  };
  img.onerror = () => applyAmbient([30, 215, 96]);
  img.src = mediaUrl(coverRelUrl);
}

function rgbToHsl(r, g, b) {
  r /= 255;
  g /= 255;
  b /= 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === r) h = (g - b) / d + (g < b ? 6 : 0);
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  return [h * 60, s, l];
}

function hslToRgb(h, s, l) {
  h = ((h % 360) + 360) % 360;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  let r = 0, g = 0, b = 0;
  if (h < 60) [r, g, b] = [c, x, 0];
  else if (h < 120) [r, g, b] = [x, c, 0];
  else if (h < 180) [r, g, b] = [0, c, x];
  else if (h < 240) [r, g, b] = [0, x, c];
  else if (h < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  return [
    Math.round((r + m) * 255),
    Math.round((g + m) * 255),
    Math.round((b + m) * 255),
  ];
}

function applyAmbient([r, g, b]) {
  state.accentRgb = [r, g, b];
  const root = document.documentElement.style;
  root.setProperty("--ambient-r", String(r));
  root.setProperty("--ambient-g", String(g));
  root.setProperty("--ambient-b", String(b));

  // Build harmonious high-contrast dynamic palette tokens for "Camaleón (Portada)"
  const [h, s, l] = rgbToHsl(r, g, b);
  const isMono = s < 0.08;
  const accS = isMono ? 0.1 : Math.min(0.9, Math.max(0.58, s * 1.15));
  const accL = isMono ? 0.76 : Math.min(0.66, Math.max(0.54, l));
  const [ar, ag, ab] = hslToRgb(h, accS, accL);
  const [hr, hg, hb] = hslToRgb(h, accS, Math.min(0.78, accL + 0.08));
  const [sr, sg, sb] = hslToRgb(h + 28, accS, Math.min(0.76, accL + 0.08));
  const lum = (0.299 * ar + 0.587 * ag + 0.114 * ab) / 255;

  const bgS = isMono ? 4 : Math.round(Math.min(30, s * 46));
  const hRound = Math.round(h);
  root.setProperty("--dyn-accent", `rgb(${ar}, ${ag}, ${ab})`);
  root.setProperty("--dyn-accent-hover", `rgb(${hr}, ${hg}, ${hb})`);
  root.setProperty("--dyn-accent-dim", `rgba(${ar}, ${ag}, ${ab}, 0.17)`);
  root.setProperty("--dyn-on-accent", lum > 0.46 ? "#07090b" : "#ffffff");
  root.setProperty("--dyn-bg-root", `hsl(${hRound}, ${bgS}%, 4%)`);
  root.setProperty("--dyn-bg-panel", `hsl(${hRound}, ${bgS}%, 8.5%)`);
  root.setProperty("--dyn-bg-elevated", `hsl(${hRound}, ${bgS}%, 12.5%)`);
  root.setProperty(
    "--dyn-brand-grad",
    `linear-gradient(135deg, rgb(${ar}, ${ag}, ${ab}) 0%, rgb(${sr}, ${sg}, ${sb}) 100%)`
  );
  root.setProperty("--dyn-arc-end", `rgb(${sr}, ${sg}, ${sb})`);
}

function isGifUrl(url) {
  return Boolean(url) && /\.gif(\?|$)/i.test(url);
}

// Los GIF no se pueden pausar: con la ventana en segundo plano se muestra un cuadro fijo.
function syncCanvasGifPlayback() {
  document.querySelectorAll("img[data-canvas-gif]").forEach((img) => {
    const next = img.nextElementSibling;
    const still = next?.matches("canvas[data-gif-still]") ? next : null;
    if (!state.bgIdle) {
      if (still) {
        still.remove();
        img.style.display = "";
      }
      return;
    }
    if (still) return;
    if (!img.complete || !img.naturalWidth) {
      img.addEventListener("load", syncCanvasGifPlayback, { once: true });
      return;
    }
    const frame = document.createElement("canvas");
    frame.width = img.naturalWidth;
    frame.height = img.naturalHeight;
    frame.className = img.className;
    frame.dataset.gifStill = "";
    frame.getContext("2d").drawImage(img, 0, 0);
    img.after(frame);
    img.style.display = "none";
  });
}

export function syncCanvasVideoPlayback() {
  syncCanvasGifPlayback();
  const playing = state.playback.is_playing && !state.bgIdle;
  document.querySelectorAll("video[data-canvas-video]").forEach((vid) => {
    if (playing) {
      if (vid.paused) vid.play().catch(() => {});
    } else {
      if (!vid.paused) vid.pause();
    }
  });
  document.querySelectorAll(".mini-vinyl-disc").forEach((el) => {
    el.classList.toggle("spinning", Boolean(playing));
  });
}

// Renders the right-side "Ahora suena" panel (Spotify Canvas + Audio Specs + Up Next)
export function renderNowPlayingCanvas(container, callbacks, force = false) {
  const track = getCurrentTrack();
  const nextIdx =
    state.playback.queue_index != null ? state.playback.queue_index + 1 : 0;
  const nextTrack =
    state.playback.queue[nextIdx] ? getTrack(state.playback.queue[nextIdx]) : null;

  const renderKey = track
    ? `${track.id}|${track.canvas_url || ""}|${track.liked}|${track.title}|${track.artist}|${nextTrack?.id || ""}|${state.config.ui_layout}`
    : "EMPTY";

  if (!force && renderKey === lastRenderedCanvasKey) {
    syncCanvasVideoPlayback();
    return;
  }
  lastRenderedCanvasKey = renderKey;

  if (!track) {
    container.innerHTML = `
      <div class="canvas-stage" style="justify-content:center;align-items:center;text-align:center;padding:24px;">
        <div class="empty-icon" style="margin-bottom:12px;">${Icons.canvas}</div>
        <div style="font-size:16px;font-weight:800;margin-bottom:6px;">Canvas de reproducción</div>
        <div style="font-size:12.5px;color:var(--text-secondary);line-height:1.5;">
          Reproducí una canción para ver su portada dinámica o un loop de video de 10+ segundos estilo Spotify.
        </div>
      </div>
    `;
    return;
  }

  const coverSrc = mediaUrl(track.cover_url);
  const canvasSrc = mediaUrl(track.canvas_url);
  const hasCanvas = Boolean(canvasSrc);
  const canvasIsGif = hasCanvas && isGifUrl(track.canvas_path || track.canvas_url);
  const isVinylTheme = state.config.ui_layout === "vinyl-retro";

  let mediaLayer = "";
  if (isVinylTheme && !hasCanvas) {
    mediaLayer = `
      ${coverSrc ? `<div class="canvas-ambient-bg" style="background-image:url('${coverSrc}')"></div>` : ""}
      <div class="mini-vinyl-stage" id="side-vinyl-open" title="Abrir reproductor Vinilo grande (V)">
        <div class="mini-vinyl-disc ${state.playback.is_playing ? "spinning" : ""}">
          <div class="vinyl-grooves"></div>
          <div class="mini-vinyl-label">
            ${coverSrc ? `<img src="${coverSrc}" alt="${escapeHtml(track.title)}" />` : `<div class="art-placeholder">${Icons.music}</div>`}
          </div>
          <div class="vinyl-spindle" style="width:12px;height:12px;"></div>
        </div>
      </div>
    `;
  } else if (hasCanvas) {
    if (canvasIsGif) {
      mediaLayer = `<img class="canvas-img-el" data-canvas-gif src="${canvasSrc}" alt="Canvas" />`;
    } else {
      mediaLayer = `<video class="canvas-video-el" data-canvas-video src="${canvasSrc}" autoplay muted loop playsinline></video>`;
    }
  } else {
    mediaLayer = `
      ${coverSrc ? `<div class="canvas-ambient-bg" style="background-image:url('${coverSrc}')"></div>` : ""}
      <div class="canvas-center-art">
        ${coverSrc ? `<img src="${coverSrc}" alt="${escapeHtml(track.title)}" />` : `<div class="art-placeholder">${Icons.music}</div>`}
      </div>
    `;
  }

  const canvasBadgeText = isVinylTheme && !hasCanvas
    ? "Vinilo · 33⅓ RPM"
    : hasCanvas
      ? track.canvas_is_auto
        ? "Canvas · Auto (Download Any)"
        : "Canvas · Loop"
      : "Modo Ambiente";

  const srText = track.sample_rate
    ? `${(track.sample_rate / 1000).toFixed(track.sample_rate % 1000 === 0 ? 0 : 1)} kHz`
    : "48 kHz";
  const brText = track.bitrate_kbps
    ? `${track.bitrate_kbps} kbps`
    : track.is_lossless
      ? "Sin pérdida"
      : "VBR";
  const depthText = track.bit_depth ? `${track.bit_depth}-bit` : track.codec === "OPUS" ? "Float 32-bit" : "16-bit";

  container.innerHTML = `
    <div class="canvas-stage" id="active-canvas-stage">
      ${mediaLayer}
      <div class="canvas-vignette"></div>

      <div class="canvas-top-bar">
        <span class="canvas-pill">
          <span class="canvas-pill-dot"></span>
          ${canvasBadgeText}
        </span>
        <div class="canvas-top-actions">
          <button class="glass-icon-btn" id="canvas-edit-btn" title="Configurar / Recortar Canvas (10s+)">
            ${Icons.scissors}
          </button>
          <button class="glass-icon-btn" id="canvas-more-btn" title="Más opciones de esta canción">
            ${Icons.more}
          </button>
          <button class="glass-icon-btn" id="canvas-cinema-btn" title="Pantalla completa (F)">
            ${Icons.expand}
          </button>
        </div>
      </div>

      <div class="canvas-bottom-overlay">
        <div class="canvas-track-row">
          <div style="min-width:0;">
            <div class="canvas-track-title">${escapeHtml(track.title)}</div>
            <div class="canvas-track-artist" id="canvas-artist-link">${escapeHtml(track.artist)}</div>
          </div>
          <button class="glass-icon-btn ${track.liked ? "liked" : ""}" id="canvas-like-btn" title="Me gusta" style="${track.liked ? "color:var(--accent);" : ""}">
            ${track.liked ? Icons.heartFilled : Icons.heart}
          </button>
        </div>

        <div class="canvas-cta-row">
          <span class="codec-badge ${codecClass(track.codec)}">${escapeHtml(track.quality_badge)}</span>
          <button class="canvas-action-pill" id="canvas-add-pl-btn" title="Añadir a una playlist">
            ${Icons.plus}
            <span>Playlist</span>
          </button>
          <button class="canvas-action-pill" id="canvas-cta-btn">
            ${Icons.canvas}
            <span>${hasCanvas ? "Canvas" : "+ Canvas (10s+)"}</span>
          </button>
        </div>
      </div>
    </div>

    <div class="info-card">
      <div class="info-card-title">
        <span>Motor de audio Rust</span>
        <span class="codec-badge ${codecClass(track.codec)}">${escapeHtml(track.codec)}</span>
      </div>
      <div class="spec-grid">
        <div class="spec-item">
          <div class="spec-label">Bitrate</div>
          <div class="spec-val">${escapeHtml(brText)}</div>
        </div>
        <div class="spec-item">
          <div class="spec-label">Frecuencia</div>
          <div class="spec-val">${escapeHtml(srText)}</div>
        </div>
        <div class="spec-item">
          <div class="spec-label">Profundidad</div>
          <div class="spec-val">${escapeHtml(depthText)}</div>
        </div>
        <div class="spec-item">
          <div class="spec-label">Tamaño</div>
          <div class="spec-val">${formatBytes(track.file_size_bytes)}</div>
        </div>
      </div>
    </div>

    ${
      nextTrack
        ? `
      <div class="info-card">
        <div class="info-card-title">
          <span>A continuación</span>
          <button class="section-link" id="btn-open-queue-from-canvas" style="font-size:11px;">Ver cola</button>
        </div>
        <div class="queue-item" id="up-next-card" style="padding:4px 2px;">
          <div class="track-thumb">
            ${
              nextTrack.cover_url
                ? `<img src="${mediaUrl(nextTrack.cover_url)}" alt="" />`
                : Icons.music
            }
          </div>
          <div class="tile-meta">
            <div class="tile-title">${escapeHtml(nextTrack.title)}</div>
            <div class="tile-sub">${escapeHtml(nextTrack.artist)}</div>
          </div>
        </div>
      </div>
    `
        : ""
    }
  `;

  container.querySelector("#side-vinyl-open")?.addEventListener("click", () => callbacks.toggleVinylMode(true));
  container.querySelector("#canvas-edit-btn")?.addEventListener("click", () => callbacks.openCanvasStudio(track.id));
  container.querySelector("#canvas-cta-btn")?.addEventListener("click", () => callbacks.openCanvasStudio(track.id));
  container.querySelector("#canvas-add-pl-btn")?.addEventListener("click", (e) => {
    e.stopPropagation();
    const rect = e.currentTarget.getBoundingClientRect();
    callbacks.openPlaylistPicker(track.id, rect.left - 80, rect.top - 180);
  });
  container.querySelector("#canvas-more-btn")?.addEventListener("click", (e) => {
    e.stopPropagation();
    const rect = e.currentTarget.getBoundingClientRect();
    callbacks.openTrackContextMenu(track.id, rect.left - 190, rect.bottom + 6, null);
  });
  container.querySelector("#active-canvas-stage")?.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    callbacks.openTrackContextMenu(track.id, e.clientX, e.clientY, null);
  });
  container.querySelector("#canvas-cinema-btn")?.addEventListener("click", () => callbacks.toggleCinema(true));
  container.querySelector("#canvas-like-btn")?.addEventListener("click", () => callbacks.toggleLike(track.id));
  container.querySelector("#canvas-artist-link")?.addEventListener("click", () => callbacks.openArtist(track.artist));
  container.querySelector("#btn-open-queue-from-canvas")?.addEventListener("click", () => callbacks.switchRightTab("queue"));
  container.querySelector("#up-next-card")?.addEventListener("click", () => {
    if (nextTrack) callbacks.playTrack(nextTrack.id, null);
  });

  syncCanvasVideoPlayback();
}

export function invalidateCanvasCache() {
  lastRenderedCanvasKey = "";
  lastCinemaTrackKey = "";
  lastCinemaPlayState = null;
}

// Renders Fullscreen Cinema Canvas Mode
export function renderCinemaOverlay(overlayEl, callbacks) {
  if (!state.fullscreenCanvas) {
    overlayEl.classList.remove("open");
    return;
  }
  const track = getCurrentTrack();
  if (!track) {
    state.fullscreenCanvas = false;
    overlayEl.classList.remove("open");
    return;
  }

  overlayEl.classList.add("open");
  const key = `${track.id}|${track.canvas_url || ""}|${track.liked}`;
  if (key !== lastCinemaTrackKey) {
    lastCinemaTrackKey = key;
    const coverSrc = mediaUrl(track.cover_url);
    const canvasSrc = mediaUrl(track.canvas_url);
    const hasCanvas = Boolean(canvasSrc);
    const canvasIsGif = hasCanvas && isGifUrl(track.canvas_path || track.canvas_url);

    let bgHtml = "";
    if (hasCanvas) {
      bgHtml = canvasIsGif
        ? `<img class="cinema-bg-video" data-canvas-gif src="${canvasSrc}" alt="" />`
        : `<video class="cinema-bg-video" data-canvas-video src="${canvasSrc}" autoplay muted loop playsinline></video>`;
    } else if (coverSrc) {
      bgHtml = `<img class="cinema-bg-blur" src="${coverSrc}" alt="" />`;
    }

    overlayEl.innerHTML = `
      ${bgHtml}
      <div class="cinema-vignette"></div>

      <div class="cinema-top">
        <span class="canvas-pill">
          <span class="canvas-pill-dot"></span>
          ${hasCanvas ? "Play Any · Modo Cine Canvas" : "Play Any · Vista Inmersiva"}
        </span>
        <div style="display:flex;gap:10px;align-items:center;">
          <button class="canvas-action-pill" id="cinema-edit-canvas">
            ${Icons.scissors}
            <span>${hasCanvas ? "Editar Canvas" : "Agregar Canvas (10s+)"}</span>
          </button>
          <button class="glass-icon-btn" id="cinema-close-btn" title="Salir (Esc)" style="width:38px;height:38px;">
            ${Icons.close}
          </button>
        </div>
      </div>

      ${
        !hasCanvas
          ? `
        <div class="cinema-center">
          <div class="cinema-art-card">
            ${coverSrc ? `<img src="${coverSrc}" alt="" />` : `<div class="art-placeholder">${Icons.music}</div>`}
          </div>
        </div>
      `
          : `<div></div>`
      }

      <div class="cinema-bottom">
        <div class="cinema-track-head">
          <div>
            <div style="margin-bottom:8px;">
              <span class="codec-badge ${codecClass(track.codec)}">${escapeHtml(track.quality_badge)}</span>
            </div>
            <div class="cinema-title">${escapeHtml(track.title)}</div>
            <div class="cinema-artist">${escapeHtml(track.artist)} · ${escapeHtml(track.album)}</div>
          </div>
          <button class="glass-icon-btn" id="cinema-like-btn" style="width:44px;height:44px;${track.liked ? "color:var(--accent);" : ""}">
            ${track.liked ? Icons.heartFilled : Icons.heart}
          </button>
        </div>

        <div class="progress-row">
          <span id="cinema-time-cur" class="time-label">${formatTime(state.playback.position_secs)}</span>
          <input id="cinema-seek" class="range-slider" type="range" min="0" max="1000" value="0" />
          <span id="cinema-time-dur" class="time-label right">${formatTime(state.playback.duration_secs || track.duration_secs)}</span>
        </div>

        <div class="transport-row" style="justify-content:center;gap:24px;">
          <button id="cinema-prev" class="ctrl-btn" style="width:42px;height:42px;">${Icons.prev}</button>
          <button id="cinema-play" class="play-btn" style="width:52px;height:52px;">
            ${state.playback.is_playing ? Icons.pause : Icons.play}
          </button>
          <button id="cinema-next" class="ctrl-btn" style="width:42px;height:42px;">${Icons.next}</button>
        </div>
      </div>
    `;

    overlayEl.querySelector("#cinema-close-btn")?.addEventListener("click", () => callbacks.toggleCinema(false));
    overlayEl.querySelector("#cinema-edit-canvas")?.addEventListener("click", () => callbacks.openCanvasStudio(track.id));
    overlayEl.querySelector("#cinema-like-btn")?.addEventListener("click", () => callbacks.toggleLike(track.id));
    overlayEl.querySelector("#cinema-play")?.addEventListener("click", () => callbacks.togglePlayPause());
    overlayEl.querySelector("#cinema-prev")?.addEventListener("click", () => callbacks.prevTrack());
    overlayEl.querySelector("#cinema-next")?.addEventListener("click", () => callbacks.nextTrack());

    const seekEl = overlayEl.querySelector("#cinema-seek");
    seekEl?.addEventListener("input", () => {
      const dur = state.playback.duration_secs || track.duration_secs || 0;
      const pct = Number(seekEl.value) / 10;
      seekEl.style.setProperty("--pct", `${pct}%`);
      const curEl = overlayEl.querySelector("#cinema-time-cur");
      if (curEl) curEl.textContent = formatTime((Number(seekEl.value) / 1000) * dur);
    });
    seekEl?.addEventListener("change", () => {
      const dur = state.playback.duration_secs || track.duration_secs || 0;
      callbacks.seekTo((Number(seekEl.value) / 1000) * dur);
    });
  }

  // Update dynamic cinema transport/progress state (only mutate play SVG when state changes!)
  const playBtn = overlayEl.querySelector("#cinema-play");
  if (playBtn && lastCinemaPlayState !== state.playback.is_playing) {
    lastCinemaPlayState = state.playback.is_playing;
    playBtn.innerHTML = state.playback.is_playing ? Icons.pause : Icons.play;
  }
  const dur = state.playback.duration_secs || track.duration_secs || 0;
  const pos = state.playback.position_secs || 0;
  const curEl = overlayEl.querySelector("#cinema-time-cur");
  const durEl = overlayEl.querySelector("#cinema-time-dur");
  const seekEl = overlayEl.querySelector("#cinema-seek");
  if (curEl) curEl.textContent = formatTime(pos);
  if (durEl) durEl.textContent = formatTime(dur);
  if (seekEl && dur > 0) {
    const val = Math.round((pos / dur) * 1000);
    seekEl.value = String(val);
    seekEl.style.setProperty("--pct", `${(val / 10).toFixed(2)}%`);
  }

  syncCanvasVideoPlayback();
}

// ======================= Canvas Studio / 10s+ Loop Trimmer Modal =======================
let studioState = {
  trackId: null,
  probe: null,
  startSecs: 0,
  clipDuration: 10,
  busy: false,
};

export function openCanvasStudioModal(trackId, initialProbe, actions) {
  studioState = {
    trackId,
    probe: initialProbe || null,
    startSecs: 0,
    clipDuration: 10,
    busy: false,
  };
  if (initialProbe && initialProbe.duration_secs > 15) {
    // Default to ~20% into the music video (usually skips silent intros!)
    studioState.startSecs = Math.min(
      Math.floor(initialProbe.duration_secs * 0.2),
      Math.max(0, initialProbe.duration_secs - 10)
    );
  }
  document.getElementById("modal-canvas").classList.add("open");
  renderCanvasStudioModal(actions);
}

function renderCanvasStudioModal(actions) {
  const track = getTrack(studioState.trackId);
  const body = document.getElementById("modal-canvas-body");
  const foot = document.getElementById("modal-canvas-foot");
  if (!track) return;

  const probe = studioState.probe;
  const hasExisting = Boolean(track.canvas_url);
  const ffmpegOk = state.library.ffmpeg_available;

  if (!probe) {
    body.innerHTML = `
      <div style="display:flex;align-items:center;gap:12px;">
        <div class="track-thumb" style="width:50px;height:50px;">
          ${track.cover_url ? `<img src="${mediaUrl(track.cover_url)}" alt="" />` : Icons.music}
        </div>
        <div style="min-width:0;">
          <div style="font-size:15px;font-weight:800;">${escapeHtml(track.title)}</div>
          <div style="font-size:12.5px;color:var(--text-secondary);">${escapeHtml(track.artist)}</div>
        </div>
      </div>

      <div style="background:rgba(255,255,255,0.04);border:1px dashed var(--border-strong);border-radius:12px;padding:24px;text-align:center;display:flex;flex-direction:column;align-items:center;gap:12px;">
        <div class="empty-icon" style="width:52px;height:52px;border-radius:14px;">${Icons.canvas}</div>
        <div style="font-size:14.5px;font-weight:700;">Elegí un video o GIF para el Canvas</div>
        <div style="font-size:12.5px;color:var(--text-secondary);max-width:390px;">
          Podés elegir un videoclip completo bajado con <b>Download Any</b> y recortar un loop de <b>10 a 20 segundos</b>, o adjuntar un clip corto / GIF directo.
        </div>
        <button id="studio-pick-btn" class="btn-primary">
          ${Icons.folder}
          <span>Elegir video o GIF...</span>
        </button>
      </div>

      ${
        hasExisting
          ? `<div style="display:flex;align-items:center;justify-content:space-between;background:rgba(255,255,255,0.03);padding:10px 14px;border-radius:8px;border:1px solid var(--border-subtle);">
              <span style="font-size:12.5px;color:var(--text-secondary);">Esta canción ya tiene un Canvas activo${track.canvas_is_auto ? " (auto-detectado por ID)" : ""}.</span>
              <button id="studio-clear-btn" class="btn-ghost" style="color:var(--danger);">
                ${Icons.trash}
                <span>Quitar Canvas</span>
              </button>
            </div>`
          : ""
      }
    `;

    foot.innerHTML = `<button class="btn-secondary modal-close" data-close="modal-canvas">Cerrar</button>`;

    body.querySelector("#studio-pick-btn")?.addEventListener("click", async () => {
      const picked = await actions.pickCanvasVideo();
      if (picked) {
        studioState.probe = picked;
        studioState.startSecs =
          picked.duration_secs > 15
            ? Math.min(Math.floor(picked.duration_secs * 0.2), Math.max(0, picked.duration_secs - 10))
            : 0;
        renderCanvasStudioModal(actions);
      }
    });

    body.querySelector("#studio-clear-btn")?.addEventListener("click", async () => {
      await actions.clearCanvas(track.id);
      document.getElementById("modal-canvas").classList.remove("open");
    });
    return;
  }

  // Probe loaded: show live looping preview & 10s+ trimmer!
  const previewUrl = `${state.library.media_base_url}/preview?path=${encodeURIComponent(probe.path)}`;
  const totalDur = probe.duration_secs || 0;
  const maxStart = Math.max(0, totalDur - studioState.clipDuration);
  const startClamped = Math.min(studioState.startSecs, maxStart);
  studioState.startSecs = startClamped;
  const endSecs = totalDur > 0 ? Math.min(totalDur, startClamped + studioState.clipDuration) : studioState.clipDuration;

  body.innerHTML = `
    <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;">
      <div style="font-size:13px;font-weight:700;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">
        ${escapeHtml(probe.file_name)}
      </div>
      <button id="studio-change-file" class="btn-ghost">Cambiar video</button>
    </div>

    <div class="preview-video-box">
      ${
        probe.is_gif
          ? `<img src="${previewUrl}" alt="GIF preview" />`
          : `<video id="studio-preview-vid" src="${previewUrl}" autoplay muted playsinline></video>`
      }
    </div>

    ${
      !probe.is_gif
        ? `
      <div class="field-group">
        <div style="display:flex;justify-content:space-between;font-size:12px;">
          <span class="field-label">Inicio del loop: <b id="studio-start-lbl">${formatTime(startClamped)}</b> → <b id="studio-end-lbl">${formatTime(endSecs)}</b></span>
          <span style="color:var(--text-muted);">Video total: ${totalDur > 0 ? formatTime(totalDur) : "Desconocido"}</span>
        </div>
        <input
          id="studio-start-slider"
          class="range-slider"
          type="range"
          min="0"
          max="${Math.max(0, Math.floor(maxStart * 10))}"
          value="${Math.floor(startClamped * 10)}"
          style="--pct:${maxStart > 0 ? ((startClamped / maxStart) * 100).toFixed(1) : 0}%;"
        />
      </div>

      <div class="field-group">
        <span class="field-label">Duración del Canvas (mínimo 10s recomendado)</span>
        <div class="duration-chips">
          ${[10, 12, 15, 20]
            .map(
              (d) =>
                `<button class="pill ${studioState.clipDuration === d ? "active pill-opus" : ""}" data-clip-dur="${d}">${d} segundos</button>`
            )
            .join("")}
        </div>
      </div>

      ${
        !ffmpegOk
          ? `<div style="font-size:12px;color:var(--gold);background:var(--gold-dim);padding:9px 12px;border-radius:8px;">
              No se detectó ffmpeg para recortar. Podés usar <b>"Adjuntar clip sin recortar"</b> directamente.
            </div>`
          : `<div style="font-size:12px;color:var(--text-secondary);">
              Se generará un loop liviano MP4 mudo optimizado usando el <b>ffmpeg de Download Any</b>.
            </div>`
      }
    `
        : `<div style="font-size:12.5px;color:var(--text-secondary);">Los GIFs se guardan directamente en loop nativo.</div>`
    }
  `;

  foot.innerHTML = `
    <button class="btn-secondary modal-close" data-close="modal-canvas" ${studioState.busy ? "disabled" : ""}>Cancelar</button>
    ${
      !probe.is_gif
        ? `<button id="studio-attach-direct" class="btn-secondary" ${studioState.busy ? "disabled" : ""}>Usar video entero</button>`
        : ""
    }
    <button id="studio-save-btn" class="btn-primary" ${studioState.busy ? "disabled" : ""}>
      ${Icons.scissors}
      <span>${studioState.busy ? "Generando Canvas..." : probe.is_gif ? "Guardar GIF Canvas" : `Recortar ${studioState.clipDuration}s y guardar`}</span>
    </button>
  `;

  // Wire live looping preview of the chosen 10s+ window!
  const vid = body.querySelector("#studio-preview-vid");
  if (vid) {
    const enforceLoopWindow = () => {
      const s = studioState.startSecs;
      const e = s + studioState.clipDuration;
      if (vid.currentTime < s - 0.25 || vid.currentTime >= e) {
        vid.currentTime = s;
      }
    };
    vid.addEventListener("loadedmetadata", () => {
      if ((!studioState.probe.duration_secs || studioState.probe.duration_secs <= 0) && Number.isFinite(vid.duration)) {
        studioState.probe.duration_secs = vid.duration;
        renderCanvasStudioModal(actions);
        return;
      }
      vid.currentTime = studioState.startSecs;
      vid.play().catch(() => {});
    });
    vid.addEventListener("timeupdate", enforceLoopWindow);
  }

  body.querySelector("#studio-change-file")?.addEventListener("click", async () => {
    const picked = await actions.pickCanvasVideo();
    if (picked) {
      studioState.probe = picked;
      studioState.startSecs = 0;
      renderCanvasStudioModal(actions);
    }
  });

  const slider = body.querySelector("#studio-start-slider");
  slider?.addEventListener("input", () => {
    const newStart = Number(slider.value) / 10;
    studioState.startSecs = newStart;
    const maxS = Math.max(0.01, (studioState.probe.duration_secs || 0) - studioState.clipDuration);
    slider.style.setProperty("--pct", `${Math.min(100, (newStart / maxS) * 100).toFixed(1)}%`);
    const sLbl = body.querySelector("#studio-start-lbl");
    const eLbl = body.querySelector("#studio-end-lbl");
    if (sLbl) sLbl.textContent = formatTime(newStart);
    if (eLbl) eLbl.textContent = formatTime(newStart + studioState.clipDuration);
    if (vid) vid.currentTime = newStart;
  });

  body.querySelectorAll("[data-clip-dur]").forEach((btn) => {
    btn.addEventListener("click", () => {
      studioState.clipDuration = Number(btn.dataset.clipDur);
      renderCanvasStudioModal(actions);
    });
  });

  foot.querySelector("#studio-attach-direct")?.addEventListener("click", async () => {
    studioState.busy = true;
    renderCanvasStudioModal(actions);
    const ok = await actions.attachCanvasDirect(track.id, probe.path);
    studioState.busy = false;
    if (ok) {
      document.getElementById("modal-canvas").classList.remove("open");
    } else {
      renderCanvasStudioModal(actions);
    }
  });

  foot.querySelector("#studio-save-btn")?.addEventListener("click", async () => {
    studioState.busy = true;
    renderCanvasStudioModal(actions);
    const ok = probe.is_gif
      ? await actions.attachCanvasDirect(track.id, probe.path)
      : await actions.trimAndSetCanvas({
          track_id: track.id,
          source_video_path: probe.path,
          start_secs: studioState.startSecs,
          duration_secs: studioState.clipDuration,
        });
    studioState.busy = false;
    if (ok) {
      document.getElementById("modal-canvas").classList.remove("open");
    } else {
      renderCanvasStudioModal(actions);
    }
  });
}
