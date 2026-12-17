import { Icons } from "./icons.js";
import {
  state,
  getCurrentTrack,
  mediaUrl,
  formatTime,
  escapeHtml,
  codecClass,
} from "./state.js";

const EQ_LABELS = ["31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];

export const EQ_PRESETS = {
  flat: { name: "Plano", bands: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0] },
  bass: { name: "Bass Boost", bands: [6, 5, 3.5, 1.5, 0, 0, 0.5, 1, 1.5, 2] },
  vocal: { name: "Vocal", bands: [-2, -1, 0, 2, 4, 4.5, 3, 1.5, 0, -1] },
  electronic: { name: "Electrónica", bands: [5, 4, 1.5, 0, -1.5, 1, 2, 3.5, 4.5, 5] },
  rock: { name: "Rock", bands: [4, 3, 1.5, -1, -1.5, 0.5, 2.5, 3.5, 4, 3.5] },
  night: { name: "Noche suave", bands: [2.5, 2, 1, 0, 0, -0.5, -1, -1.5, -2.5, -3.5] },
};

// ======================= 10-Band EQ + Loudness + Crossfade Modal =======================
export function renderEqModal(callbacks) {
  const body = document.getElementById("modal-eq-body");
  if (!body) return;
  const cfg = state.config;
  const bands = Array.isArray(cfg.eq_bands) && cfg.eq_bands.length === 10
    ? cfg.eq_bands
    : [0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

  body.innerHTML = `
    <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;">
      <div>
        <div style="font-size:14px;font-weight:800;">Ecualizador gráfico de 10 bandas</div>
        <div style="font-size:12px;color:var(--text-secondary);">Procesado en tiempo real en Rust con limitador suave anti-distorsión.</div>
      </div>
      <button id="eq-enable-switch" class="switch ${cfg.eq_enabled ? "on" : ""}" role="switch"></button>
    </div>

    <div class="eq-presets">
      ${Object.entries(EQ_PRESETS)
        .map(
          ([key, p]) =>
            `<button class="pill ${cfg.eq_preset === key ? "active pill-opus" : ""}" data-eq-preset="${key}">${p.name}</button>`
        )
        .join("")}
    </div>

    <div class="eq-sliders-grid" style="${cfg.eq_enabled ? "" : "opacity:0.48;"}">
      ${bands
        .map((db, i) => {
          const val = Number(db || 0);
          const sign = val > 0 ? "+" : "";
          return `
          <div class="eq-band">
            <span class="eq-db" id="eq-db-${i}">${sign}${val.toFixed(1)}</span>
            <div class="eq-slider-wrap">
              <input
                type="range"
                class="eq-vertical"
                min="-12"
                max="12"
                step="0.5"
                value="${val}"
                data-eq-band="${i}"
              />
            </div>
            <span class="eq-freq">${EQ_LABELS[i]}</span>
          </div>
        `;
        })
        .join("")}
    </div>

    <div class="toggle-row">
      <div>
        <div style="font-size:13.5px;font-weight:700;">Normalización de volumen (estilo ReplayGain)</div>
        <div style="font-size:12px;color:var(--text-secondary);">Iguala automáticamente el volumen entre temas fuertes de YouTube y archivos FLAC dinámicos.</div>
      </div>
      <button id="eq-normalize-switch" class="switch ${cfg.loudness_normalize ? "on" : ""}" role="switch"></button>
    </div>

    <div class="toggle-row" style="flex-direction:column;align-items:stretch;gap:8px;">
      <div style="display:flex;justify-content:space-between;align-items:center;">
        <div>
          <div style="font-size:13.5px;font-weight:700;">Crossfade entre canciones</div>
          <div style="font-size:12px;color:var(--text-secondary);">Mezcla suave al pasar al siguiente tema de la cola.</div>
        </div>
        <span id="eq-crossfade-lbl" style="font-size:13px;font-weight:800;color:var(--accent);">
          ${cfg.crossfade_secs > 0 ? `${cfg.crossfade_secs} s` : "Desactivado"}
        </span>
      </div>
      <input
        id="eq-crossfade-slider"
        class="range-slider"
        type="range"
        min="0"
        max="8"
        step="1"
        value="${cfg.crossfade_secs || 0}"
        style="--pct:${((cfg.crossfade_secs || 0) / 8) * 100}%;"
      />
    </div>
  `;

  body.querySelector("#eq-enable-switch")?.addEventListener("click", () => {
    callbacks.saveAudioDsp({ eq_enabled: !state.config.eq_enabled });
  });

  body.querySelector("#eq-normalize-switch")?.addEventListener("click", () => {
    callbacks.saveAudioDsp({ loudness_normalize: !state.config.loudness_normalize });
  });

  body.querySelectorAll("[data-eq-preset]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const key = btn.dataset.eqPreset;
      const preset = EQ_PRESETS[key];
      if (!preset) return;
      callbacks.saveAudioDsp({
        eq_enabled: key !== "flat" ? true : state.config.eq_enabled,
        eq_preset: key,
        eq_bands: [...preset.bands],
      });
    });
  });

  body.querySelectorAll("[data-eq-band]").forEach((slider) => {
    slider.addEventListener("input", () => {
      const idx = Number(slider.dataset.eqBand);
      const val = Number(slider.value);
      const lbl = body.querySelector(`#eq-db-${idx}`);
      if (lbl) lbl.textContent = `${val > 0 ? "+" : ""}${val.toFixed(1)}`;
      const nextBands = [...(state.config.eq_bands || [0, 0, 0, 0, 0, 0, 0, 0, 0, 0])];
      nextBands[idx] = val;
      callbacks.saveAudioDsp({
        eq_enabled: true,
        eq_preset: "custom",
        eq_bands: nextBands,
      }, false);
    });
  });

  const cfSlider = body.querySelector("#eq-crossfade-slider");
  cfSlider?.addEventListener("input", () => {
    const secs = Number(cfSlider.value);
    cfSlider.style.setProperty("--pct", `${(secs / 8) * 100}%`);
    const lbl = body.querySelector("#eq-crossfade-lbl");
    if (lbl) lbl.textContent = secs > 0 ? `${secs} s` : "Desactivado";
    callbacks.saveAudioDsp({ crossfade_secs: secs }, false);
  });
}

