import { Icons } from "./icons.js";
import {
  state,
  setLibrary,
  getTrack,
  getCurrentTrack,
  formatTime,
  formatBytes,
  escapeHtml,
  navigate,
  canGoBack,
  canGoForward,
  goBack,
  goForward,
} from "./state.js";
import { renderMainView, playlistArtworkHtml } from "./views.js";
import {
  updateAmbientFromCover,
  renderNowPlayingCanvas,
  renderCinemaOverlay,
  openCanvasStudioModal,
  invalidateCanvasCache,
  syncCanvasVideoPlayback,
} from "./canvas.js";
import {
  updatePlayerBar,
  renderQueuePanel,
  invalidatePlayerCache,
} from "./player.js";
import {
  EQ_PRESETS,
  renderEqModal,
  openMultiAddModal,
  openQuickDownloadModal,
  renderQuickDownloadModal,
  showPlaylistResult,
  updateDownloadProgress,
  renderMiniPlayer,
  invalidateMiniCache,
} from "./modals.js";
import {
  renderVinylOverlay,
  invalidateVinylCache,
  syncVinylPowerState,
} from "./vinyl.js";
import {
  openAppearanceModal,
  renderAppearanceModal,
} from "./appearance.js";

const tauriCore = window.__TAURI__?.core;
const tauriEvent = window.__TAURI__?.event;

async function invoke(cmd, args = {}) {
  if (!tauriCore) {
    throw new Error("Tauri runtime no disponible");
  }
  return tauriCore.invoke(cmd, args);
}

// ======================= Toasts =======================
function toast(message, kind = "ok") {
  const stack = document.getElementById("toast-stack");
  const el = document.createElement("div");
  el.className = `toast ${kind}`;
  el.textContent = message;
  stack.appendChild(el);
  setTimeout(() => {
    el.style.opacity = "0";
    el.style.transition = "opacity 0.25s ease";
    setTimeout(() => el.remove(), 260);
  }, 2900);
}

// ======================= Static Shell Icons =======================
function mountStaticIcons() {
  document.getElementById("brand-icon").innerHTML = Icons.play;
  document.querySelectorAll("[data-icon]").forEach((slot) => {
    const key = slot.dataset.icon;
    if (Icons[key]) slot.innerHTML = Icons[key];
  });
  document.getElementById("btn-new-playlist").innerHTML = Icons.plus;
  document.getElementById("btn-back").innerHTML = Icons.chevronLeft;
  document.getElementById("btn-forward").innerHTML = Icons.chevronRight;
  document.getElementById("search-icon-slot").innerHTML = Icons.search;
  document.getElementById("search-clear").innerHTML = Icons.close;
  document.getElementById("btn-quick-download").innerHTML = `${Icons.download}<span>Descargar</span>`;
  document.getElementById("btn-appearance").innerHTML = Icons.palette;
  document.getElementById("btn-add-folder").innerHTML = `${Icons.folder}<span>+ Carpeta</span>`;
  document.getElementById("btn-rescan").innerHTML = Icons.refresh;
  document.getElementById("btn-close-right").innerHTML = Icons.close;
  document.getElementById("btn-shuffle").innerHTML = Icons.shuffle;
  document.getElementById("btn-prev").innerHTML = Icons.prev;
  document.getElementById("btn-play").innerHTML = Icons.play;
  document.getElementById("btn-next").innerHTML = Icons.next;
  document.getElementById("btn-repeat").innerHTML = Icons.repeat;
  document.getElementById("btn-eq").innerHTML = Icons.sliders;
  document.getElementById("btn-vinyl").innerHTML = Icons.album;
  document.getElementById("btn-toggle-canvas").innerHTML = Icons.canvas;
  document.getElementById("btn-toggle-queue").innerHTML = Icons.queue;
  document.getElementById("btn-mini-player").innerHTML = Icons.miniPlayer;
  document.getElementById("btn-cinema").innerHTML = Icons.expand;
  document.getElementById("btn-mute").innerHTML = Icons.volumeHigh;
  document.getElementById("player-add-playlist").innerHTML = Icons.plus;
  document.getElementById("player-more").innerHTML = Icons.more;
  document.getElementById("drop-overlay-icon").innerHTML = Icons.canvas;
  document.querySelectorAll(".modal-close.icon-btn-sm").forEach((b) => {
    b.innerHTML = Icons.close;
  });
}

const VALID_LAYOUTS = [
  "spotify",
  "apple-top",
  "dock-floating",
  "studio-deck",
  "canvas-cinema",
  "vinyl-retro",
];
const VALID_PALETTES = [
  "emerald",
  "crimson",
  "oled-cyan",
  "amber-vinyl",
  "violet-neon",
  "rose-gold",
  "ocean-blue",
  "adaptive",
];

function applyAppearance(layoutName, paletteName) {
  const layout = VALID_LAYOUTS.includes(layoutName) ? layoutName : "spotify";
  const palette = VALID_PALETTES.includes(paletteName) ? paletteName : "emerald";
  document.documentElement.setAttribute("data-layout", layout);
  document.documentElement.setAttribute("data-palette", palette);
}

function updateTopbarIndicators() {
  const upd = state.updateInfo;
  const hasUpdate = Boolean(upd && upd.update_available);
  const pill = document.getElementById("btn-update-pill");
  const dot = document.getElementById("sidebar-update-dot");
  if (pill) {
    if (hasUpdate) {
      pill.style.display = "inline-flex";
      pill.innerHTML = `${Icons.download}<span>Actualizar v${escapeHtml(upd.latest_version)}</span>`;
    } else {
      pill.style.display = "none";
    }
  }
  if (dot) dot.style.display = hasUpdate ? "block" : "none";

  const dlBtn = document.getElementById("btn-quick-download");
  if (dlBtn) {
    dlBtn.style.display = state.library.ytdlp_available ? "inline-flex" : "none";
  }

  const eqBtn = document.getElementById("btn-eq");
  if (eqBtn) {
    const dspActive =
      Boolean(state.config.eq_enabled) ||
      Boolean(state.config.loudness_normalize) ||
      (state.config.crossfade_secs || 0) > 0;
    eqBtn.classList.toggle("active", dspActive);
  }
}

// ======================= Sidebar & Navigation =======================
function renderSidebar() {
  const lib = state.library;
  document.getElementById("nav-count-songs").textContent = String(lib.tracks.length);
  document.getElementById("nav-count-artists").textContent = String(lib.artists.length);
  document.getElementById("nav-count-albums").textContent = String(lib.albums.length);
  updateTopbarIndicators();

  document.querySelectorAll("[data-nav]").forEach((btn) => {
    const target = btn.dataset.nav;
    const active =
      state.view.type === target ||
      (target === "artists" && state.view.type === "artist") ||
      (target === "albums" && state.view.type === "album");
    btn.classList.toggle("active", active);
  });

  const likedCount = lib.tracks.filter((t) => t.liked).length;
  const plContainer = document.getElementById("sidebar-playlists");
  const prevPlScrollTop = plContainer.scrollTop;
  const prevPlScrollLeft = plContainer.scrollLeft;

  const playlistsHtml = lib.playlists
    .map((pl) => {
      const isAct = state.view.type === "playlist" && state.view.param === pl.id;
      return `
        <button class="playlist-row ${isAct ? "active" : ""}" data-open-playlist="${pl.id}" title="${escapeHtml(pl.name)}">
          <div class="playlist-thumb">
            ${playlistArtworkHtml(pl)}
          </div>
          <div class="tile-meta">
            <span class="tile-title">${escapeHtml(pl.name)}</span>
            <span class="tile-sub">Playlist · ${pl.track_ids.length} temas</span>
          </div>
        </button>
      `;
    })
    .join("");

  plContainer.innerHTML = `
    <button class="liked-tile ${state.view.type === "liked" ? "active" : ""}" id="sidebar-liked-btn" title="Tus Me Gusta">
      <div class="liked-thumb">${Icons.heartFilled}</div>
      <div class="tile-meta">
        <span class="tile-title">Tus Me Gusta</span>
        <span class="tile-sub">Playlist · ${likedCount} ${likedCount === 1 ? "canción" : "canciones"}</span>
      </div>
    </button>
    ${playlistsHtml}
  `;

  plContainer.querySelector("#sidebar-liked-btn")?.addEventListener("click", () => {
    callbacks.navigateTo("liked");
  });
  plContainer.querySelectorAll("[data-open-playlist]").forEach((btn) => {
    btn.addEventListener("click", () => callbacks.navigateTo("playlist", btn.dataset.openPlaylist));
  });
  plContainer.scrollTop = prevPlScrollTop;
  plContainer.scrollLeft = prevPlScrollLeft;

  document.getElementById("btn-back").disabled = !canGoBack();
  document.getElementById("btn-forward").disabled = !canGoForward();
}

