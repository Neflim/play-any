import { Icons } from "./icons.js";
import {
  state,
  setLibrary,
  getTrack,
  getCurrentTrack,
  mediaUrl,
  formatTime,
  escapeHtml,
  navigate,
  canGoBack,
  canGoForward,
  goBack,
  goForward,
} from "./state.js";
import { renderMainView } from "./views.js";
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
  document.getElementById("btn-add-folder").innerHTML = `${Icons.folder}<span>+ Carpeta</span>`;
  document.getElementById("btn-rescan").innerHTML = Icons.refresh;
  document.getElementById("btn-close-right").innerHTML = Icons.close;
  document.getElementById("btn-shuffle").innerHTML = Icons.shuffle;
  document.getElementById("btn-prev").innerHTML = Icons.prev;
  document.getElementById("btn-play").innerHTML = Icons.play;
  document.getElementById("btn-next").innerHTML = Icons.next;
  document.getElementById("btn-repeat").innerHTML = Icons.repeat;
  document.getElementById("btn-toggle-canvas").innerHTML = Icons.canvas;
  document.getElementById("btn-toggle-queue").innerHTML = Icons.queue;
  document.getElementById("btn-cinema").innerHTML = Icons.expand;
  document.getElementById("btn-mute").innerHTML = Icons.volumeHigh;
  document.getElementById("player-add-playlist").innerHTML = Icons.plus;
  document.getElementById("player-more").innerHTML = Icons.more;
  document.getElementById("drop-overlay-icon").innerHTML = Icons.canvas;
  document.querySelectorAll(".modal-close.icon-btn-sm").forEach((b) => {
    b.innerHTML = Icons.close;
  });
}

function applyTheme(themeName) {
  const valid = ["spotify", "apple-glass", "tidal-hifi", "canvas-focus"].includes(themeName)
    ? themeName
    : "spotify";
  document.documentElement.setAttribute("data-theme", valid);
}

function updateTopbarUpdateIndicators() {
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
  if (dot) {
    dot.style.display = hasUpdate ? "block" : "none";
  }
}