// ======================= Multi-Track Picker Modal (Add Multiple Songs to Playlist) =======================
let pickerState = {
  playlistId: null,
  query: "",
  fmt: "ALL",
  selected: new Set(),
  lastClickedId: null,
};

export function openMultiAddModal(playlistId, callbacks) {
  pickerState = {
    playlistId,
    query: "",
    fmt: "ALL",
    selected: new Set(),
    lastClickedId: null,
  };
  document.getElementById("modal-multi-add").classList.add("open");
  renderMultiAddModal(callbacks);
}

function updateMultiAddSelectionUi(body, foot) {
  const countEl = body.querySelector("#mp-selected-count");
  if (countEl) countEl.textContent = String(pickerState.selected.size);

  body.querySelectorAll("[data-mp-track]").forEach((row) => {
    const checked = pickerState.selected.has(row.dataset.mpTrack);
    row.classList.toggle("checked", checked);
    const box = row.querySelector(".select-check");
    if (box) {
      box.classList.toggle("checked", checked);
      box.innerHTML = checked ? Icons.check : "";
    }
  });

  const confirmBtn = foot.querySelector("#mp-confirm-btn");
  if (confirmBtn) {
    const n = pickerState.selected.size;
    confirmBtn.disabled = n === 0;
    const labelSpan = confirmBtn.querySelector("span");
    if (labelSpan) {
      labelSpan.textContent = `Agregar ${n} ${n === 1 ? "canción" : "canciones"}`;
    }
  }
}