function renderRightPanel(forceCanvas = false) {
  const ws = document.getElementById("workspace");
  const mode = state.rightDrawerMode;
  ws.classList.toggle("right-hidden", mode === "hidden");

  document.getElementById("btn-toggle-canvas").classList.toggle("active", mode === "canvas");
  document.getElementById("btn-toggle-queue").classList.toggle("active", mode === "queue");

  document.querySelectorAll("[data-right-tab]").forEach((tab) => {
    tab.classList.toggle("active", tab.dataset.rightTab === mode);
  });

  if (mode === "hidden") return;

  const body = document.getElementById("right-body");
  if (mode === "canvas") {
    renderNowPlayingCanvas(body, callbacks, forceCanvas);
  } else if (mode === "queue") {
    const prevQueueScroll = body.scrollTop;
    renderQueuePanel(body, callbacks);
    body.scrollTop = prevQueueScroll;
  }
}

// ======================= Floating Multi-Select Action Bar =======================
function renderSelectionBar() {
  const bar = document.getElementById("selection-bar");
  const count = state.selectedTrackIds.size;
  if (count === 0) {
    bar.classList.remove("open");
    return;
  }

  const inPlaylistId = state.view.type === "playlist" ? state.view.param : null;
  bar.classList.add("open");
  bar.innerHTML = `
    <div style="display:flex;align-items:center;gap:10px;">
      <span style="font-size:13.5px;font-weight:800;color:var(--accent);">${count}</span>
      <span style="font-size:13px;font-weight:600;">${count === 1 ? "canción seleccionada" : "canciones seleccionadas"}</span>
      <button class="section-link" id="sel-select-all">Todas</button>
    </div>
    <div class="selection-bar-actions">
      <button class="btn-primary" id="sel-add-playlist" style="height:32px;padding:0 14px;font-size:12.5px;">
        ${Icons.plus}
        <span>Añadir a playlist</span>
      </button>
      <button class="btn-ghost" id="sel-add-queue">${Icons.queue}<span>A la cola</span></button>
      <button class="btn-ghost" id="sel-like-all">${Icons.heart}<span>Me gusta</span></button>
      ${
        inPlaylistId
          ? `<button class="btn-ghost" id="sel-remove-pl" style="color:var(--danger);">${Icons.trash}<span>Quitar</span></button>`
          : ""
      }
      <button class="icon-btn-sm" id="sel-clear" title="Cancelar selección (Esc)">${Icons.close}</button>
    </div>
  `;

  bar.querySelector("#sel-select-all")?.addEventListener("click", () => {
    const listEl = document.querySelector("#main-scroll [data-track-queue]");
    if (!listEl) return;
    for (const id of listEl.dataset.trackQueue.split(",").filter(Boolean)) {
      state.selectedTrackIds.add(id);
    }
    renderMainView(document.getElementById("main-scroll"), callbacks);
    renderSelectionBar();
  });

  bar.querySelector("#sel-add-playlist")?.addEventListener("click", (e) => {
    e.stopPropagation();
    const rect = e.currentTarget.getBoundingClientRect();
    openPlaylistPickerMenu([...state.selectedTrackIds], rect.left, rect.top - 220);
  });

  bar.querySelector("#sel-add-queue")?.addEventListener("click", async () => {
    const ids = [...state.selectedTrackIds];
    state.playback = await invoke("add_tracks_to_queue", { trackIds: ids });
    clearSelection();
    toast(`${ids.length} canciones añadidas a la cola`);
    if (state.rightDrawerMode === "queue") renderRightPanel();
  });

  bar.querySelector("#sel-like-all")?.addEventListener("click", async () => {
    const ids = [...state.selectedTrackIds];
    await invoke("set_like_batch", { trackIds: ids, liked: true });
    clearSelection();
    toast(`${ids.length} canciones agregadas a Tus Me Gusta`);
  });

  bar.querySelector("#sel-remove-pl")?.addEventListener("click", async () => {
    if (!inPlaylistId) return;
    const ids = [...state.selectedTrackIds];
    await invoke("remove_tracks_from_playlist", { playlistId: inPlaylistId, trackIds: ids });
    clearSelection();
    toast(`${ids.length} canciones quitadas de la playlist`);
  });

  bar.querySelector("#sel-clear")?.addEventListener("click", () => clearSelection());
}

function clearSelection() {
  state.selectMode = false;
  state.selectedTrackIds.clear();
  state.lastSelectedId = null;
  renderSelectionBar();
  renderMainView(document.getElementById("main-scroll"), callbacks);
}

function renderAll(forceCanvas = false) {
  renderSidebar();
  renderMainView(document.getElementById("main-scroll"), callbacks);
  renderSelectionBar();
  updatePlayerBar();
  renderRightPanel(forceCanvas);
  renderCinemaOverlay(document.getElementById("cinema-overlay"), callbacks);
  renderVinylOverlay(document.getElementById("vinyl-overlay"), callbacks);
  if (state.miniPlayer) renderMiniPlayer(callbacks);
}

// ======================= Context Menus (Single & Batch Playlist Picker) =======================
function closeContextMenu() {
  document.getElementById("context-menu").classList.remove("open");
}

function openPlaylistPickerMenu(trackIdOrIds, x, y) {
  const ids = Array.isArray(trackIdOrIds) ? trackIdOrIds : [trackIdOrIds];
  if (!ids.length) return;
  const isBatch = ids.length > 1;
  const menu = document.getElementById("context-menu");

  const items = state.library.playlists.length
    ? state.library.playlists
        .map((pl) => {
          const allIn = ids.every((id) => pl.track_ids.includes(id));
          return `
            <button class="ctx-item" data-pick-pl="${pl.id}" data-in="${allIn ? "1" : "0"}">
              ${allIn ? `<span style="color:var(--accent);">${Icons.check}</span>` : Icons.playlist}
              <span style="flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escapeHtml(pl.name)}</span>
            </button>
          `;
        })
        .join("")
    : `<div style="padding:8px 10px;font-size:12px;color:var(--text-muted);">Todavía no creaste ninguna playlist.</div>`;

  menu.innerHTML = `
    <div class="ctx-label">${isBatch ? `Añadir ${ids.length} canciones a:` : "Añadir a playlist"}</div>
    ${items}
    <div class="ctx-sep"></div>
    <button class="ctx-item" data-pick-new-pl="1" style="color:var(--accent);font-weight:700;">
      ${Icons.plus}
      <span>${isBatch ? `Nueva playlist con estas ${ids.length}` : "Nueva playlist con esta canción"}</span>
    </button>
  `;

  menu.classList.add("open");
  const rect = menu.getBoundingClientRect();
  const left = Math.min(Math.max(8, x), window.innerWidth - rect.width - 10);
  const top = Math.min(Math.max(8, y), window.innerHeight - rect.height - 10);
  menu.style.left = `${left}px`;
  menu.style.top = `${top}px`;

  menu.querySelectorAll("[data-pick-pl]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      closeContextMenu();
      const plId = btn.dataset.pickPl;
      const allIn = btn.dataset.in === "1";
      const plName = state.library.playlists.find((p) => p.id === plId)?.name || "playlist";
      if (!isBatch && allIn) {
        await invoke("remove_track_from_playlist", { playlistId: plId, trackId: ids[0] });
        toast(`Quitada de "${plName}"`);
      } else {
        const added = await invoke("add_tracks_to_playlist", { playlistId: plId, trackIds: ids });
        if (isBatch) {
          clearSelection();
          toast(`${added} ${added === 1 ? "canción añadida" : "canciones añadidas"} a "${plName}"`);
        } else {
          toast(`Añadida a "${plName}"`);
        }
      }
    });
  });

  menu.querySelector("[data-pick-new-pl]")?.addEventListener("click", () => {
    closeContextMenu();
    openPlaylistModal(null, ids);
  });
}