// ======================= Sidebar & Navigation Rendering =======================
function renderSidebar() {
  const lib = state.library;
  document.getElementById("nav-count-songs").textContent = String(lib.tracks.length);
  document.getElementById("nav-count-artists").textContent = String(lib.artists.length);
  document.getElementById("nav-count-albums").textContent = String(lib.albums.length);
  updateTopbarUpdateIndicators();

  // Active states for primary nav
  document.querySelectorAll("[data-nav]").forEach((btn) => {
    const target = btn.dataset.nav;
    const active =
      state.view.type === target ||
      (target === "artists" && state.view.type === "artist") ||
      (target === "albums" && state.view.type === "album");
    btn.classList.toggle("active", active);
  });

  // Liked Songs + Custom Playlists
  const likedCount = lib.tracks.filter((t) => t.liked).length;
  const plContainer = document.getElementById("sidebar-playlists");

  const playlistsHtml = lib.playlists
    .map((pl) => {
      const firstCover = pl.track_ids
        .map((id) => getTrack(id)?.cover_url)
        .find(Boolean);
      const isAct = state.view.type === "playlist" && state.view.param === pl.id;
      return `
        <button class="playlist-row ${isAct ? "active" : ""}" data-open-playlist="${pl.id}">
          <div class="playlist-thumb">
            ${firstCover ? `<img src="${mediaUrl(firstCover)}" alt="" />` : Icons.playlist}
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
    <button class="liked-tile ${state.view.type === "liked" ? "active" : ""}" id="sidebar-liked-btn">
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

  // History arrows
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
    renderQueuePanel(body, callbacks);
  }
}

function renderAll(forceCanvas = false) {
  renderSidebar();
  renderMainView(document.getElementById("main-scroll"), callbacks);
  updatePlayerBar();
  renderRightPanel(forceCanvas);
  renderCinemaOverlay(document.getElementById("cinema-overlay"), callbacks);
}

// ======================= Track Context Menu =======================
function closeContextMenu() {
  document.getElementById("context-menu").classList.remove("open");
}

function openPlaylistPickerMenu(trackId, x, y) {
  const track = getTrack(trackId);
  if (!track) return;
  const menu = document.getElementById("context-menu");

  const items = state.library.playlists.length
    ? state.library.playlists
        .map((pl) => {
          const alreadyIn = pl.track_ids.includes(trackId);
          return `
            <button class="ctx-item" data-pick-pl="${pl.id}" data-in="${alreadyIn ? "1" : "0"}">
              ${alreadyIn ? `<span style="color:var(--accent);">${Icons.check}</span>` : Icons.playlist}
              <span style="flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escapeHtml(pl.name)}</span>
            </button>
          `;
        })
        .join("")
    : `<div style="padding:8px 10px;font-size:12px;color:var(--text-muted);">Todavía no creaste ninguna playlist.</div>`;

  menu.innerHTML = `
    <div class="ctx-label">Añadir a playlist</div>
    ${items}
    <div class="ctx-sep"></div>
    <button class="ctx-item" data-pick-new-pl="1" style="color:var(--accent);font-weight:700;">
      ${Icons.plus}
      <span>Nueva playlist con esta canción</span>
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

  menu.querySelector("[data-pick-new-pl]")?.addEventListener("click", () => {
    closeContextMenu();
    openPlaylistModal(null, trackId);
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
    ${
      track.canvas_url
        ? `<button class="ctx-item danger" data-ctx="clear-canvas">${Icons.trash}<span>Quitar Canvas</span></button>`
        : ""
    }
    <div class="ctx-sep"></div>
    <button class="ctx-item" data-ctx="like">${track.liked ? Icons.heartFilled : Icons.heart}<span>${track.liked ? "Quitar de Me gusta" : "Agregar a Me gusta"}</span></button>
    <button class="ctx-item" data-ctx="edit-meta">${Icons.edit}<span>Editar título / artista</span></button>
    <button class="ctx-item" data-ctx="explorer">${Icons.folder}<span>Ver archivo en carpeta</span></button>
    ${
      playlistCtxId
        ? `<button class="ctx-item danger" data-ctx="remove-from-pl">${Icons.trash}<span>Quitar de esta playlist</span></button>`
        : ""
    }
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
    toast(`Añadida a la cola`);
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
    openPlaylistModal(null, trackId);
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
let pendingTrackForNewPlaylist = null;

function openPlaylistModal(playlistId = null, initialTrackId = null) {
  editingPlaylistId = playlistId;
  pendingTrackForNewPlaylist = initialTrackId;
  const heading = document.getElementById("modal-playlist-heading");
  const nameIn = document.getElementById("pl-name-input");
  const descIn = document.getElementById("pl-desc-input");

  if (playlistId) {
    const pl = state.library.playlists.find((p) => p.id === playlistId);
    heading.textContent = "Editar playlist";
    nameIn.value = pl?.name || "";
    descIn.value = pl?.description || "";
  } else {
    heading.textContent = initialTrackId ? "Nueva playlist con esta canción" : "Nueva playlist";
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
const callbacks = {
  navigateTo(type, param = null) {
    navigate(type, param, true);
    renderSidebar();
    renderMainView(document.getElementById("main-scroll"), callbacks);
    document.getElementById("main-scroll").scrollTop = 0;
  },

  openArtist(name) {
    callbacks.navigateTo("artist", name);
  },

  async playTrack(trackId, queueIds) {
    try {
      const status = await invoke("play_track", {
        trackId,
        queueIds: queueIds && queueIds.length ? queueIds : null,
      });
      applyPlaybackUpdate(status);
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

  async nextTrack() {
    const status = await invoke("next_track");
    applyPlaybackUpdate(status);
  },

  async prevTrack() {
    const status = await invoke("prev_track");
    applyPlaybackUpdate(status);
  },

  async seekTo(secs) {
    const status = await invoke("seek_to", { positionSecs: secs });
    applyPlaybackUpdate(status);
  },

  async toggleLike(trackId) {
    const liked = await invoke("toggle_like", { trackId });
    const t = getTrack(trackId);
    if (t) t.liked = liked;
    invalidatePlayerCache();
    invalidateCanvasCache();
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
    state.fullscreenCanvas = open;
    renderCinemaOverlay(document.getElementById("cinema-overlay"), callbacks);
  },

  openTrackContextMenu,
  openPlaylistPicker: openPlaylistPickerMenu,

  async addTrackToPlaylist(playlistId, trackId) {
    await invoke("add_track_to_playlist", { playlistId, trackId });
    const plName = state.library.playlists.find((p) => p.id === playlistId)?.name || "playlist";
    toast(`Añadida a "${plName}"`);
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

  async selectTheme(themeName) {
    applyTheme(themeName);
    await callbacks.updatePreferences({ ui_theme: themeName });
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
      updateTopbarUpdateIndicators();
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
      syncDownloadAnyFolder: partial.sync_download_any_folder ?? null,
      showCanvasPanel: partial.show_canvas_panel ?? null,
      uiTheme: partial.ui_theme ?? null,
      autoCheckUpdates: partial.auto_check_updates ?? null,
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

// ======================= Playback State Sync =======================
let lastTrackIdForAmbient = null;

function applyPlaybackUpdate(status) {
  if (!status) return;
  // Ignore out-of-order stale ticks so Pause/Play clicks never flicker or get overwritten!
  if (typeof status.seq === "number" && status.seq < state.lastPlaybackSeq) {
    return;
  }
  if (typeof status.seq === "number") {
    state.lastPlaybackSeq = status.seq;
  }

  const prevTrackId = state.playback.track_id;
  const prevPlaying = state.playback.is_playing;
  state.playback = status;

  const track = getCurrentTrack();
  if (track && prevTrackId !== status.track_id) {
    track.last_played_unix = Math.floor(Date.now() / 1000);
  }
  if (track && track.id !== lastTrackIdForAmbient) {
    lastTrackIdForAmbient = track.id;
    updateAmbientFromCover(track.cover_url);
  }

  updatePlayerBar();

  if (prevTrackId !== status.track_id) {
    renderRightPanel(true);
    renderMainView(document.getElementById("main-scroll"), callbacks);
  } else if (prevPlaying !== status.is_playing) {
    syncCanvasVideoPlayback();
    if (state.rightDrawerMode === "queue") {
      renderRightPanel();
    }
  }

  if (state.fullscreenCanvas) {
    renderCinemaOverlay(document.getElementById("cinema-overlay"), callbacks);
  }
}

// ======================= Global UI Event Wiring =======================
function bindShellEvents() {
  // Primary nav
  document.querySelectorAll("[data-nav]").forEach((btn) => {
    btn.addEventListener("click", () => callbacks.navigateTo(btn.dataset.nav));
  });

  // Back / Forward
  document.getElementById("btn-back").addEventListener("click", () => {
    if (goBack()) {
      renderSidebar();
      renderMainView(document.getElementById("main-scroll"), callbacks);
    }
  });
  document.getElementById("btn-forward").addEventListener("click", () => {
    if (goForward()) {
      renderSidebar();
      renderMainView(document.getElementById("main-scroll"), callbacks);
    }
  });

  // Search box
  const searchInput = document.getElementById("search-input");
  const searchClear = document.getElementById("search-clear");
  searchInput.addEventListener("input", () => {
    state.searchQuery = searchInput.value;
    searchClear.style.display = state.searchQuery ? "grid" : "none";
    if (state.view.type === "home" || state.view.type === "settings") {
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

  // Format filter pills (ALL / OPUS / FLAC / CANVAS)
  document.querySelectorAll("#format-filters [data-filter]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.formatFilter = btn.dataset.filter;
      document
        .querySelectorAll("#format-filters [data-filter]")
        .forEach((b) => b.classList.toggle("active", b === btn));
      if (state.view.type === "settings") {
        navigate("songs", null, true);
        renderSidebar();
      }
      renderMainView(document.getElementById("main-scroll"), callbacks);
    });
  });

  // Topbar actions
  document.getElementById("btn-update-pill").addEventListener("click", () => {
    callbacks.navigateTo("settings");
  });
  document.getElementById("btn-add-folder").addEventListener("click", () => callbacks.addFolder());
  document.getElementById("btn-rescan").addEventListener("click", () => callbacks.rescanLibrary());
  document.getElementById("btn-new-playlist").addEventListener("click", () => openPlaylistModal(null));

  // Right panel tabs & toggles
  document.querySelectorAll("[data-right-tab]").forEach((tab) => {
    tab.addEventListener("click", () => callbacks.switchRightTab(tab.dataset.rightTab));
  });
  document.getElementById("btn-close-right").addEventListener("click", () => {
    state.rightDrawerMode = "hidden";
    renderRightPanel();
  });
  document.getElementById("btn-toggle-canvas").addEventListener("click", () => {
    state.rightDrawerMode = state.rightDrawerMode === "canvas" ? "hidden" : "canvas";
    renderRightPanel(true);
  });
  document.getElementById("btn-toggle-queue").addEventListener("click", () => {
    state.rightDrawerMode = state.rightDrawerMode === "queue" ? "hidden" : "queue";
    renderRightPanel(true);
  });
  document.getElementById("btn-cinema").addEventListener("click", () => {
    callbacks.toggleCinema(!state.fullscreenCanvas);
  });
  document.getElementById("player-cover").addEventListener("click", () => {
    if (getCurrentTrack()) callbacks.toggleCinema(true);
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
    openPlaylistPickerMenu(t.id, rect.left, rect.top - 220);
  });
  document.getElementById("player-more").addEventListener("click", (e) => {
    e.stopPropagation();
    const t = getCurrentTrack();
    if (!t) return;
    const rect = e.currentTarget.getBoundingClientRect();
    openTrackContextMenu(t.id, rect.left, rect.top - 320, null);
  });
  document.getElementById("player-left").addEventListener("contextmenu", (e) => {
    const t = getCurrentTrack();
    if (!t) return;
    e.preventDefault();
    openTrackContextMenu(t.id, e.clientX, e.clientY - 260, null);
  });

  // Player transport controls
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
  document.getElementById("btn-mute").addEventListener("click", async () => {
    applyPlaybackUpdate(await invoke("toggle_mute"));
  });

  // Seek slider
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

  // Volume slider
  const volEl = document.getElementById("volume-slider");
  volEl.addEventListener("input", async () => {
    const pct = Number(volEl.value);
    volEl.style.setProperty("--pct", `${pct}%`);
    applyPlaybackUpdate(await invoke("set_volume", { volume: pct / 100 }));
  });

  // Modals close (delegated so dynamically rendered modal buttons always work)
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

  // Save playlist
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
      if (pendingTrackForNewPlaylist) {
        await invoke("add_track_to_playlist", {
          playlistId: pl.id,
          trackId: pendingTrackForNewPlaylist,
        });
        pendingTrackForNewPlaylist = null;
        toast(`Playlist "${pl.name}" creada con la canción`);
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
    renderAll(true);
    document.getElementById("modal-track-edit").classList.remove("open");
    toast("Datos de la canción actualizados");
  });

  // Close context menu on any outside click
  window.addEventListener("click", (e) => {
    if (
      !e.target.closest("#context-menu") &&
      !e.target.closest("[data-track-menu]") &&
      !e.target.closest("[data-card-menu]") &&
      !e.target.closest("[data-queue-menu-id]") &&
      !e.target.closest("#player-add-playlist") &&
      !e.target.closest("#player-more") &&
      !e.target.closest("#canvas-add-pl-btn") &&
      !e.target.closest("#canvas-more-btn")
    ) {
      closeContextMenu();
    }
  });

  // Keyboard shortcuts
  window.addEventListener("keydown", (e) => {
    const inInput =
      e.target.tagName === "INPUT" || e.target.tagName === "TEXTAREA" || e.target.isContentEditable;

    if (e.key === "Escape") {
      closeContextMenu();
      document.querySelectorAll(".modal-backdrop.open").forEach((m) => m.classList.remove("open"));
      if (state.fullscreenCanvas) callbacks.toggleCinema(false);
      return;
    }
    if (inInput) return;

    if (e.code === "Space") {
      e.preventDefault();
      callbacks.togglePlayPause();
    } else if (e.key === "/" && !e.ctrlKey) {
      e.preventDefault();
      searchInput.focus();
    } else if (e.key.toLowerCase() === "m") {
      invoke("toggle_mute").then(applyPlaybackUpdate);
    } else if (e.key.toLowerCase() === "f") {
      callbacks.toggleCinema(!state.fullscreenCanvas);
    } else if (e.key.toLowerCase() === "l") {
      const t = getCurrentTrack();
      if (t) callbacks.toggleLike(t.id);
    } else if (e.key === "ArrowRight") {
      if (e.ctrlKey) {
        callbacks.nextTrack();
      } else {
        callbacks.seekTo((state.playback.position_secs || 0) + 5);
      }
    } else if (e.key === "ArrowLeft") {
      if (e.ctrlKey) {
        callbacks.prevTrack();
      } else {
        callbacks.seekTo(Math.max(0, (state.playback.position_secs || 0) - 5));
      }
    }
  });
}

// ======================= Native Drag & Drop (Videos for Canvas!) =======================
async function bindTauriEvents() {
  if (!tauriEvent) return;

  await tauriEvent.listen("playback-tick", (ev) => {
    applyPlaybackUpdate(ev.payload);
  });

  await tauriEvent.listen("library-updated", (ev) => {
    setLibrary(ev.payload);
    invalidatePlayerCache();
    invalidateCanvasCache();
    renderAll(true);
  });

  await tauriEvent.listen("update-progress", (ev) => {
    state.updateProgress = ev.payload;
    if (state.view.type === "settings") {
      renderMainView(document.getElementById("main-scroll"), callbacks);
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
      // Maybe dropped an audio file or folder — rescan!
      await callbacks.rescanLibrary();
    }
  });
}

// ======================= Bootstrap =======================
async function boot() {
  mountStaticIcons();
  bindShellEvents();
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
    applyTheme(cfg.ui_theme);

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