function renderMultiAddModal(callbacks, preserveScroll = false) {
  const pl = state.library.playlists.find((p) => p.id === pickerState.playlistId);
  if (!pl) return;
  document.getElementById("modal-multi-add-title").textContent = `Agregar canciones a "${pl.name}"`;

  const body = document.getElementById("modal-multi-add-body");
  const foot = document.getElementById("modal-multi-add-foot");
  const prevScroll = preserveScroll ? body.querySelector(".picker-list")?.scrollTop || 0 : 0;

  const already = new Set(pl.track_ids);
  let candidates = state.library.tracks.filter((t) => !already.has(t.id));
  if (pickerState.fmt === "OPUS") candidates = candidates.filter((t) => t.codec === "OPUS");
  if (pickerState.fmt === "FLAC") candidates = candidates.filter((t) => t.codec === "FLAC");
  const q = pickerState.query.trim().toLowerCase();
  if (q) {
    candidates = candidates.filter(
      (t) =>
        t.title.toLowerCase().includes(q) ||
        t.artist.toLowerCase().includes(q) ||
        t.album.toLowerCase().includes(q)
    );
  }
  const candidateIds = candidates.map((t) => t.id);

  body.innerHTML = `
    <div style="display:flex;gap:8px;align-items:center;">
      <input
        id="multi-picker-search"
        class="text-input"
        style="flex:1;"
        type="text"
        placeholder="Filtrar por título, artista o álbum..."
        value="${escapeHtml(pickerState.query)}"
      />
      <button class="pill ${pickerState.fmt === "ALL" ? "active" : ""}" data-mp-fmt="ALL">Todos</button>
      <button class="pill pill-opus ${pickerState.fmt === "OPUS" ? "active" : ""}" data-mp-fmt="OPUS">OPUS</button>
      <button class="pill pill-flac ${pickerState.fmt === "FLAC" ? "active" : ""}" data-mp-fmt="FLAC">FLAC</button>
    </div>

    <div style="display:flex;align-items:center;justify-content:space-between;font-size:12px;color:var(--text-secondary);">
      <span>${candidates.length} disponibles · <b id="mp-selected-count">${pickerState.selected.size}</b> seleccionadas</span>
      <div style="display:flex;gap:8px;">
        <button class="section-link" id="mp-select-all">Seleccionar visibles</button>
        <button class="section-link" id="mp-clear-all">Limpiar</button>
      </div>
    </div>

    <div class="picker-list">
      ${
        candidates.length
          ? candidates
              .map((t) => {
                const checked = pickerState.selected.has(t.id);
                return `
                <div class="picker-row ${checked ? "checked" : ""}" data-mp-track="${t.id}">
                  <span class="select-check ${checked ? "checked" : ""}">${checked ? Icons.check : ""}</span>
                  <div class="track-thumb" style="width:36px;height:36px;">
                    ${t.cover_url ? `<img src="${mediaUrl(t.cover_url)}" alt="" />` : Icons.music}
                  </div>
                  <div class="track-text" style="flex:1;">
                    <div class="track-title" style="font-size:13px;">${escapeHtml(t.title)}</div>
                    <div class="track-artist">${escapeHtml(t.artist)}</div>
                  </div>
                  <span class="codec-badge ${codecClass(t.codec)}">${escapeHtml(t.codec)}</span>
                </div>
              `;
              })
              .join("")
          : `<div style="padding:24px;text-align:center;color:var(--text-muted);font-size:13px;">No hay canciones pendientes que coincidan con el filtro.</div>`
      }
    </div>
  `;

  if (preserveScroll && prevScroll > 0) {
    const listEl = body.querySelector(".picker-list");
    if (listEl) listEl.scrollTop = prevScroll;
  }

  foot.innerHTML = `
    <button class="btn-secondary modal-close" data-close="modal-multi-add">Cancelar</button>
    <button class="btn-primary" id="mp-confirm-btn" ${pickerState.selected.size === 0 ? "disabled" : ""}>
      ${Icons.plus}
      <span>Agregar ${pickerState.selected.size} ${pickerState.selected.size === 1 ? "canción" : "canciones"}</span>
    </button>
  `;

  const searchIn = body.querySelector("#multi-picker-search");
  searchIn?.addEventListener("input", () => {
    const pos = searchIn.selectionStart;
    pickerState.query = searchIn.value;
    renderMultiAddModal(callbacks, false);
    const nextIn = document.getElementById("multi-picker-search");
    if (nextIn) {
      nextIn.focus();
      nextIn.setSelectionRange(pos, pos);
    }
  });

  body.querySelectorAll("[data-mp-fmt]").forEach((btn) => {
    btn.addEventListener("click", () => {
      pickerState.fmt = btn.dataset.mpFmt;
      renderMultiAddModal(callbacks, false);
    });
  });

  // In-place bulk select/clear — never rebuilds DOM or resets scroll position!
  body.querySelector("#mp-select-all")?.addEventListener("click", () => {
    for (const id of candidateIds) pickerState.selected.add(id);
    updateMultiAddSelectionUi(body, foot);
  });

  body.querySelector("#mp-clear-all")?.addEventListener("click", () => {
    pickerState.selected.clear();
    pickerState.lastClickedId = null;
    updateMultiAddSelectionUi(body, foot);
  });

  // In-place single & Shift+Click range selection — preserves exact scroll position!
  body.querySelectorAll("[data-mp-track]").forEach((row) => {
    row.addEventListener("click", (e) => {
      const id = row.dataset.mpTrack;
      if (e.shiftKey && pickerState.lastClickedId && candidateIds.includes(pickerState.lastClickedId)) {
        const a = candidateIds.indexOf(pickerState.lastClickedId);
        const b = candidateIds.indexOf(id);
        const [start, end] = a < b ? [a, b] : [b, a];
        for (let i = start; i <= end; i++) {
          pickerState.selected.add(candidateIds[i]);
        }
      } else {
        if (pickerState.selected.has(id)) pickerState.selected.delete(id);
        else pickerState.selected.add(id);
        pickerState.lastClickedId = id;
      }
      updateMultiAddSelectionUi(body, foot);
    });
  });

  foot.querySelector("#mp-confirm-btn")?.addEventListener("click", async () => {
    const ids = [...pickerState.selected];
    if (!ids.length) return;
    await callbacks.addTracksToPlaylist(pl.id, ids);
    document.getElementById("modal-multi-add").classList.remove("open");
  });
}