function openTrackContextMenu(trackId, x, y, playlistCtxId = null) {
  const track = getTrack(trackId);
  if (!track) return;
  const menu = document.getElementById("context-menu");

  const playlistItems = `
    <div class="ctx-sep"></div>
    <div class="ctx-label">Añadir a playlist</div>
    ${state.library.playlists
      .map((pl) => {
        const alreadyIn = pl.track_ids.includes(trackId);
        return `<button class="ctx-item" data-ctx-add-pl="${pl.id}" data-in="${alreadyIn ? "1" : "0"}">${alreadyIn ? `<span style="color:var(--accent);">${Icons.check}</span>` : Icons.playlist}<span>${escapeHtml(pl.name)}</span></button>`;
      })
      .join("")}
    <button class="ctx-item" data-ctx="new-pl-with-track" style="color:var(--accent);">${Icons.plus}<span>Nueva playlist con esta canción</span></button>
  `;

  menu.innerHTML = `
    <button class="ctx-item" data-ctx="play">${Icons.play}<span>Reproducir ahora</span></button>
    <button class="ctx-item" data-ctx="play-next">${Icons.queue}<span>Reproducir a continuación</span></button>
    <button class="ctx-item" data-ctx="add-queue">${Icons.plus}<span>Añadir a la cola</span></button>
    <div class="ctx-sep"></div>
    <button class="ctx-item" data-ctx="canvas">${Icons.canvas}<span>${track.canvas_url ? "Editar / Recortar Canvas (10s+)" : "Agregar Canvas (10s+)"}</span></button>
    ${track.canvas_url ? `<button class="ctx-item danger" data-ctx="clear-canvas">${Icons.trash}<span>Quitar Canvas</span></button>` : ""}
    <button class="ctx-item" data-ctx="pick-cover">${Icons.camera}<span>Cambiar portada</span></button>
    ${track.has_custom_cover ? `<button class="ctx-item" data-ctx="clear-cover">${Icons.refresh}<span>Restaurar portada original</span></button>` : ""}
    <div class="ctx-sep"></div>
    <button class="ctx-item" data-ctx="like">${track.liked ? Icons.heartFilled : Icons.heart}<span>${track.liked ? "Quitar de Me gusta" : "Agregar a Me gusta"}</span></button>
    <button class="ctx-item" data-ctx="edit-meta">${Icons.edit}<span>Editar título / artista</span></button>
    <button class="ctx-item" data-ctx="explorer">${Icons.folder}<span>Ver archivo en carpeta</span></button>
    ${playlistCtxId ? `<button class="ctx-item danger" data-ctx="remove-from-pl">${Icons.trash}<span>Quitar de esta playlist</span></button>` : ""}
    ${playlistItems}
  `;

  menu.classList.add("open");
  const rect = menu.getBoundingClientRect();
  const left = Math.min(Math.max(8, x), window.innerWidth - rect.width - 10);
  const top = Math.min(Math.max(8, y), window.innerHeight - rect.height - 10);
  menu.style.left = `${left}px`;
  menu.style.top = `${top}px`;

  menu.querySelector('[data-ctx="play"]')?.addEventListener("click", () => {
    closeContextMenu();
    callbacks.playTrack(trackId, null);
  });
  menu.querySelector('[data-ctx="play-next"]')?.addEventListener("click", async () => {
    closeContextMenu();
    state.playback = await invoke("play_next_in_queue", { trackId });
    toast(`"${track.title}" sonará a continuación`);
    if (state.rightDrawerMode === "queue") renderRightPanel();
  });
  menu.querySelector('[data-ctx="add-queue"]')?.addEventListener("click", async () => {
    closeContextMenu();
    state.playback = await invoke("add_to_queue", { trackId });
    toast("Añadida a la cola");
    if (state.rightDrawerMode === "queue") renderRightPanel();
  });
  menu.querySelector('[data-ctx="canvas"]')?.addEventListener("click", () => {
    closeContextMenu();
    callbacks.openCanvasStudio(trackId);
  });
  menu.querySelector('[data-ctx="clear-canvas"]')?.addEventListener("click", async () => {
    closeContextMenu();
    await callbacks.clearCanvas(trackId);
  });
  menu.querySelector('[data-ctx="pick-cover"]')?.addEventListener("click", async () => {
    closeContextMenu();
    await callbacks.pickTrackCover(trackId);
  });
  menu.querySelector('[data-ctx="clear-cover"]')?.addEventListener("click", async () => {
    closeContextMenu();
    await callbacks.clearTrackCover(trackId);
  });
  menu.querySelector('[data-ctx="like"]')?.addEventListener("click", () => {
    closeContextMenu();
    callbacks.toggleLike(trackId);
  });
  menu.querySelector('[data-ctx="edit-meta"]')?.addEventListener("click", () => {
    closeContextMenu();
    openEditTrackModal(trackId);
  });
  menu.querySelector('[data-ctx="explorer"]')?.addEventListener("click", () => {
    closeContextMenu();
    invoke("open_in_explorer", { path: track.path }).catch(() => {});
  });
  menu.querySelector('[data-ctx="remove-from-pl"]')?.addEventListener("click", async () => {
    closeContextMenu();
    await invoke("remove_track_from_playlist", { playlistId: playlistCtxId, trackId });
    toast("Canción quitada de la playlist");
  });
  menu.querySelector('[data-ctx="new-pl-with-track"]')?.addEventListener("click", () => {
    closeContextMenu();
    openPlaylistModal(null, [trackId]);
  });
  menu.querySelectorAll("[data-ctx-add-pl]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      closeContextMenu();
      const plId = btn.dataset.ctxAddPl;
      const alreadyIn = btn.dataset.in === "1";
      const plName = state.library.playlists.find((p) => p.id === plId)?.name || "playlist";
      if (alreadyIn) {
        await invoke("remove_track_from_playlist", { playlistId: plId, trackId });
        toast(`Quitada de "${plName}"`);
      } else {
        await invoke("add_track_to_playlist", { playlistId: plId, trackId });
        toast(`Añadida a "${plName}"`);
      }
    });
  });
}

// ======================= Playlist & Track Metadata Modals =======================
let editingPlaylistId = null;
let pendingTracksForNewPlaylist = [];

function openPlaylistModal(playlistId = null, initialTrackIds = []) {
  editingPlaylistId = playlistId;
  pendingTracksForNewPlaylist = Array.isArray(initialTrackIds)
    ? initialTrackIds
    : initialTrackIds
      ? [initialTrackIds]
      : [];
  const heading = document.getElementById("modal-playlist-heading");
  const nameIn = document.getElementById("pl-name-input");
  const descIn = document.getElementById("pl-desc-input");

  if (playlistId) {
    const pl = state.library.playlists.find((p) => p.id === playlistId);
    heading.textContent = "Editar playlist";
    nameIn.value = pl?.name || "";
    descIn.value = pl?.description || "";
  } else if (pendingTracksForNewPlaylist.length > 1) {
    heading.textContent = `Nueva playlist (${pendingTracksForNewPlaylist.length} canciones)`;
    nameIn.value = "";
    descIn.value = "";
  } else if (pendingTracksForNewPlaylist.length === 1) {
    heading.textContent = "Nueva playlist con esta canción";
    nameIn.value = "";
    descIn.value = "";
  } else {
    heading.textContent = "Nueva playlist";
    nameIn.value = "";
    descIn.value = "";
  }
  document.getElementById("modal-playlist").classList.add("open");
  setTimeout(() => nameIn.focus(), 40);
}

let editingTrackId = null;

function openEditTrackModal(trackId) {
  const track = getTrack(trackId);
  if (!track) return;
  editingTrackId = trackId;
  document.getElementById("edit-title-input").value = track.title;
  document.getElementById("edit-artist-input").value = track.artist;
  document.getElementById("edit-album-input").value = track.album;
  document.getElementById("modal-track-edit").classList.add("open");
  setTimeout(() => document.getElementById("edit-title-input").focus(), 40);
}

