import { Icons, eqBarsHtml } from "./icons.js";
import { updateAmbientFromCover } from "./colors.js";
import { syncTransport } from "./controls.js";
import {
  state,
  getTrack,
  getCurrentTrack,
  coverHtml,
  mediaUrl,
  trackKey,
  escapeHtml,
  codecClass,
} from "./state.js";

let lastTrackKey = null;
let lastRowHighlightKey = "";
let smoothedPulse = 0;

/** La portada del panel late con la música, solo si se está viendo. */
function updateCoverPulse() {
  const art = document.querySelector("#active-canvas-stage .canvas-center-art");
  if (!art) return;
  const pb = state.playback;
  const visible = !state.bgIdle && !state.miniPlayer && !state.vinylMode;
  const level = visible && pb.is_playing ? Math.min(1, (pb.rms_left + pb.rms_right) * 1.15) : 0;
  smoothedPulse = visible ? smoothedPulse + (level - smoothedPulse) * 0.3 : 0;
  const shown = smoothedPulse.toFixed(2);
  if (art.style.getPropertyValue("--audio-pulse") !== shown) {
    art.style.setProperty("--audio-pulse", shown);
  }
}

function renderPlayerTrack(track) {
  const el = (id) => document.getElementById(id);
  el("player-cover").innerHTML = coverHtml(track?.cover_url);
  el("player-title").textContent = track?.title ?? "Sin reproducción";
  el("player-artist").textContent = track?.artist ?? "Elegí una canción para empezar";
  el("player-artist").dataset.artist = track?.artist ?? "";
  el("player-badge").className = `codec-badge ${codecClass(track?.codec)}`;
  el("player-badge").textContent = track?.codec ?? "";
  el("player-badge").style.display = track ? "inline-flex" : "none";
  el("player-like").innerHTML = track?.liked ? Icons.heartFilled : Icons.heart;
  el("player-like").classList.toggle("active", Boolean(track?.liked));
  for (const id of ["player-like", "player-add-playlist", "player-more"]) {
    el(id).style.display = track ? "grid" : "none";
  }
}

export function updatePlayerBar() {
  updateCoverPulse();
  const track = getCurrentTrack();
  const key = trackKey(track);
  if (key !== lastTrackKey) {
    lastTrackKey = key;
    renderPlayerTrack(track);
    if (track) updateAmbientFromCover(mediaUrl(track.cover_url));
  }
  syncTransport("bar");

  // Las filas solo se recorren si cambió la canción o si se pausó
  const { track_id, is_playing } = state.playback;
  const rowKey = `${track_id || ""}|${is_playing}`;
  if (rowKey !== lastRowHighlightKey) {
    lastRowHighlightKey = rowKey;
    syncActiveRowHighlights();
  }
}

function syncActiveRowHighlights() {
  const activeId = state.playback.track_id;
  const playing = state.playback.is_playing;

  document.querySelectorAll("[data-track-row]").forEach((row) => {
    const id = row.dataset.trackRow;
    const isAct = id === activeId;
    const stateStr = isAct && playing ? "playing" : isAct ? "paused" : "idle";
    if (row.dataset.playVisual === stateStr) return;
    row.dataset.playVisual = stateStr;

    row.classList.toggle("active", isAct);
    row.classList.toggle("paused", isAct && !playing);
    const idxPlay = row.querySelector(".idx-play");
    if (idxPlay) {
      idxPlay.innerHTML = isAct && playing ? Icons.pause : Icons.play;
    }
  });

  document.querySelectorAll("[data-quick-play], [data-card-play]").forEach((card) => {
    if (!card.classList.contains("quick-card") && !card.classList.contains("media-card")) return;
    const id = card.dataset.quickPlay || card.dataset.cardPlay;
    const isActPlaying = id === activeId && playing;
    const stateStr = isActPlaying ? "playing" : "idle";
    if (card.dataset.playVisual === stateStr) return;
    card.dataset.playVisual = stateStr;

    card.classList.toggle("is-playing", isActPlaying);
    const fab = card.querySelector(".quick-card-play, .card-play-fab");
    if (fab) {
      fab.innerHTML = isActPlaying ? Icons.pause : Icons.play;
    }
  });
}