// ======================= Quick Download Modal (via Download Any Runtime) =======================
let dlModalState = {
  url: "",
  format: "opus",
  autoCanvas: false,
};

export function openQuickDownloadModal(callbacks) {
  dlModalState.url = "";
  document.getElementById("modal-download").classList.add("open");
  renderQuickDownloadModal(callbacks);
  setTimeout(() => document.getElementById("dl-url-input")?.focus(), 40);
}

export function renderQuickDownloadModal(callbacks) {
  const body = document.getElementById("modal-download-body");
  const foot = document.getElementById("modal-download-foot");
  if (!body || !foot) return;

  const busy = state.downloading;
  const prog = state.downloadProgress;

  body.innerHTML = `
    <p class="settings-desc">
      Descargá directo a tu biblioteca usando el <b>yt-dlp</b> y <b>ffmpeg</b> que ya trae Download Any, con portada y metadatos incrustados.
    </p>

    <div class="field-group">
      <label class="field-label" for="dl-url-input">Enlace (YouTube, YouTube Music, SoundCloud, Bandcamp...)</label>
      <input
        id="dl-url-input"
        class="text-input"
        type="text"
        placeholder="https://music.youtube.com/watch?v=..."
        value="${escapeHtml(dlModalState.url)}"
        ${busy ? "disabled" : ""}
      />
    </div>

    <div class="field-group">
      <span class="field-label">Formato de audio</span>
      <div style="display:flex;gap:8px;flex-wrap:wrap;">
        ${[
          { id: "opus", label: "Opus (Recomendado YT)" },
          { id: "flac", label: "FLAC" },
          { id: "m4a", label: "M4A" },
          { id: "mp3", label: "MP3" },
        ]
          .map(
            (f) =>
              `<button class="pill ${dlModalState.format === f.id ? "active pill-opus" : ""}" data-dl-fmt="${f.id}" ${busy ? "disabled" : ""}>${f.label}</button>`
          )
          .join("")}
      </div>
    </div>

    <div class="toggle-row">
      <div>
        <div style="font-size:13px;font-weight:700;">Generar Canvas de 10s automático</div>
        <div style="font-size:12px;color:var(--text-secondary);">Recorta un loop de 10 segundos del videoclip y lo asocia a la canción.</div>
      </div>
      <button id="dl-auto-canvas-sw" class="switch ${dlModalState.autoCanvas ? "on" : ""}" ${busy ? "disabled" : ""}></button>
    </div>

    ${
      busy && prog
        ? `
      <div style="display:flex;flex-direction:column;gap:6px;">
        <div style="font-size:12px;color:var(--text-secondary);">${escapeHtml(prog.detail)}</div>
        <div class="update-progress-bar">
          <div class="update-progress-fill" style="width:${Math.min(100, Math.max(5, prog.percent))}%;"></div>
        </div>
      </div>
    `
        : ""
    }
  `;

  foot.innerHTML = `
    <button class="btn-secondary modal-close" data-close="modal-download" ${busy ? "disabled" : ""}>Cerrar</button>
    <button class="btn-primary" id="dl-start-btn" ${busy ? "disabled" : ""}>
      ${Icons.download}
      <span>${busy ? "Descargando..." : "Descargar ahora"}</span>
    </button>
  `;

  body.querySelector("#dl-url-input")?.addEventListener("input", (e) => {
    dlModalState.url = e.target.value;
  });
  body.querySelectorAll("[data-dl-fmt]").forEach((btn) => {
    btn.addEventListener("click", () => {
      dlModalState.format = btn.dataset.dlFmt;
      renderQuickDownloadModal(callbacks);
    });
  });
  body.querySelector("#dl-auto-canvas-sw")?.addEventListener("click", () => {
    dlModalState.autoCanvas = !dlModalState.autoCanvas;
    renderQuickDownloadModal(callbacks);
  });
  foot.querySelector("#dl-start-btn")?.addEventListener("click", () => {
    callbacks.startQuickDownload({
      url: dlModalState.url,
      format: dlModalState.format,
      auto_canvas: dlModalState.autoCanvas,
    });
  });
}