// ======================= Shared Callbacks =======================
/** Con la ventana de descarga cerrada, el avance queda a la vista en el botón de arriba. */
function renderDownloadButton() {
  const label = state.downloading
    ? `Descargando ${Math.round(state.downloadProgress?.percent || 0)}%`
    : "Descargar";
  const span = document.querySelector("#btn-quick-download span");
  if (span) span.textContent = label;
}

const callbacks = {
  navigateTo(type, param = null) {
    state.selectMode = false;
    state.selectedTrackIds.clear();
    state.lastSelectedId = null;
    state.sortBy = "default";
    state.sortDir = "asc";
    navigate(type, param, true);
    renderSidebar();
    renderMainView(document.getElementById("main-scroll"), callbacks);
    renderSelectionBar();
    document.getElementById("main-scroll").scrollTop = 0;
  },

  openArtist(name) {
    callbacks.navigateTo("artist", name);
  },

  toggleSort(col) {
    if (col === "default") {
      state.sortBy = "default";
      state.sortDir = "asc";
    } else if (state.sortBy === col) {
      state.sortDir = state.sortDir === "asc" ? "desc" : "asc";
    } else {
      state.sortBy = col;
      state.sortDir = "asc";
    }
    renderMainView(document.getElementById("main-scroll"), callbacks);
  },

  toggleSelectMode() {
    state.selectMode = !state.selectMode;
    if (!state.selectMode) {
      state.selectedTrackIds.clear();
      state.lastSelectedId = null;
    }
    renderSelectionBar();
    renderMainView(document.getElementById("main-scroll"), callbacks);
  },

  handleTrackSelect(trackId, visibleIds, { shiftKey }) {
    const checkboxesAlreadyShown =
      state.selectMode || document.querySelector("#main-scroll [data-select-box]") !== null;

    if (shiftKey && state.lastSelectedId && visibleIds.includes(state.lastSelectedId)) {
      const a = visibleIds.indexOf(state.lastSelectedId);
      const b = visibleIds.indexOf(trackId);
      const [start, end] = a < b ? [a, b] : [b, a];
      for (let i = start; i <= end; i++) {
        state.selectedTrackIds.add(visibleIds[i]);
      }
    } else {
      if (state.selectedTrackIds.has(trackId)) {
        state.selectedTrackIds.delete(trackId);
      } else {
        state.selectedTrackIds.add(trackId);
      }
      state.lastSelectedId = trackId;
    }

    const shouldStillShowCheckboxes = state.selectMode || state.selectedTrackIds.size > 0;
    renderSelectionBar();

    if (checkboxesAlreadyShown && shouldStillShowCheckboxes) {
      // Update checkboxes & row highlights in place — zero DOM rebuild, zero scroll jump!
      document.querySelectorAll("#main-scroll [data-track-row]").forEach((row) => {
        const isSel = state.selectedTrackIds.has(row.dataset.trackRow);
        row.classList.toggle("selected", isSel);
        const box = row.querySelector("[data-select-box]");
        if (box) {
          box.classList.toggle("checked", isSel);
          box.innerHTML = isSel ? Icons.check : "";
        }
      });
    } else {
      renderMainView(document.getElementById("main-scroll"), callbacks);
    }
  },

  async playTrack(trackId, queueIds) {
    try {
      const status = await invoke("play_track", {
        trackId,
        queueIds: queueIds && queueIds.length ? queueIds : null,
      });
      applyPlaybackUpdate(status);
      // In Vinilo Retro UI layout, picking a song expands straight into the big Vinyl Player!
      if (state.config.ui_layout === "vinyl-retro" && !state.miniPlayer && !state.vinylMode) {
        callbacks.toggleVinylMode(true);
      }
    } catch (e) {
      toast(`Error al reproducir: ${e}`, "err");
    }
  },

  async togglePlayPause() {
    try {
      const status = await invoke("toggle_play_pause");
      applyPlaybackUpdate(status);
    } catch (e) {
      toast(`Error: ${e}`, "err");
    }
  },

  async toggleMute() {
    applyPlaybackUpdate(await invoke("toggle_mute"));
  },

  async toggleShuffle() {
    applyPlaybackUpdate(await invoke("toggle_shuffle"));
  },

  async cycleRepeat() {
    applyPlaybackUpdate(await invoke("cycle_repeat"));
  },

  async setVolume(volume) {
    applyPlaybackUpdate(await invoke("set_volume", { volume }));
  },

  async nextTrack() {
    applyPlaybackUpdate(await invoke("next_track"));
  },

  async prevTrack() {
    applyPlaybackUpdate(await invoke("prev_track"));
  },

  async seekTo(secs) {
    applyPlaybackUpdate(await invoke("seek_to", { positionSecs: secs }));
  },

  async toggleLike(trackId) {
    const liked = await invoke("toggle_like", { trackId });
    const t = getTrack(trackId);
    if (t) t.liked = liked;
    invalidatePlayerCache();
    invalidateCanvasCache();
    invalidateMiniCache();
    invalidateVinylCache();
    renderAll(true);
    toast(liked ? "Agregada a Tus Me Gusta" : "Quitada de Tus Me Gusta");
  },

  switchRightTab(mode) {
    state.rightDrawerMode = mode;
    renderRightPanel(true);
  },

  toggleCinema(open) {
    if (open && !getCurrentTrack()) {
      toast("Reproducí una canción para abrir el Modo Cine", "err");
      return;
    }
    if (open && state.vinylMode) {
      state.vinylMode = false;
      document.getElementById("btn-vinyl")?.classList.remove("active");
      renderVinylOverlay(document.getElementById("vinyl-overlay"), callbacks);
    }
    state.fullscreenCanvas = open;
    renderCinemaOverlay(document.getElementById("cinema-overlay"), callbacks);
  },

  toggleVinylMode(open) {
    if (open && !getCurrentTrack()) {
      toast("Reproducí una canción para abrir el Modo Vinilo", "err");
      return;
    }
    if (open && state.fullscreenCanvas) {
      state.fullscreenCanvas = false;
      renderCinemaOverlay(document.getElementById("cinema-overlay"), callbacks);
    }
    state.vinylMode = open;
    document.getElementById("btn-vinyl")?.classList.toggle("active", open);
    renderVinylOverlay(document.getElementById("vinyl-overlay"), callbacks);
  },

  async toggleMiniPlayer(enabled) {
    const isNowMini = await invoke("set_mini_player", { enabled });
    state.miniPlayer = isNowMini;
    document.body.classList.toggle("is-mini-player", isNowMini);
    document.getElementById("btn-mini-player")?.classList.toggle("active", isNowMini);
    if (isNowMini) {
      if (state.vinylMode) {
        state.vinylMode = false;
        document.getElementById("btn-vinyl")?.classList.remove("active");
        renderVinylOverlay(document.getElementById("vinyl-overlay"), callbacks);
      }
      invalidateMiniCache();
      renderMiniPlayer(callbacks);
    } else {
      renderAll(true);
    }
    updatePowerState();
  },

  openEqModal() {
    document.getElementById("modal-eq").classList.add("open");
    renderEqModal(callbacks);
  },

  async saveAudioDsp(partial, rerenderModal = true) {
    const next = {
      eq_enabled: partial.eq_enabled ?? state.config.eq_enabled,
      eq_preset: partial.eq_preset ?? state.config.eq_preset,
      eq_bands: partial.eq_bands ?? state.config.eq_bands,
      loudness_normalize: partial.loudness_normalize ?? state.config.loudness_normalize,
      crossfade_secs: partial.crossfade_secs ?? state.config.crossfade_secs,
    };
    state.config = { ...state.config, ...next };
    updateTopbarIndicators();
    if (rerenderModal) renderEqModal(callbacks);
    if (state.view.type === "settings") {
      renderMainView(document.getElementById("main-scroll"), callbacks);
    }
    await invoke("set_audio_dsp", {
      eqEnabled: next.eq_enabled,
      eqPreset: next.eq_preset,
      eqBands: next.eq_bands,
      loudnessNormalize: next.loudness_normalize,
      crossfadeSecs: next.crossfade_secs,
    });
  },

  openMultiAdd(playlistId) {
    openMultiAddModal(playlistId, callbacks);
  },

  openQuickDownload() {
    openQuickDownloadModal(callbacks);
  },

  async startQuickDownload(req) {
    if (!req.url || !req.url.trim()) {
      toast("Pegá un enlace válido para descargar", "err");
      return;
    }
    state.downloading = true;
    state.downloadProgress = { stage: "starting", percent: 5, detail: "Iniciando descarga..." };
    renderQuickDownloadModal(callbacks);
    try {
      const snap = await invoke("quick_download_track", { request: req });
      setLibrary(snap);
      invalidateCanvasCache();
      renderAll(true);
      document.getElementById("modal-download").classList.remove("open");
      toast("¡Canción descargada y agregada a tu biblioteca!");
    } catch (e) {
      const cancelled = String(e).includes("cancelada");
      toast(cancelled ? "Descarga cancelada" : `Error al descargar: ${e}`, cancelled ? undefined : "err");
    } finally {
      state.downloading = false;
      state.downloadProgress = null;
      renderQuickDownloadModal(callbacks);
      renderDownloadButton();
    }
  },

  inspectPlaylist(url) {
    return invoke("inspect_playlist_url", { url });
  },

  async startPlaylistDownload(req) {
    state.downloading = true;
    state.downloadProgress = { stage: "starting", percent: 0, detail: "Iniciando descarga..." };
    showPlaylistResult(null, callbacks);
    renderDownloadButton();
    let result = null;
    try {
      result = await invoke("download_playlist", { request: req });
      const failed = result.failed.length;
      toast(
        result.cancelled
          ? `Descarga cancelada: ${result.downloaded} canciones nuevas`
          : `"${result.title}": ${result.downloaded} canciones nuevas${failed ? `, ${failed} fallaron` : ""}`,
        failed && !result.cancelled ? "err" : undefined
      );
    } catch (e) {
      toast(`Error al descargar la playlist: ${e}`, "err");
    } finally {
      state.downloading = false;
      state.downloadProgress = null;
      showPlaylistResult(result, callbacks);
      renderDownloadButton();
    }
  },

  async cancelDownload() {
    await invoke("cancel_download").catch(() => {});
  },

  async setCanvasInMusicFolder(enabled) {
    await callbacks.updatePreferences({ canvas_in_music_folder: enabled });
    if (!enabled) return;
    const res = await invoke("sync_music_canvas_folder").catch(() => null);
    if (!res) {
      toast("No se pudieron copiar los videos a tu carpeta de música", "err");
    } else {
      const total = res.copied + res.already_there;
      toast(`${total} ${total === 1 ? "video listo" : "videos listos"} en la carpeta Canvas de tu música`);
    }
  },

  openTrackContextMenu,
  openPlaylistPicker: openPlaylistPickerMenu,

  async addTrackToPlaylist(playlistId, trackId) {
    await invoke("add_track_to_playlist", { playlistId, trackId });
    const plName = state.library.playlists.find((p) => p.id === playlistId)?.name || "playlist";
    toast(`Añadida a "${plName}"`);
  },

  async addTracksToPlaylist(playlistId, trackIds) {
    const added = await invoke("add_tracks_to_playlist", { playlistId, trackIds });
    const plName = state.library.playlists.find((p) => p.id === playlistId)?.name || "playlist";
    toast(`${added} ${added === 1 ? "canción añadida" : "canciones añadidas"} a "${plName}"`);
  },

  async reorderPlaylist(playlistId, fromIndex, toIndex) {
    await invoke("reorder_playlist_tracks", { playlistId, fromIndex, toIndex });
  },

  async reorderQueue(fromIndex, toIndex) {
    state.playback = await invoke("reorder_queue", { fromIndex, toIndex });
    renderRightPanel();
  },

  async pickPlaylistCover(playlistId) {
    try {
      const snap = await invoke("pick_playlist_cover", { playlistId });
      if (snap) {
        setLibrary(snap);
        renderAll(true);
        toast("Foto de playlist actualizada");
      }
    } catch (e) {
      toast(`No se pudo cambiar la foto: ${e}`, "err");
    }
  },

  async clearPlaylistCover(playlistId) {
    const snap = await invoke("clear_playlist_cover", { playlistId });
    setLibrary(snap);
    renderAll(true);
    toast("Foto personalizada quitada");
  },

  async pickArtistCover(artistName) {
    try {
      const snap = await invoke("pick_artist_cover", { artistName });
      if (snap) {
        setLibrary(snap);
        renderAll(true);
        toast(`Foto de ${artistName} actualizada`);
      }
    } catch (e) {
      toast(`No se pudo cambiar la foto: ${e}`, "err");
    }
  },

  async clearArtistCover(artistName) {
    const snap = await invoke("clear_artist_cover", { artistName });
    setLibrary(snap);
    renderAll(true);
    toast("Foto de artista restaurada");
  },

  async pickTrackCover(trackId) {
    try {
      const snap = await invoke("pick_track_cover", { trackId });
      if (snap) {
        setLibrary(snap);
        invalidatePlayerCache();
        invalidateCanvasCache();
        invalidateMiniCache();
        renderAll(true);
        toast("Portada de la canción actualizada");
      }
    } catch (e) {
      toast(`No se pudo cambiar la portada: ${e}`, "err");
    }
  },

  async clearTrackCover(trackId) {
    const snap = await invoke("clear_track_cover", { trackId });
    setLibrary(snap);
    invalidatePlayerCache();
    invalidateCanvasCache();
    invalidateMiniCache();
    invalidateVinylCache();
    renderAll(true);
    toast("Portada original restaurada");
  },

  openCanvasStudio(trackId, initialProbe = null) {
    openCanvasStudioModal(trackId, initialProbe, {
      pickCanvasVideo: async () => {
        try {
          return await invoke("pick_canvas_video");
        } catch (e) {
          toast(`No se pudo leer el video: ${e}`, "err");
          return null;
        }
      },
      trimAndSetCanvas: async (req) => {
        try {
          const snap = await invoke("trim_and_set_canvas", { request: req });
          setLibrary(snap);
          invalidateCanvasCache();
          invalidateMiniCache();
          renderAll(true);
          toast(`Canvas de ${req.duration_secs}s guardado`);
          return true;
        } catch (e) {
          toast(`Error al recortar Canvas: ${e}`, "err");
          return false;
        }
      },
      attachCanvasDirect: async (tid, sourceVideoPath) => {
        try {
          const snap = await invoke("attach_canvas_direct_cmd", {
            trackId: tid,
            sourceVideoPath,
          });
          setLibrary(snap);
          invalidateCanvasCache();
          invalidateMiniCache();
          renderAll(true);
          toast("Canvas asignado correctamente");
          return true;
        } catch (e) {
          toast(`Error al asignar Canvas: ${e}`, "err");
          return false;
        }
      },
      clearCanvas: callbacks.clearCanvas,
    });
  },

  async clearCanvas(trackId) {
    const snap = await invoke("clear_track_canvas", { trackId });
    setLibrary(snap);
    invalidateCanvasCache();
    invalidateMiniCache();
    renderAll(true);
    toast("Canvas quitado");
  },

  async removeFromQueue(index) {
    state.playback = await invoke("remove_from_queue", { index });
    renderRightPanel();
  },

  async addFolder() {
    try {
      const snap = await invoke("add_music_folder");
      if (snap) {
        setLibrary(snap);
        renderAll(true);
        toast(`Biblioteca actualizada (${snap.tracks.length} canciones)`);
      }
    } catch (e) {
      toast(`Error al agregar carpeta: ${e}`, "err");
    }
  },

  async exportCanvases() {
    try {
      const res = await invoke("export_canvases_for_phone");
      if (!res) return;
      const parts = [];
      if (res.copied) parts.push(`${res.copied} copiados (${formatBytes(res.total_bytes)})`);
      if (res.already_there) parts.push(`${res.already_there} ya estaban`);
      if (res.failed) parts.push(`${res.failed} no se pudieron copiar`);
      toast(`Videos para el celu: ${parts.join(" · ")}`, res.failed ? "err" : undefined);
    } catch (e) {
      toast(`No se pudieron exportar los videos: ${e}`, "err");
    }
  },

  async removeFolder(folder) {
    const snap = await invoke("remove_music_folder", { folder });
    setLibrary(snap);
    renderAll(true);
    toast("Carpeta eliminada de la biblioteca");
  },

  async rescanLibrary() {
    const snap = await invoke("rescan_library");
    setLibrary(snap);
    invalidateCanvasCache();
    renderAll(true);
    toast(`Escaneo completo: ${snap.tracks.length} canciones`);
  },

  async setDownloadAnyFormat(formatVariant) {
    try {
      const snap = await invoke("set_download_any_format", { formatVariant });
      setLibrary(snap);
      state.config.preferred_download_any_format = formatVariant;
      renderAll();
      if (snap.download_any_running) {
        toast(`Guardado en ${formatVariant} — reiniciá Download Any para aplicarlo`);
      } else {
        toast(`Download Any configurado en ${formatVariant}`);
      }
    } catch (e) {
      toast(`No se pudo actualizar Download Any: ${e}`, "err");
    }
  },

  async setUiLayout(layoutName) {
    applyAppearance(layoutName, state.config.ui_palette);
    await callbacks.updatePreferences({ ui_layout: layoutName });
    if (document.getElementById("modal-appearance")?.classList.contains("open")) {
      renderAppearanceModal(callbacks);
    }
  },

  async setUiPalette(paletteName) {
    applyAppearance(state.config.ui_layout, paletteName);
    await callbacks.updatePreferences({ ui_palette: paletteName });
    if (document.getElementById("modal-appearance")?.classList.contains("open")) {
      renderAppearanceModal(callbacks);
    }
  },

  openAppearance() {
    openAppearanceModal(callbacks);
  },

  async checkUpdates(silent = false) {
    if (state.updateChecking) return;
    state.updateChecking = true;
    if (state.view.type === "settings") {
      renderMainView(document.getElementById("main-scroll"), callbacks);
    }
    try {
      const res = await invoke("check_for_updates");
      state.updateInfo = res;
      updateTopbarIndicators();
      if (res.update_available) {
        toast(`¡Nueva versión disponible: Play Any v${res.latest_version}!`);
      } else if (!silent) {
        toast(`Ya tenés la última versión (v${res.current_version})`);
      }
    } catch (e) {
      if (!silent) toast(`No se pudo buscar actualizaciones: ${e}`, "err");
    } finally {
      state.updateChecking = false;
      if (state.view.type === "settings") {
        renderMainView(document.getElementById("main-scroll"), callbacks);
      }
    }
  },

  async installUpdate() {
    const url = state.updateInfo?.asset_download_url;
    if (!url || state.updateInstalling) return;
    state.updateInstalling = true;
    state.updateProgress = {
      stage: "downloading",
      percent: 10,
      detail: "Iniciando descarga desde GitHub...",
    };
    if (state.view.type === "settings") {
      renderMainView(document.getElementById("main-scroll"), callbacks);
    }
    try {
      await invoke("install_update", { downloadUrl: url });
    } catch (e) {
      state.updateInstalling = false;
      state.updateProgress = null;
      toast(`Error al actualizar: ${e}`, "err");
      if (state.view.type === "settings") {
        renderMainView(document.getElementById("main-scroll"), callbacks);
      }
    }
  },

  openExternalUrl(url) {
    invoke("open_external_url", { url }).catch(() => {});
  },

  async updatePreferences(partial) {
    state.config = { ...state.config, ...partial };
    const snap = await invoke("update_preferences", {
      autoMatchCanvasById: partial.auto_match_canvas_by_id ?? null,
      canvasInMusicFolder: partial.canvas_in_music_folder ?? null,
      syncDownloadAnyFolder: partial.sync_download_any_folder ?? null,
      showCanvasPanel: partial.show_canvas_panel ?? null,
      uiTheme: null,
      uiLayout: partial.ui_layout ?? null,
      uiPalette: partial.ui_palette ?? null,
      autoCheckUpdates: partial.auto_check_updates ?? null,
      minimizeToTray: partial.minimize_to_tray ?? null,
      discordRpcEnabled: partial.discord_rpc_enabled ?? null,
    });
    setLibrary(snap);
    invalidateCanvasCache();
    renderAll(true);
  },

  openEditPlaylist(playlistId) {
    openPlaylistModal(playlistId);
  },

  async deletePlaylist(playlistId) {
    await invoke("delete_playlist", { playlistId });
    if (state.view.type === "playlist" && state.view.param === playlistId) {
      callbacks.navigateTo("home");
    }
    toast("Playlist eliminada");
  },
};

