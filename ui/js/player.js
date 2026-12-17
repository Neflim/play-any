import { Icons, eqBarsHtml } from "./icons.js";
import {
  state,
  getTrack,
  getCurrentTrack,
  mediaUrl,
  formatTime,
  escapeHtml,
  codecClass,
} from "./state.js";

let lastPlayerTrackKey = "";
let lastPlayIconState = null;
let lastRepeatIconState = null;
let lastVolIconState = null;
let lastVolPct = -1;
let lastTimeTotalStr = "";
let lastTimeCurStr = "";
let lastSeekVal = -1;
let lastRowHighlightKey = "";
let smoothedPulse = 0;
let lastAppliedPulse = -1;

export function updatePlayerBar() {
  const pb = state.playback;
  const track = getCurrentTrack();

  // Scoped audio-reactive pulse ONLY on the unblurred cover card (never on :root!),
  // and completely disabled while unfocused/hidden or when a Canvas video is playing.
  if (!state.bgIdle && state.rightDrawerMode === "canvas" && !state.miniPlayer && !state.vinylMode) {
    const artEl = document.querySelector("#active-canvas-stage .canvas-center-art");
    if (artEl) {
      const rawRms = pb.is_playing ? Math.min(1, (pb.rms_left + pb.rms_right) * 1.15) : 0;
      smoothedPulse += (rawRms - smoothedPulse) * 0.3;
      if (Math.abs(smoothedPulse - lastAppliedPulse) >= 0.015) {
        lastAppliedPulse = smoothedPulse;
        artEl.style.setProperty("--audio-pulse", smoothedPulse.toFixed(3));
      }
    }
  } else if (lastAppliedPulse !== 0) {
    lastAppliedPulse = 0;
    smoothedPulse = 0;
    const artEl = document.querySelector("#active-canvas-stage .canvas-center-art");
    if (artEl) artEl.style.setProperty("--audio-pulse", "0");
  }

  const key = track
    ? `${track.id}|${track.liked}|${track.title}|${track.artist}|${track.cover_url || ""}|${track.quality_badge}`
    : "NONE";

  if (key !== lastPlayerTrackKey) {
    lastPlayerTrackKey = key;
    const coverEl = document.getElementById("player-cover");
    const titleEl = document.getElementById("player-title");
    const artistEl = document.getElementById("player-artist");
    const badgeEl = document.getElementById("player-badge");
    const likeEl = document.getElementById("player-like");
    const addPlEl = document.getElementById("player-add-playlist");
    const moreEl = document.getElementById("player-more");

    if (track) {
      coverEl.innerHTML = track.cover_url
        ? `<img src="${mediaUrl(track.cover_url)}" alt="" />`
        : Icons.music;
      titleEl.textContent = track.title;
      artistEl.textContent = track.artist;
      artistEl.dataset.artist = track.artist;
      badgeEl.style.display = "inline-flex";
      badgeEl.className = `codec-badge ${codecClass(track.codec)}`;
      badgeEl.textContent = track.codec;
      likeEl.style.display = "grid";
      likeEl.innerHTML = track.liked ? Icons.heartFilled : Icons.heart;
      likeEl.classList.toggle("active", track.liked);
      if (addPlEl) addPlEl.style.display = "grid";
      if (moreEl) moreEl.style.display = "grid";
    } else {
      coverEl.innerHTML = Icons.music;
      titleEl.textContent = "Sin reproducción";
      artistEl.textContent = "Elegí una canción para empezar";
      artistEl.dataset.artist = "";
      badgeEl.style.display = "none";
      likeEl.style.display = "none";
      if (addPlEl) addPlEl.style.display = "none";
      if (moreEl) moreEl.style.display = "none";
    }
  }

  // Transport buttons — ONLY mutate innerHTML when state actually changes!
  // Replacing SVG innerHTML every 80ms while the mouse button is down causes WebView2 to drop clicks.
  const playBtn = document.getElementById("btn-play");
  if (lastPlayIconState !== pb.is_playing) {
    lastPlayIconState = pb.is_playing;
    playBtn.innerHTML = pb.is_playing ? Icons.pause : Icons.play;
  }

  const shuffleBtn = document.getElementById("btn-shuffle");
  shuffleBtn.classList.toggle("active", Boolean(pb.shuffle));

  const repeatBtn = document.getElementById("btn-repeat");
  if (lastRepeatIconState !== pb.repeat_mode) {
    lastRepeatIconState = pb.repeat_mode;
    repeatBtn.innerHTML = pb.repeat_mode === "one" ? Icons.repeatOne : Icons.repeat;
    repeatBtn.classList.toggle("active", pb.repeat_mode !== "off");
    repeatBtn.title =
      pb.repeat_mode === "one"
        ? "Repetir canción"
        : pb.repeat_mode === "all"
          ? "Repetir cola"
          : "Repetir desactivado";
  }

  // Volume & mute icon
  const muteBtn = document.getElementById("btn-mute");
  const vol = pb.muted ? 0 : pb.volume;
  const volState = vol <= 0.001 ? "mute" : vol < 0.45 ? "low" : "high";
  if (lastVolIconState !== volState) {
    lastVolIconState = volState;
    muteBtn.innerHTML =
      volState === "mute" ? Icons.volumeMute : volState === "low" ? Icons.volumeLow : Icons.volumeHigh;
  }

  const volSlider = document.getElementById("volume-slider");
  if (document.activeElement !== volSlider) {
    const volPct = Math.round((pb.muted ? 0 : pb.volume) * 100);
    if (volPct !== lastVolPct) {
      lastVolPct = volPct;
      volSlider.value = String(volPct);
      volSlider.style.setProperty("--pct", `${volPct}%`);
    }
  }

  // Seek bar & timestamps (only mutate DOM when displayed second or slider permille changes!)
  const dur = pb.duration_secs > 0 ? pb.duration_secs : track?.duration_secs || 0;
  const pos = pb.position_secs || 0;
  const durStr = formatTime(dur);
  if (durStr !== lastTimeTotalStr) {
    lastTimeTotalStr = durStr;
    document.getElementById("time-total").textContent = durStr;
  }

  if (!state.isSeeking) {
    const curStr = formatTime(pos);
    if (curStr !== lastTimeCurStr) {
      lastTimeCurStr = curStr;
      document.getElementById("time-current").textContent = curStr;
    }
    const ratio = dur > 0 ? Math.min(1, Math.max(0, pos / dur)) : 0;
    const val = Math.round(ratio * 1000);
    if (val !== lastSeekVal) {
      lastSeekVal = val;
      const seekEl = document.getElementById("seek-slider");
      seekEl.value = String(val);
      seekEl.style.setProperty("--pct", `${(ratio * 100).toFixed(1)}%`);
    }
  }

  // Only scan track rows when active track or playing state actually changed!
  const rowKey = `${pb.track_id || ""}|${pb.is_playing ? 1 : 0}`;
  if (rowKey !== lastRowHighlightKey) {
    lastRowHighlightKey = rowKey;
    syncActiveRowHighlights();
  }
}

export function syncActiveRowHighlights() {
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
            ${currentTrack.cover_url ? `<img src="${mediaUrl(currentTrack.cover_url)}" alt="" />` : Icons.music}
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
                ${track.cover_url ? `<img src="${mediaUrl(track.cover_url)}" alt="" />` : Icons.music}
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
  lastPlayerTrackKey = "";
  lastPlayIconState = null;
  lastRepeatIconState = null;
  lastVolIconState = null;
  lastVolPct = -1;
  lastTimeTotalStr = "";
  lastTimeCurStr = "";
  lastSeekVal = -1;
  lastRowHighlightKey = "";
  lastAppliedPulse = -1;
}