// ======================= Floating Mini-Player Renderer =======================
let lastMiniTrackKey = "";
let lastMiniPlayState = null;
let lastMiniVolState = null;

export function renderMiniPlayer(callbacks) {
  const shell = document.getElementById("mini-player-shell");
  if (!shell || !state.miniPlayer) return;

  const track = getCurrentTrack();
  const pb = state.playback;
  const key = track
    ? `${track.id}|${track.liked}|${track.cover_url || ""}|${track.canvas_url || ""}|${track.title}|${track.artist}`
    : "EMPTY";

  if (key !== lastMiniTrackKey) {
    lastMiniTrackKey = key;
    lastMiniPlayState = null;
    lastMiniVolState = null;
    const coverSrc = track?.cover_url ? mediaUrl(track.cover_url) : null;
    // Use static cover art for the blurred Mini-Player backdrop (0% GPU video decode overhead)
    const bgHtml = coverSrc
      ? `<img class="mini-bg-media" src="${coverSrc}" alt="" />`
      : "";

    shell.innerHTML = `
      ${bgHtml}
      <div class="mini-top">
        <div class="mini-cover">
          ${coverSrc ? `<img src="${coverSrc}" alt="" />` : Icons.music}
        </div>
        <div class="mini-meta">
          <div class="mini-title">${escapeHtml(track ? track.title : "Sin reproducción")}</div>
          <div class="mini-artist">${escapeHtml(track ? track.artist : "Elegí una canción")}</div>
          ${track ? `<span class="codec-badge ${codecClass(track.codec)}" style="margin-top:4px;font-size:9.5px;padding:1px 6px;">${escapeHtml(track.codec)}</span>` : ""}
        </div>
        <button class="glass-icon-btn" id="mini-expand-btn" title="Volver a ventana completa (Ctrl+M)">
          ${Icons.expand}
        </button>
      </div>

      <div class="mini-progress-row">
        <span id="mini-cur" class="time-label" style="min-width:30px;">0:00</span>
        <input id="mini-seek" class="range-slider" type="range" min="0" max="1000" value="0" />
        <span id="mini-dur" class="time-label right" style="min-width:30px;">0:00</span>
      </div>

      <div class="mini-controls-row">
        <button id="mini-like" class="ctrl-btn ${track?.liked ? "active" : ""}" title="Me gusta" ${track ? "" : "disabled"}>
          ${track?.liked ? Icons.heartFilled : Icons.heart}
        </button>
        <div class="transport-row" style="gap:12px;">
          <button id="mini-prev" class="ctrl-btn" title="Anterior">${Icons.prev}</button>
          <button id="mini-play" class="play-btn" title="Reproducir / Pausar">${pb.is_playing ? Icons.pause : Icons.play}</button>
          <button id="mini-next" class="ctrl-btn" title="Siguiente">${Icons.next}</button>
        </div>
        <button id="mini-mute" class="ctrl-btn" title="Silenciar">${pb.muted ? Icons.volumeMute : Icons.volumeHigh}</button>
      </div>
    `;

    shell.querySelector("#mini-expand-btn")?.addEventListener("click", () => callbacks.toggleMiniPlayer(false));
    shell.querySelector("#mini-play")?.addEventListener("click", () => callbacks.togglePlayPause());
    shell.querySelector("#mini-prev")?.addEventListener("click", () => callbacks.prevTrack());
    shell.querySelector("#mini-next")?.addEventListener("click", () => callbacks.nextTrack());
    shell.querySelector("#mini-like")?.addEventListener("click", () => {
      if (track) callbacks.toggleLike(track.id);
    });
    shell.querySelector("#mini-mute")?.addEventListener("click", () => callbacks.toggleMute());

    const seekEl = shell.querySelector("#mini-seek");
    seekEl?.addEventListener("change", () => {
      const dur = state.playback.duration_secs || track?.duration_secs || 0;
      callbacks.seekTo((Number(seekEl.value) / 1000) * dur);
    });
  }

  // Only update play & mute icons when state changes (never drop clicks!)
  const playBtn = shell.querySelector("#mini-play");
  if (playBtn && lastMiniPlayState !== pb.is_playing) {
    lastMiniPlayState = pb.is_playing;
    playBtn.innerHTML = pb.is_playing ? Icons.pause : Icons.play;
  }

  const muteBtn = shell.querySelector("#mini-mute");
  const vol = pb.muted ? 0 : pb.volume;
  const volState = vol <= 0.001 ? "mute" : vol < 0.45 ? "low" : "high";
  if (muteBtn && lastMiniVolState !== volState) {
    lastMiniVolState = volState;
    muteBtn.innerHTML =
      volState === "mute"
        ? Icons.volumeMute
        : volState === "low"
          ? Icons.volumeLow
          : Icons.volumeHigh;
    muteBtn.classList.toggle("active", volState === "mute");
    muteBtn.title = volState === "mute" ? "Activar sonido (M)" : "Silenciar (M)";
  }

  const dur = pb.duration_secs > 0 ? pb.duration_secs : track?.duration_secs || 0;
  const pos = pb.position_secs || 0;
  const curEl = shell.querySelector("#mini-cur");
  const durEl = shell.querySelector("#mini-dur");
  const seekEl = shell.querySelector("#mini-seek");
  if (curEl) curEl.textContent = formatTime(pos);
  if (durEl) durEl.textContent = formatTime(dur);
  if (seekEl && dur > 0) {
    const val = Math.round((pos / dur) * 1000);
    seekEl.value = String(val);
    seekEl.style.setProperty("--pct", `${(val / 10).toFixed(2)}%`);
  }
}

export function invalidateMiniCache() {
  lastMiniTrackKey = "";
  lastMiniPlayState = null;
  lastMiniVolState = null;
}