// ======================= Background / Gaming Power-Saver =======================
let windowFocused = true;

function updatePowerState() {
  // Keep Mini-Player alive while visible; otherwise freeze animations/video when unfocused or hidden
  const shouldIdle = document.hidden || (!windowFocused && !state.miniPlayer);
  if (state.bgIdle === shouldIdle) return;
  state.bgIdle = shouldIdle;
  document.body.classList.toggle("bg-idle", shouldIdle);
  syncCanvasVideoPlayback();
  syncVinylPowerState();
  if (!shouldIdle) {
    updatePlayerBar();
    if (state.vinylMode) renderVinylOverlay(document.getElementById("vinyl-overlay"), callbacks);
    if (state.fullscreenCanvas) renderCinemaOverlay(document.getElementById("cinema-overlay"), callbacks);
    if (state.miniPlayer) renderMiniPlayer(callbacks);
  }
}

function bindPowerSavingListeners() {
  document.addEventListener("visibilitychange", updatePowerState);
  window.addEventListener("blur", () => {
    windowFocused = false;
    updatePowerState();
  });
  window.addEventListener("focus", () => {
    windowFocused = true;
    updatePowerState();
  });
}

// ======================= Playback State Sync =======================
let lastTrackIdForAmbient = null;

function applyPlaybackUpdate(status) {
  if (!status) return;
  if (typeof status.seq === "number" && status.seq < state.lastPlaybackSeq) {
    return;
  }
  if (typeof status.seq === "number") {
    state.lastPlaybackSeq = status.seq;
  }

  const prevTrackId = state.playback.track_id;
  const prevPlaying = state.playback.is_playing;
  // Lightweight playback ticks omit the full queue array to avoid cloning/serializing it every tick
  const mergedQueue = Array.isArray(status.queue) ? status.queue : state.playback.queue;
  state.playback = { ...status, queue: mergedQueue };

  // When hidden in tray and track/play state didn't change, skip all DOM & GPU work!
  if (document.hidden && prevTrackId === status.track_id && prevPlaying === status.is_playing) {
    return;
  }

  const track = getCurrentTrack();
  if (track && prevTrackId !== status.track_id) {
    track.last_played_unix = Math.floor(Date.now() / 1000);
    track.play_count = (track.play_count || 0) + 1;
  }
  if (track && track.id !== lastTrackIdForAmbient) {
    lastTrackIdForAmbient = track.id;
    updateAmbientFromCover(track.cover_url);
  }

  updatePlayerBar();

  if (prevTrackId !== status.track_id) {
    renderRightPanel(true);
    if (!state.miniPlayer) {
      renderMainView(document.getElementById("main-scroll"), callbacks);
    }
  } else if (prevPlaying !== status.is_playing) {
    syncCanvasVideoPlayback();
    if (state.rightDrawerMode === "queue") {
      renderRightPanel();
    }
  }

  if (state.fullscreenCanvas) {
    renderCinemaOverlay(document.getElementById("cinema-overlay"), callbacks);
  }
  if (state.vinylMode) {
    renderVinylOverlay(document.getElementById("vinyl-overlay"), callbacks);
  }
  if (state.miniPlayer) {
    renderMiniPlayer(callbacks);
  }
}