export function renderQueuePanel(container, callbacks) {
  const q = state.playback.queue || [];
  const curIdx = state.playback.queue_index;

  if (!q.length) {
    container.innerHTML = `
      <div class="empty-state" style="padding:36px 12px;">
        <div class="empty-icon">${Icons.queue}</div>
        <div class="empty-title" style="font-size:16px;">Cola vacía</div>
        <div class="empty-desc" style="font-size:12.5px;">Reproducí cualquier canción o playlist para llenar la cola.</div>
      </div>
    `;
    return;
  }

  const currentTrack = curIdx != null ? getTrack(q[curIdx]) : null;
  const upcoming = q
    .map((id, idx) => ({ id, idx, track: getTrack(id) }))
    .filter((item) => item.track && (curIdx == null || item.idx > curIdx));

  container.innerHTML = `
    ${
      currentTrack
        ? `
      <div class="info-card">
        <div class="info-card-title"><span>Sonando ahora</span></div>
        <div class="queue-item current" data-queue-track-id="${currentTrack.id}">
          <div class="track-thumb">
            ${coverHtml(currentTrack.cover_url)}
          </div>
          <div class="tile-meta" style="flex:1;">
            <div class="tile-title">${escapeHtml(currentTrack.title)}</div>
            <div class="tile-sub">${escapeHtml(currentTrack.artist)}</div>
          </div>
          <button class="queue-more" data-queue-menu-id="${currentTrack.id}" title="Más opciones / Añadir a playlist">
            ${Icons.more}
          </button>
          ${state.playback.is_playing ? eqBarsHtml() : ""}
        </div>
      </div>
    `
        : ""
    }

    <div class="info-card" style="flex:1;">
      <div class="info-card-title">
        <span>A continuación (${upcoming.length})</span>
      </div>
      <div class="queue-list">
        ${
          upcoming.length
            ? upcoming
                .slice(0, 60)
                .map(
                  ({ idx, track }) => `
            <div class="queue-item" draggable="true" data-queue-idx="${idx}" data-queue-play-id="${track.id}" data-queue-track-id="${track.id}">
              <div class="track-thumb" style="width:36px;height:36px;">
                ${coverHtml(track.cover_url)}
              </div>
              <div class="tile-meta" style="flex:1;">
                <div class="tile-title">${escapeHtml(track.title)}</div>
                <div class="tile-sub">${escapeHtml(track.artist)} · ${escapeHtml(track.codec)}</div>
              </div>
              <button class="queue-more" data-queue-menu-id="${track.id}" title="Más opciones / Añadir a playlist">
                ${Icons.more}
              </button>
              <button class="queue-remove" data-queue-remove-idx="${idx}" title="Quitar de la cola">
                ${Icons.close}
              </button>
            </div>
          `
                )
                .join("")
            : `<div style="font-size:12.5px;color:var(--text-muted);padding:8px 2px;">No quedan más canciones en la cola.</div>`
        }
      </div>
    </div>
  `;

  container.querySelectorAll("[data-queue-play-id]").forEach((el) => {
    el.addEventListener("click", (e) => {
      if (e.target.closest("[data-queue-remove-idx]") || e.target.closest("[data-queue-menu-id]")) return;
      callbacks.playTrack(el.dataset.queuePlayId, null);
    });
  });

  container.querySelectorAll("[data-queue-track-id]").forEach((el) => {
    el.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      callbacks.openTrackContextMenu(el.dataset.queueTrackId, e.clientX, e.clientY, null);
    });
  });

  container.querySelectorAll("[data-queue-menu-id]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const rect = btn.getBoundingClientRect();
      callbacks.openTrackContextMenu(btn.dataset.queueMenuId, rect.left - 190, rect.bottom + 4, null);
    });
  });

  container.querySelectorAll("[data-queue-remove-idx]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      callbacks.removeFromQueue(Number(btn.dataset.queueRemoveIdx));
    });
  });

  // Drag & Drop queue reordering
  let draggedQueueIdx = null;
  container.querySelectorAll("[data-queue-idx]").forEach((el) => {
    el.addEventListener("dragstart", () => {
      draggedQueueIdx = Number(el.dataset.queueIdx);
      el.classList.add("dragging");
    });
    el.addEventListener("dragend", () => {
      el.classList.remove("dragging");
      container.querySelectorAll(".drag-over-top,.drag-over-bottom").forEach((n) => {
        n.classList.remove("drag-over-top", "drag-over-bottom");
      });
    });
    el.addEventListener("dragover", (e) => {
      if (draggedQueueIdx === null) return;
      e.preventDefault();
      const targetIdx = Number(el.dataset.queueIdx);
      el.classList.toggle("drag-over-top", targetIdx < draggedQueueIdx);
      el.classList.toggle("drag-over-bottom", targetIdx > draggedQueueIdx);
    });
    el.addEventListener("dragleave", () => {
      el.classList.remove("drag-over-top", "drag-over-bottom");
    });
    el.addEventListener("drop", (e) => {
      e.preventDefault();
      const targetIdx = Number(el.dataset.queueIdx);
      el.classList.remove("drag-over-top", "drag-over-bottom");
      if (draggedQueueIdx !== null && draggedQueueIdx !== targetIdx) {
        callbacks.reorderQueue(draggedQueueIdx, targetIdx);
      }
      draggedQueueIdx = null;
    });
  });
}

export function invalidatePlayerCache() {
  lastTrackKey = null;
  lastRowHighlightKey = "";
}
