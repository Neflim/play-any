import { Icons } from "./icons.js";
import {
  state,
  getCurrentTrack,
  mediaUrl,
  formatTime,
  escapeHtml,
  codecClass,
  progressWidth,
  toggleRow,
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
/** Lo que depende del enlace pegado: se vacía cada vez que se abre la ventana. */
const EMPTY_LINK = {
  url: "",
  scope: "single", // "single" | "playlist"
  info: null, // lo que trae la playlist del enlace
  infoUrl: "",
  error: "",
  result: null, // resumen de la última playlist descargada
};
const dlModalState = {
  ...EMPTY_LINK,
  format: "opus",
  autoCanvas: false,
  createPlaylist: true,
  loading: false,
};
let inspectTimer = 0;

/** "none" | "both" (una canción dentro de una playlist) | "only" (el enlace es la playlist entera) */
export function playlistKind(raw) {
  let u;
  try {
    u = new URL(String(raw).trim());
  } catch {
    return "none";
  }
  if (!/^https?:$/.test(u.protocol)) return "none";
  const host = u.hostname.replace(/^(www|m|music)\./, "");
  if (host === "youtube.com" || host === "youtu.be") {
    if (!u.searchParams.get("list")) return "none";
    return u.searchParams.get("v") || host === "youtu.be" ? "both" : "only";
  }
  if (/\/(sets|album)\//.test(u.pathname)) return "only";
  return "none";
}

function isDownloadModalOpen() {
  return document.getElementById("modal-download")?.classList.contains("open");
}

export function openQuickDownloadModal(callbacks) {
  // Con una descarga en curso se vuelve a mostrar su avance
  if (!state.downloading) {
    Object.assign(dlModalState, EMPTY_LINK);
  }
  document.getElementById("modal-download").classList.add("open");
  renderQuickDownloadModal(callbacks);
  setTimeout(() => document.getElementById("dl-url-input")?.focus(), 40);
}

/** Solo mueve la barra: redibujar toda la ventana haría que se pierdan los clics en Cancelar. */
export function updateDownloadProgress(prog) {
  const detail = document.getElementById("dl-prog-detail");
  const fill = document.getElementById("dl-prog-fill");
  if (detail) detail.textContent = prog.detail;
  if (fill) fill.style.width = progressWidth(prog.percent);
}

export function showPlaylistResult(result, callbacks) {
  dlModalState.result = result;
  if (isDownloadModalOpen()) renderQuickDownloadModal(callbacks);
}

async function loadPlaylistInfo(callbacks) {
  const url = dlModalState.url.trim();
  if (dlModalState.scope !== "playlist" || dlModalState.loading || dlModalState.infoUrl === url) return;
  Object.assign(dlModalState, { loading: true, error: "", info: null });
  renderQuickDownloadModal(callbacks);
  try {
    dlModalState.info = await callbacks.inspectPlaylist(url);
  } catch (e) {
    dlModalState.error = String(e);
  }
  dlModalState.infoUrl = url;
  dlModalState.loading = false;
  if (isDownloadModalOpen()) renderQuickDownloadModal(callbacks);
  // El enlace pudo cambiar mientras se leía el anterior
  if (dlModalState.url.trim() !== url) onDownloadUrlChanged(callbacks);
}

function onDownloadUrlChanged(callbacks) {
  clearTimeout(inspectTimer);
  const kind = playlistKind(dlModalState.url);
  if (kind === "none") dlModalState.scope = "single";
  if (kind === "only") dlModalState.scope = "playlist";
  if (dlModalState.infoUrl !== dlModalState.url.trim()) {
    Object.assign(dlModalState, { info: null, infoUrl: "", error: "" });
  }
  renderQuickDownloadModal(callbacks);
  if (dlModalState.scope === "playlist") {
    inspectTimer = setTimeout(() => loadPlaylistInfo(callbacks), 500);
  }
}

const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;

const ownedCount = (info) => info?.entries.filter((e) => e.already_in_library).length || 0;

function playlistInfoHtml() {
  const { info, loading, error } = dlModalState;
  if (loading) return `<div class="dl-note">Leyendo la playlist...</div>`;
  if (error) return `<div class="dl-note" style="color:#f87171;">${escapeHtml(error)}</div>`;
  if (!info) return "";
  const have = ownedCount(info);
  const extra = [];
  if (have) extra.push(`${have} ya ${have === 1 ? "la tenés" : "las tenés"}`);
  if (info.unavailable) extra.push(`${plural(info.unavailable, "no está disponible", "no están disponibles")}`);
  if (info.entries.length >= 500) extra.push("se toman las primeras 500");
  return `
    <div class="dl-note">
      <div style="font-size:14px;font-weight:700;color:var(--text-primary);">${escapeHtml(info.title)}</div>
      <div>${plural(info.entries.length, "canción", "canciones")}${extra.length ? ` · ${extra.join(" · ")}` : ""}</div>
    </div>`;
}

function failureList(label, items) {
  if (!items.length) return "";
  return `
    <div style="margin-top:8px;">${label} ${items.length}. Motivo: ${escapeHtml(items[0].error)}</div>
    <ul style="margin:4px 0 0;padding-left:18px;max-height:140px;overflow:auto;">
      ${items.map((f) => `<li title="${escapeHtml(f.error)}">${escapeHtml(f.title)}</li>`).join("")}
    </ul>`;
}

function playlistResultHtml(r) {
  const parts = [plural(r.downloaded, "descargada", "descargadas")];
  if (r.already_there) parts.push(`${r.already_there} ya ${r.already_there === 1 ? "estaba" : "estaban"}`);
  if (r.canvases) parts.push(`${r.canvases} con Canvas nuevo`);
  if (r.without_video) parts.push(`${r.without_video} sin videoclip`);
  return `
    <div class="dl-note">
      <div style="font-size:14px;font-weight:700;color:var(--text-primary);">${r.cancelled ? "Descarga cancelada" : r.rate_limited ? "YouTube frenó las descargas" : "Listo"}: ${escapeHtml(r.title)}</div>
      <div>${parts.join(" · ")}</div>
      ${r.rate_limited ? `<div style="margin-top:8px;">Se cortó para no insistir${r.pending ? ` y ${plural(r.pending, "quedó sin intentar", "quedaron sin intentar")}` : ""}. Esperá una hora y bajá la misma playlist: sigue con las que faltan.</div>` : ""}
      ${failureList("No se pudieron bajar", r.failed)}
      ${failureList("Sin Canvas porque falló el video:", r.canvas_failed || [])}
    </div>`;
}

export function renderQuickDownloadModal(callbacks) {
  const body = document.getElementById("modal-download-body");
  const foot = document.getElementById("modal-download-foot");
  if (!body || !foot) return;

  const busy = state.downloading;
  const prog = state.downloadProgress;
  const kind = playlistKind(dlModalState.url);
  const whole = dlModalState.scope === "playlist";
  const off = busy ? "disabled" : "";
  const input = document.getElementById("dl-url-input");
  const caret = input && document.activeElement === input ? input.selectionStart : null;

  const pill = (attr, id, label, active) =>
    `<button class="pill ${active ? "active pill-opus" : ""}" ${attr}="${id}" ${off}>${label}</button>`;
  const toggle = (id, on, title, desc) => toggleRow({ id, on, title, desc, disabled: busy });

  body.innerHTML = `
    <div class="field-group">
      <label class="field-label" for="dl-url-input">Enlace de una canción o playlist (YouTube, YouTube Music, SoundCloud, Bandcamp...)</label>
      <input
        id="dl-url-input"
        class="text-input"
        type="text"
        placeholder="https://music.youtube.com/playlist?list=..."
        value="${escapeHtml(dlModalState.url)}"
        ${off}
      />
    </div>

    ${
      kind === "none"
        ? ""
        : `<div class="field-group">
             <span class="field-label">Qué descargar</span>
             <div style="display:flex;gap:8px;flex-wrap:wrap;">
               ${kind === "both" ? pill("data-dl-scope", "single", "Solo esta canción", !whole) : ""}
               ${pill("data-dl-scope", "playlist", "Toda la playlist", whole)}
             </div>
             ${whole ? playlistInfoHtml() : ""}
           </div>`
    }

    <div class="field-group">
      <span class="field-label">Formato de audio</span>
      <div style="display:flex;gap:8px;flex-wrap:wrap;">
        ${[
          { id: "opus", label: "Opus (Recomendado YT)" },
          { id: "flac", label: "FLAC" },
          { id: "m4a", label: "M4A" },
          { id: "mp3", label: "MP3" },
        ]
          .map((f) => pill("data-dl-fmt", f.id, f.label, dlModalState.format === f.id))
          .join("")}
      </div>
    </div>

    ${toggle(
      "dl-auto-canvas-sw",
      dlModalState.autoCanvas,
      "Agregar Canvas automático",
      "Toma 10 segundos del videoclip. Si el enlace es solo audio, busca el video oficial de la canción."
    )}
    ${toggle(
      "dl-music-canvas-sw",
      state.config.canvas_in_music_folder,
      "Dejar los videos listos para el celu",
      "Guarda una copia en la carpeta Canvas de tu música. Al pasar tu música al celu, los videos van incluidos."
    )}
    ${
      whole
        ? toggle(
            "dl-create-pl-sw",
            dlModalState.createPlaylist,
            "Crear la playlist en Play Any",
            "Con el mismo nombre y orden. Si ya existe, le agrega las que falten."
          )
        : ""
    }

    ${
      busy && prog
        ? `
      <div style="display:flex;flex-direction:column;gap:6px;">
        <div id="dl-prog-detail" style="font-size:12px;color:var(--text-secondary);">${escapeHtml(prog.detail)}</div>
        <div class="update-progress-bar">
          <div id="dl-prog-fill" class="update-progress-fill" style="width:${progressWidth(prog.percent)};"></div>
        </div>
      </div>
    `
        : dlModalState.result
          ? playlistResultHtml(dlModalState.result)
          : ""
    }
  `;

  const count = dlModalState.info?.entries.length || 0;
  const waiting = whole && !count;
  const fresh = count - ownedCount(dlModalState.info);
  const label = !whole || !count
    ? "Descargar ahora"
    : fresh
      ? `Descargar ${plural(fresh, "canción", "canciones")}`
      : "Completar playlist";
  foot.innerHTML = busy
    ? `
    <button class="btn-secondary" id="dl-cancel-btn">Cancelar descarga</button>
    <button class="btn-primary modal-close" data-close="modal-download">Seguir en segundo plano</button>`
    : `
    <button class="btn-secondary modal-close" data-close="modal-download">Cerrar</button>
    <button class="btn-primary" id="dl-start-btn" ${waiting ? "disabled" : ""}>
      ${Icons.download}
      <span>${label}</span>
    </button>`;

  const urlInput = body.querySelector("#dl-url-input");
  if (caret !== null && !busy) {
    urlInput.focus();
    urlInput.setSelectionRange(caret, caret);
  }
  urlInput?.addEventListener("input", (e) => {
    dlModalState.url = e.target.value;
    dlModalState.result = null;
    onDownloadUrlChanged(callbacks);
  });
  body.querySelectorAll("[data-dl-scope]").forEach((btn) => {
    btn.addEventListener("click", () => {
      dlModalState.scope = btn.dataset.dlScope;
      renderQuickDownloadModal(callbacks);
      loadPlaylistInfo(callbacks);
    });
  });
  body.querySelectorAll("[data-dl-fmt]").forEach((btn) => {
    btn.addEventListener("click", () => {
      dlModalState.format = btn.dataset.dlFmt;
      renderQuickDownloadModal(callbacks);
    });
  });
  for (const [id, option] of [["#dl-auto-canvas-sw", "autoCanvas"], ["#dl-create-pl-sw", "createPlaylist"]]) {
    body.querySelector(id)?.addEventListener("click", () => {
      dlModalState[option] = !dlModalState[option];
      renderQuickDownloadModal(callbacks);
    });
  }
  body.querySelector("#dl-music-canvas-sw")?.addEventListener("click", async () => {
    await callbacks.setCanvasInMusicFolder(!state.config.canvas_in_music_folder);
    renderQuickDownloadModal(callbacks);
  });
  foot.querySelector("#dl-cancel-btn")?.addEventListener("click", (e) => {
    e.currentTarget.disabled = true;
    callbacks.cancelDownload();
  });
  foot.querySelector("#dl-start-btn")?.addEventListener("click", () => {
    const { url, info, format, autoCanvas: auto_canvas, createPlaylist: create_playlist } = dlModalState;
    if (whole) {
      const { title, entries } = info;
      callbacks.startPlaylistDownload({ title, entries, format, auto_canvas, create_playlist });
    } else {
      callbacks.startQuickDownload({ url, format, auto_canvas });
    }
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