// ======================= Global Shell Events =======================
function bindShellEvents() {
  document.querySelectorAll("[data-nav]").forEach((btn) => {
    btn.addEventListener("click", () => callbacks.navigateTo(btn.dataset.nav));
  });

  document.getElementById("btn-back").addEventListener("click", () => {
    if (goBack()) {
      clearSelection();
      renderSidebar();
    }
  });
  document.getElementById("btn-forward").addEventListener("click", () => {
    if (goForward()) {
      clearSelection();
      renderSidebar();
    }
  });

  const searchInput = document.getElementById("search-input");
  const searchClear = document.getElementById("search-clear");
  searchInput.addEventListener("input", () => {
    state.searchQuery = searchInput.value;
    searchClear.style.display = state.searchQuery ? "grid" : "none";
    if (state.view.type === "home" || state.view.type === "settings" || state.view.type === "stats") {
      navigate("songs", null, false);
      renderSidebar();
    }
    renderMainView(document.getElementById("main-scroll"), callbacks);
  });
  searchClear.addEventListener("click", () => {
    searchInput.value = "";
    state.searchQuery = "";
    searchClear.style.display = "none";
    renderMainView(document.getElementById("main-scroll"), callbacks);
  });

  document.querySelectorAll("#format-filters [data-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.formatFilter = btn.dataset.filter;
      document
        .querySelectorAll("#format-filters [data-filter]")
        .forEach((b) => b.classList.toggle("active", b === btn));
      if (state.view.type === "settings" || state.view.type === "stats") {
        navigate("songs", null, true);
        renderSidebar();
      }
      renderMainView(document.getElementById("main-scroll"), callbacks);
    });
  });

  document.getElementById("btn-update-pill").addEventListener("click", () => {
    callbacks.navigateTo("settings");
  });
  document.getElementById("btn-quick-download").addEventListener("click", () => {
    callbacks.openQuickDownload();
  });
  document.getElementById("btn-appearance").addEventListener("click", () => {
    callbacks.openAppearance();
  });
  document.getElementById("btn-add-folder").addEventListener("click", () => callbacks.addFolder());
  document.getElementById("btn-rescan").addEventListener("click", () => callbacks.rescanLibrary());
  document.getElementById("btn-new-playlist").addEventListener("click", () => openPlaylistModal(null));

  document.querySelectorAll("[data-right-tab]").forEach((tab) => {
    tab.addEventListener("click", () => callbacks.switchRightTab(tab.dataset.rightTab));
  });
  document.getElementById("btn-close-right").addEventListener("click", () => {
    state.rightDrawerMode = "hidden";
    renderRightPanel();
  });
  document.getElementById("btn-eq").addEventListener("click", () => callbacks.openEqModal());
  document.getElementById("btn-vinyl").addEventListener("click", () => callbacks.toggleVinylMode(!state.vinylMode));
  document.getElementById("btn-eq-reset").addEventListener("click", () => {
    callbacks.saveAudioDsp({
      eq_enabled: false,
      eq_preset: "flat",
      eq_bands: [...EQ_PRESETS.flat.bands],
      loudness_normalize: false,
      crossfade_secs: 0,
    });
  });
  document.getElementById("btn-toggle-canvas").addEventListener("click", () => {
    state.rightDrawerMode = state.rightDrawerMode === "canvas" ? "hidden" : "canvas";
    renderRightPanel(true);
  });
  document.getElementById("btn-toggle-queue").addEventListener("click", () => {
    state.rightDrawerMode = state.rightDrawerMode === "queue" ? "hidden" : "queue";
    renderRightPanel(true);
  });
  document.getElementById("btn-mini-player").addEventListener("click", () => {
    callbacks.toggleMiniPlayer(!state.miniPlayer);
  });
  document.getElementById("btn-cinema").addEventListener("click", () => {
    callbacks.toggleCinema(!state.fullscreenCanvas);
  });
  document.getElementById("player-cover").addEventListener("click", () => {
    if (!getCurrentTrack()) return;
    if (state.config.ui_layout === "vinyl-retro") callbacks.toggleVinylMode(true);
    else callbacks.toggleCinema(true);
  });
  document.getElementById("player-artist").addEventListener("click", (e) => {
    const artist = e.currentTarget.dataset.artist;
    if (artist) callbacks.openArtist(artist);
  });
  document.getElementById("player-like").addEventListener("click", () => {
    const t = getCurrentTrack();
    if (t) callbacks.toggleLike(t.id);
  });
  document.getElementById("player-add-playlist").addEventListener("click", (e) => {
    e.stopPropagation();
    const t = getCurrentTrack();
    if (!t) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const y = rect.top < 240 ? rect.bottom + 8 : rect.top - 220;
    openPlaylistPickerMenu(t.id, rect.left, y);
  });
  document.getElementById("player-more").addEventListener("click", (e) => {
    e.stopPropagation();
    const t = getCurrentTrack();
    if (!t) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const y = rect.top < 360 ? rect.bottom + 8 : rect.top - 340;
    openTrackContextMenu(t.id, rect.left, y, null);
  });
  document.getElementById("player-left").addEventListener("contextmenu", (e) => {
    const t = getCurrentTrack();
    if (!t) return;
    e.preventDefault();
    const y = e.clientY < 320 ? e.clientY + 8 : e.clientY - 260;
    openTrackContextMenu(t.id, e.clientX, y, null);
  });

  document.getElementById("btn-play").addEventListener("click", (e) => {
    e.currentTarget.blur();
    callbacks.togglePlayPause();
  });
  document.getElementById("btn-next").addEventListener("click", () => callbacks.nextTrack());
  document.getElementById("btn-prev").addEventListener("click", () => callbacks.prevTrack());
  document.getElementById("btn-shuffle").addEventListener("click", async () => {
    applyPlaybackUpdate(await invoke("toggle_shuffle"));
  });
  document.getElementById("btn-repeat").addEventListener("click", async () => {
    applyPlaybackUpdate(await invoke("cycle_repeat"));
  });
  document.getElementById("btn-mute").addEventListener("click", () => callbacks.toggleMute());

  const seekEl = document.getElementById("seek-slider");
  seekEl.addEventListener("pointerdown", () => {
    state.isSeeking = true;
  });
  seekEl.addEventListener("input", () => {
    state.isSeeking = true;
    const dur = state.playback.duration_secs || getCurrentTrack()?.duration_secs || 0;
    const ratio = Number(seekEl.value) / 1000;
    seekEl.style.setProperty("--pct", `${(ratio * 100).toFixed(2)}%`);
    document.getElementById("time-current").textContent = formatTime(ratio * dur);
  });
  seekEl.addEventListener("change", async () => {
    const dur = state.playback.duration_secs || getCurrentTrack()?.duration_secs || 0;
    const target = (Number(seekEl.value) / 1000) * dur;
    state.isSeeking = false;
    await callbacks.seekTo(target);
  });

  const volEl = document.getElementById("volume-slider");
  volEl.addEventListener("input", async () => {
    const pct = Number(volEl.value);
    volEl.style.setProperty("--pct", `${pct}%`);
    applyPlaybackUpdate(await invoke("set_volume", { volume: pct / 100 }));
  });

  // Delegated modal close
  document.addEventListener("click", (e) => {
    const btn = e.target.closest("[data-close]");
    if (!btn) return;
    const modal = document.getElementById(btn.dataset.close);
    if (modal) {
      modal.querySelectorAll("video").forEach((v) => v.pause());
      modal.classList.remove("open");
    }
  });
  document.querySelectorAll(".modal-backdrop").forEach((backdrop) => {
    backdrop.addEventListener("click", (e) => {
      if (e.target === backdrop) {
        backdrop.querySelectorAll("video").forEach((v) => v.pause());
        backdrop.classList.remove("open");
      }
    });
  });

  // Save playlist (single or batch tracks!)
  document.getElementById("btn-save-playlist").addEventListener("click", async () => {
    const name = document.getElementById("pl-name-input").value.trim();
    const description = document.getElementById("pl-desc-input").value.trim();
    if (!name) {
      toast("Ingresá un nombre para la playlist", "err");
      return;
    }
    if (editingPlaylistId) {
      await invoke("rename_playlist", { playlistId: editingPlaylistId, name, description });
      toast("Playlist actualizada");
    } else {
      const pl = await invoke("create_playlist", { name, description });
      if (pendingTracksForNewPlaylist.length > 0) {
        const added = await invoke("add_tracks_to_playlist", {
          playlistId: pl.id,
          trackIds: pendingTracksForNewPlaylist,
        });
        pendingTracksForNewPlaylist = [];
        clearSelection();
        toast(`Playlist "${pl.name}" creada con ${added} ${added === 1 ? "canción" : "canciones"}`);
      } else {
        toast(`Playlist "${pl.name}" creada`);
      }
      callbacks.navigateTo("playlist", pl.id);
    }
    document.getElementById("modal-playlist").classList.remove("open");
  });

  // Save track metadata edit
  document.getElementById("btn-save-track-edit").addEventListener("click", async () => {
    if (!editingTrackId) return;
    const title = document.getElementById("edit-title-input").value.trim();
    const artist = document.getElementById("edit-artist-input").value.trim();
    const album = document.getElementById("edit-album-input").value.trim();
    const snap = await invoke("update_track_metadata", {
      trackId: editingTrackId,
      title: title || null,
      artist: artist || null,
      album: album || null,
    });
    setLibrary(snap);
    invalidatePlayerCache();
    invalidateCanvasCache();
    invalidateMiniCache();
    invalidateVinylCache();
    renderAll(true);
    document.getElementById("modal-track-edit").classList.remove("open");
    toast("Datos de la canción actualizados");
  });

  window.addEventListener("click", (e) => {
    if (
      !e.target.closest("#context-menu") &&
      !e.target.closest("[data-track-menu]") &&
      !e.target.closest("[data-card-menu]") &&
      !e.target.closest("[data-queue-menu-id]") &&
      !e.target.closest("#player-add-playlist") &&
      !e.target.closest("#player-more") &&
      !e.target.closest("#canvas-add-pl-btn") &&
      !e.target.closest("#canvas-more-btn") &&
      !e.target.closest("#vinyl-add-pl-btn") &&
      !e.target.closest("#vinyl-more-btn") &&
      !e.target.closest("#sel-add-playlist")
    ) {
      closeContextMenu();
    }
  });

  window.addEventListener("keydown", (e) => {
    const inInput =
      e.target.tagName === "INPUT" || e.target.tagName === "TEXTAREA" || e.target.isContentEditable;

    if (e.key === "Escape") {
      closeContextMenu();
      document.querySelectorAll(".modal-backdrop.open").forEach((m) => {
        m.querySelectorAll("video").forEach((v) => v.pause());
        m.classList.remove("open");
      });
      if (state.vinylMode) callbacks.toggleVinylMode(false);
      else if (state.fullscreenCanvas) callbacks.toggleCinema(false);
      else if (state.selectedTrackIds.size > 0 || state.selectMode) clearSelection();
      return;
    }
    if (inInput) return;

    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "m") {
      e.preventDefault();
      callbacks.toggleMiniPlayer(!state.miniPlayer);
    } else if (e.code === "Space") {
      e.preventDefault();
      callbacks.togglePlayPause();
    } else if (e.key === "/" && !e.ctrlKey) {
      e.preventDefault();
      searchInput.focus();
    } else if (e.key.toLowerCase() === "m") {
      callbacks.toggleMute();
    } else if (e.key.toLowerCase() === "v") {
      callbacks.toggleVinylMode(!state.vinylMode);
    } else if (e.key.toLowerCase() === "f") {
      callbacks.toggleCinema(!state.fullscreenCanvas);
    } else if (e.key.toLowerCase() === "l") {
      const t = getCurrentTrack();
      if (t) callbacks.toggleLike(t.id);
    } else if (e.key === "ArrowRight") {
      if (e.ctrlKey) callbacks.nextTrack();
      else callbacks.seekTo((state.playback.position_secs || 0) + 5);
    } else if (e.key === "ArrowLeft") {
      if (e.ctrlKey) callbacks.prevTrack();
      else callbacks.seekTo(Math.max(0, (state.playback.position_secs || 0) - 5));
    }
  });
}

// ======================= Native Drag & Drop & Tauri Events =======================
async function bindTauriEvents() {
  if (!tauriEvent) return;

  await tauriEvent.listen("playback-tick", (ev) => {
    if (typeof ev.payload?.window_in_front === "boolean" && ev.payload.window_in_front !== windowFocused) {
      windowFocused = ev.payload.window_in_front;
      updatePowerState();
    }
    applyPlaybackUpdate(ev.payload);
  });

  await tauriEvent.listen("window-power-state", (ev) => {
    windowFocused = Boolean(ev.payload);
    updatePowerState();
  });

  await tauriEvent.listen("library-updated", (ev) => {
    setLibrary(ev.payload);
    invalidatePlayerCache();
    invalidateCanvasCache();
    invalidateMiniCache();
    invalidateVinylCache();
    renderAll(true);
  });

  await tauriEvent.listen("update-progress", (ev) => {
    state.updateProgress = ev.payload;
    if (state.view.type === "settings") {
      renderMainView(document.getElementById("main-scroll"), callbacks);
    }
  });

  await tauriEvent.listen("download-progress", (ev) => {
    if (!state.downloading) return;
    state.downloadProgress = ev.payload;
    renderDownloadButton();
    updateDownloadProgress(ev.payload);
  });

  // Commands triggered from the Steam-style Tray Menu or Windows Taskbar Jump List
  await tauriEvent.listen("app-command", (ev) => {
    const cmd = String(ev.payload || "");
    if (cmd.startsWith("nav:")) {
      const target = cmd.slice(4);
      if (state.vinylMode) callbacks.toggleVinylMode(false);
      if (state.fullscreenCanvas) callbacks.toggleCinema(false);
      if (state.miniPlayer) callbacks.toggleMiniPlayer(false);
      callbacks.navigateTo(target);
    } else if (cmd === "open-vinyl") {
      if (state.miniPlayer) callbacks.toggleMiniPlayer(false);
      if (!getCurrentTrack() && state.library.tracks.length > 0) {
        callbacks.playTrack(
          state.library.tracks[0].id,
          state.library.tracks.map((t) => t.id)
        );
      }
      setTimeout(() => callbacks.toggleVinylMode(true), 120);
    } else if (cmd === "toggle-mini") {
      callbacks.toggleMiniPlayer(!state.miniPlayer);
    }
  });

  const dropOverlay = document.getElementById("drop-overlay");
  const dropSub = document.getElementById("drop-overlay-sub");

  await tauriEvent.listen("tauri://drag-enter", () => {
    const cur = getCurrentTrack();
    dropSub.textContent = cur
      ? `Soltá un video/GIF para crear un Canvas de 10s+ para "${cur.title}".`
      : "Reproducí una canción primero y soltá un video/GIF para asignarle su Canvas.";
    dropOverlay.classList.add("open");
  });

  await tauriEvent.listen("tauri://drag-leave", () => {
    dropOverlay.classList.remove("open");
  });

  await tauriEvent.listen("tauri://drag-drop", async (ev) => {
    dropOverlay.classList.remove("open");
    const paths = ev.payload?.paths || [];
    if (!paths.length) return;

    const videoExts = /\.(mp4|webm|mov|mkv|gif|m4v)$/i;
    const videoPath = paths.find((p) => videoExts.test(p));
    if (videoPath) {
      const targetTrack = getCurrentTrack() || state.library.tracks[0];
      if (!targetTrack) {
        toast("Agregá primero alguna canción para asignarle el Canvas", "err");
        return;
      }
      try {
        const probe = await invoke("probe_canvas_video", { path: videoPath });
        callbacks.openCanvasStudio(targetTrack.id, probe);
      } catch (e) {
        toast(`No se pudo abrir el video: ${e}`, "err");
      }
    } else {
      await callbacks.rescanLibrary();
    }
  });
}

// ======================= Bootstrap =======================
async function boot() {
  mountStaticIcons();
  bindShellEvents();
  bindPowerSavingListeners();
  navigate("home", null, true);

  try {
    const [lib, cfg, pb] = await Promise.all([
      invoke("get_library"),
      invoke("get_config"),
      invoke("get_playback_status"),
    ]);
    setLibrary(lib);
    state.config = cfg;
    state.playback = pb;
    state.lastPlaybackSeq = pb.seq || 0;
    state.rightDrawerMode = cfg.show_canvas_panel ? "canvas" : "hidden";
    applyAppearance(cfg.ui_layout, cfg.ui_palette);

    await bindTauriEvents();
    renderAll(true);

    if (cfg.auto_check_updates) {
      setTimeout(() => callbacks.checkUpdates(true), 3000);
    }
  } catch (e) {
    console.error("Error inicializando Play Any:", e);
    toast(`Error inicializando: ${e}`, "err");
  }
}

boot();
