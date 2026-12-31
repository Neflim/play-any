import { bindTransport, currentDuration, syncTransport } from "./controls.js";
import { Icons } from "./icons.js";
import { bindLyrics, syncLyrics } from "./lyrics.js";
import { spectrumHtml, syncSpectrum } from "./spectrum.js";
import {
  state,
  getCurrentTrack,
  coverHtml,
  mediaUrl,
  trackKey,
  formatTime,
  escapeHtml,
  codecClass,
} from "./state.js";

// Geometry of the 270° circular progress arc around the vinyl platter
// Center (220, 220), Radius 202:
// Starts at 135° (bottom-left, 7:30) and sweeps clockwise 270° to 45° (bottom-right, 4:30)
const CX = 220;
const CY = 220;
const ARC_R = 202;
const START_DEG = 135;
const SWEEP_DEG = 270;
const ARC_LEN = 2 * Math.PI * ARC_R * (SWEEP_DEG / 360);

function polarToXY(deg, r = ARC_R) {
  const rad = (deg * Math.PI) / 180;
  return {
    x: CX + r * Math.cos(rad),
    y: CY + r * Math.sin(rad),
  };
}

const START_PT = polarToXY(START_DEG);
const END_PT = polarToXY(START_DEG + SWEEP_DEG);
const ARC_PATH_D = `M ${START_PT.x.toFixed(2)} ${START_PT.y.toFixed(2)} A ${ARC_R} ${ARC_R} 0 1 1 ${END_PT.x.toFixed(2)} ${END_PT.y.toFixed(2)}`;

// Rotational physics & interactive scrubbing state
const vinylAnim = {
  rafId: null,
  lastTs: 0,
  rotationDeg: 0,
  angularVel: 0, // deg/sec (33.3 RPM visual ~ 36 deg/s)
  scrubbingArc: false,
  scrubbingDisc: false,
  scrubSecs: 0,
  scrubStartSecs: 0,
  lastPointerAngle: 0,
};

let lastVinylTrackKey = "";

export function invalidateVinylCache() {
  lastVinylTrackKey = "";
}

function startSpinLoop() {
  if (vinylAnim.rafId !== null || state.bgIdle || document.hidden) return;
  vinylAnim.lastTs = performance.now();

  const step = (now) => {
    if (!state.vinylMode || state.bgIdle || document.hidden) {
      vinylAnim.rafId = null;
      return;
    }
    const dt = Math.min(0.05, Math.max(0, (now - vinylAnim.lastTs) / 1000));
    vinylAnim.lastTs = now;

    if (!vinylAnim.scrubbingDisc) {
      const targetVel = state.playback.is_playing ? 38.0 : 0.0;
      // Smooth turntable inertia on start & coast-to-stop on pause
      const blend = Math.min(1, dt * (state.playback.is_playing ? 4.8 : 5.8));
      vinylAnim.angularVel += (targetVel - vinylAnim.angularVel) * blend;
      if (Math.abs(vinylAnim.angularVel) < 0.05 && targetVel === 0) {
        vinylAnim.angularVel = 0;
        const rotator = document.getElementById("vinyl-rotator");
        if (rotator) {
          rotator.style.transform = `rotate(${vinylAnim.rotationDeg.toFixed(2)}deg)`;
        }
        // Stop 60fps rAF completely once turntable finishes coasting to a stop (0% idle GPU/CPU!)
        vinylAnim.rafId = null;
        return;
      }
      vinylAnim.rotationDeg = (vinylAnim.rotationDeg + vinylAnim.angularVel * dt) % 360;
    }

    const rotator = document.getElementById("vinyl-rotator");
    if (rotator) {
      rotator.style.transform = `rotate(${vinylAnim.rotationDeg.toFixed(2)}deg)`;
    }

    vinylAnim.rafId = requestAnimationFrame(step);
  };

  vinylAnim.rafId = requestAnimationFrame(step);
}

function stopSpinLoop() {
  if (vinylAnim.rafId !== null) {
    cancelAnimationFrame(vinylAnim.rafId);
    vinylAnim.rafId = null;
  }
}

export function syncVinylPowerState() {
  if (state.bgIdle || document.hidden || !state.vinylMode) {
    stopSpinLoop();
    return;
  }
  if (state.playback.is_playing || vinylAnim.angularVel > 0.05 || vinylAnim.scrubbingDisc) {
    startSpinLoop();
  }
}

function updateArcVisuals(overlayEl, posSecs, durSecs) {
  const ratio = durSecs > 0 ? Math.min(1, Math.max(0, posSecs / durSecs)) : 0;
  const fillPath = overlayEl.querySelector("#vinyl-arc-fill");
  const thumb = overlayEl.querySelector("#vinyl-arc-thumb");
  const glow = overlayEl.querySelector("#vinyl-arc-thumb-glow");
  const curLbl = overlayEl.querySelector("#vinyl-time-cur");
  const remLbl = overlayEl.querySelector("#vinyl-time-rem");

  if (fillPath) {
    fillPath.style.strokeDashoffset = (ARC_LEN * (1 - ratio)).toFixed(2);
  }
  const angleDeg = START_DEG + ratio * SWEEP_DEG;
  const pt = polarToXY(angleDeg);
  if (thumb) {
    thumb.setAttribute("cx", pt.x.toFixed(2));
    thumb.setAttribute("cy", pt.y.toFixed(2));
  }
  if (glow) {
    glow.setAttribute("cx", pt.x.toFixed(2));
    glow.setAttribute("cy", pt.y.toFixed(2));
  }
  if (curLbl) curLbl.textContent = formatTime(posSecs);
  if (remLbl) {
    const remaining = Math.max(0, durSecs - posSecs);
    remLbl.textContent = durSecs > 0 ? `-${formatTime(remaining)}` : "0:00";
  }
}

function clientToSvgCoords(svgEl, clientX, clientY) {
  const rect = svgEl.getBoundingClientRect();
  const x = ((clientX - rect.left) / rect.width) * 440;
  const y = ((clientY - rect.top) / rect.height) * 440;
  return { x, y };
}

function pointerToArcRatio(svgEl, clientX, clientY) {
  const { x, y } = clientToSvgCoords(svgEl, clientX, clientY);
  const angle = ((Math.atan2(y - CY, x - CX) * 180) / Math.PI + 360) % 360;
  const rel = (angle - START_DEG + 360) % 360;
  if (rel <= SWEEP_DEG) {
    return rel / SWEEP_DEG;
  }
  // Inside bottom 90° gap: snap cleanly to start (0) or end (1)
  return rel < SWEEP_DEG + 45 ? 1 : 0;
}

function showScrubBadge(overlayEl, text) {
  const badge = overlayEl.querySelector("#vinyl-scrub-badge");
  if (!badge) return;
  if (text) {
    badge.textContent = text;
    badge.classList.add("visible");
  } else {
    badge.classList.remove("visible");
  }
}

export function renderVinylOverlay(overlayEl, callbacks) {
  if (!overlayEl) return;
  if (!state.vinylMode) {
    overlayEl.classList.remove("open");
    stopSpinLoop();
    return;
  }

  const track = getCurrentTrack();
  if (!track) {
    state.vinylMode = false;
    overlayEl.classList.remove("open");
    stopSpinLoop();
    return;
  }

  overlayEl.classList.add("open");
  if (state.playback.is_playing || vinylAnim.angularVel > 0.05 || vinylAnim.scrubbingDisc) {
    startSpinLoop();
  }

  const key = trackKey(track);

  if (key !== lastVinylTrackKey) {
    lastVinylTrackKey = key;
    const coverSrc = mediaUrl(track.cover_url);

    overlayEl.innerHTML = `
      ${coverSrc ? `<img class="vinyl-bg-blur" src="${coverSrc}" alt="" />` : ""}
      <div class="vinyl-vignette"></div>
      ${spectrumHtml()}

      <header class="vinyl-topbar">
        <button class="vinyl-pill-btn" id="vinyl-back-btn" title="Volver a la biblioteca (Esc)">
          ${Icons.chevronLeft}
          <span>Biblioteca</span>
        </button>

        <span class="canvas-pill" style="letter-spacing:0.08em;">
          <span class="canvas-pill-dot"></span>
          Vinilo Retro · 33⅓ RPM
        </span>

        <div style="display:flex;align-items:center;gap:8px;">
          ${
            track.canvas_url
              ? `<button class="vinyl-pill-btn" id="vinyl-to-cinema" title="Ver video Canvas a pantalla completa (F)">
                  ${Icons.canvas}<span>Canvas</span>
                </button>`
              : ""
          }
          <button class="vinyl-pill-btn" id="vinyl-lyrics" title="Mostrar u ocultar la letra (T)">
            ${Icons.lyrics}<span>Letra</span>
          </button>
          <button class="vinyl-pill-btn" id="vinyl-add-pl-btn" title="Añadir a playlist">
            ${Icons.plus}<span>Playlist</span>
          </button>
          <button class="glass-icon-btn" id="vinyl-eq-btn" title="Ecualizador de 10 bandas" style="width:36px;height:36px;">
            ${Icons.sliders}
          </button>
          <button class="glass-icon-btn" id="vinyl-more-btn" title="Más opciones" style="width:36px;height:36px;">
            ${Icons.more}
          </button>
        </div>
      </header>

      <div class="vinyl-stage">
      <div class="vinyl-stage-center">
        <div class="vinyl-turntable-wrap">
          <!-- Interactive Circular Progress Ring (270° punta a punta) -->
          <svg class="vinyl-arc-svg" id="vinyl-arc-svg" viewBox="0 0 440 440" aria-label="Progreso circular">
            <defs>
              <linearGradient id="vinylArcGrad" x1="0%" y1="100%" x2="100%" y2="0%">
                <stop offset="0%" stop-color="var(--accent)" />
                <stop offset="100%" stop-color="var(--vinyl-arc-end, #fde047)" />
              </linearGradient>
            </defs>
            <path class="vinyl-arc-track" d="${ARC_PATH_D}" />
            <path
              id="vinyl-arc-fill"
              class="vinyl-arc-fill"
              d="${ARC_PATH_D}"
              stroke-dasharray="${ARC_LEN.toFixed(2)}"
              stroke-dashoffset="${ARC_LEN.toFixed(2)}"
            />
            <path id="vinyl-arc-hit" class="vinyl-arc-hit" d="${ARC_PATH_D}" />
            <circle id="vinyl-arc-thumb-glow" class="vinyl-arc-thumb-glow" cx="${START_PT.x.toFixed(2)}" cy="${START_PT.y.toFixed(2)}" r="15" />
            <circle id="vinyl-arc-thumb" class="vinyl-arc-thumb" cx="${START_PT.x.toFixed(2)}" cy="${START_PT.y.toFixed(2)}" r="8" />
          </svg>

          <!-- Spinning Tactile Vinyl Record + Circular Album Art -->
          <div class="vinyl-disc-outer" id="vinyl-disc-hit" title="Arrastrá en círculo para adelantar o retroceder">
            <div class="vinyl-rotator" id="vinyl-rotator">
              <div class="vinyl-grooves"></div>
              <div class="vinyl-label-ring">${coverHtml(track.cover_url)}</div>
              <div class="vinyl-spindle"></div>
            </div>
            <!-- Stationary diagonal vinyl light sheen -->
            <div class="vinyl-sheen"></div>
            <div class="vinyl-scrub-badge" id="vinyl-scrub-badge"></div>
          </div>

          <!-- Minimalist Brushed-Metal Tonearm -->
          <div class="vinyl-tonearm" id="vinyl-tonearm" aria-hidden="true">
            <div class="tonearm-base"></div>
            <div class="tonearm-rod"></div>
            <div class="tonearm-head"></div>
          </div>

          <!-- Punta a punta circular timestamps -->
          <span class="vinyl-arc-time left" id="vinyl-time-cur">0:00</span>
          <span class="vinyl-arc-time right" id="vinyl-time-rem">-0:00</span>
        </div>

        <div class="vinyl-track-info">
          <div style="display:flex;align-items:center;justify-content:center;gap:8px;margin-bottom:6px;">
            <span class="codec-badge ${codecClass(track.codec)}">${escapeHtml(track.quality_badge)}</span>
            <span class="vinyl-hint-chip">Girá el vinilo o el anillo para buscar</span>
          </div>
          <h1 class="vinyl-title">${escapeHtml(track.title)}</h1>
          <div class="vinyl-artist-line">
            <button class="vinyl-artist-btn" id="vinyl-artist-btn">${escapeHtml(track.artist)}</button>
            <span>·</span>
            <span>${escapeHtml(track.album)}</span>
          </div>
        </div>
      </div>
      <div class="lyrics lyrics-big" data-lyrics></div>
      </div>

      <footer class="vinyl-controls-bar">
        <div class="vinyl-controls-left">
          <button id="vinyl-like" class="ctrl-btn ${track.liked ? "active" : ""}" title="Me gusta (L)">
            ${track.liked ? Icons.heartFilled : Icons.heart}
          </button>
        </div>

        <div class="transport-row" style="gap:20px;">
          <button id="vinyl-shuffle" class="ctrl-btn" title="Aleatorio">${Icons.shuffle}</button>
          <button id="vinyl-prev" class="ctrl-btn" style="width:40px;height:40px;" title="Anterior">${Icons.prev}</button>
          <button id="vinyl-play" class="play-btn" style="width:54px;height:54px;" title="Reproducir / Pausar (Espacio)"></button>
          <button id="vinyl-next" class="ctrl-btn" style="width:40px;height:40px;" title="Siguiente">${Icons.next}</button>
          <button id="vinyl-repeat" class="ctrl-btn"></button>
        </div>

        <div class="vinyl-controls-right">
          <button id="vinyl-mute" class="ctrl-btn" title="Silenciar (M)"></button>
          <input id="vinyl-volume" class="range-slider" style="width:104px;flex:none;" type="range" min="0" max="100" />
        </div>
      </footer>
    `;

    // Bind navigation & control actions
    overlayEl.querySelector("#vinyl-back-btn")?.addEventListener("click", () => callbacks.toggleVinylMode(false));
    overlayEl.querySelector("#vinyl-to-cinema")?.addEventListener("click", () => {
      callbacks.toggleVinylMode(false);
      callbacks.toggleCinema(true);
    });
    overlayEl.querySelector("#vinyl-lyrics")?.addEventListener("click", () => callbacks.toggleLyrics());
    overlayEl.querySelector("#vinyl-eq-btn")?.addEventListener("click", () => callbacks.openEqModal());
    overlayEl.querySelector("#vinyl-add-pl-btn")?.addEventListener("click", (e) => {
      e.stopPropagation();
      const rect = e.currentTarget.getBoundingClientRect();
      callbacks.openPlaylistPicker(track.id, rect.left - 80, rect.bottom + 8);
    });
    overlayEl.querySelector("#vinyl-more-btn")?.addEventListener("click", (e) => {
      e.stopPropagation();
      const rect = e.currentTarget.getBoundingClientRect();
      callbacks.openTrackContextMenu(track.id, rect.left - 190, rect.bottom + 8, null);
    });
    overlayEl.querySelector("#vinyl-artist-btn")?.addEventListener("click", () => {
      callbacks.toggleVinylMode(false);
      callbacks.openArtist(track.artist);
    });
    overlayEl.querySelector("#vinyl-like")?.addEventListener("click", () => callbacks.toggleLike(track.id));
    bindTransport("vinyl", callbacks);
    bindLyrics(overlayEl, callbacks);

    // ---- 1. Interactive Circular Arc Dragging ----
    const svgEl = overlayEl.querySelector("#vinyl-arc-svg");
    const arcHit = overlayEl.querySelector("#vinyl-arc-hit");
    const thumbEl = overlayEl.querySelector("#vinyl-arc-thumb");

    const scrubArcTo = (e) => {
      const dur = currentDuration();
      vinylAnim.scrubSecs = pointerToArcRatio(svgEl, e.clientX, e.clientY) * dur;
      updateArcVisuals(overlayEl, vinylAnim.scrubSecs, dur);
      showScrubBadge(overlayEl, formatTime(vinylAnim.scrubSecs));
    };
    const beginArcScrub = (e) => {
      e.preventDefault();
      e.stopPropagation();
      vinylAnim.scrubbingArc = true;
      arcHit.setPointerCapture(e.pointerId);
      scrubArcTo(e);
    };

    arcHit?.addEventListener("pointerdown", beginArcScrub);
    thumbEl?.addEventListener("pointerdown", beginArcScrub);
    arcHit?.addEventListener("pointermove", (e) => {
      if (vinylAnim.scrubbingArc) scrubArcTo(e);
    });

    const endArcScrub = () => {
      if (!vinylAnim.scrubbingArc) return;
      vinylAnim.scrubbingArc = false;
      showScrubBadge(overlayEl, "");
      callbacks.seekTo(vinylAnim.scrubSecs);
    };
    arcHit?.addEventListener("pointerup", endArcScrub);
    arcHit?.addEventListener("pointercancel", endArcScrub);

    // ---- 2. Direct Vinyl Disc / Cover Rotational Scrubbing ----
    const discHit = overlayEl.querySelector("#vinyl-disc-hit");
    const pointerAngle = (e) => {
      const rect = discHit.getBoundingClientRect();
      return Math.atan2(
        e.clientY - (rect.top + rect.height / 2),
        e.clientX - (rect.left + rect.width / 2)
      );
    };
    discHit?.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      discHit.setPointerCapture(e.pointerId);

      vinylAnim.scrubbingDisc = true;
      startSpinLoop();
      vinylAnim.lastPointerAngle = pointerAngle(e);
      const curPos = state.playback.position_secs || 0;
      vinylAnim.scrubSecs = curPos;
      vinylAnim.scrubStartSecs = curPos;
      discHit.classList.add("grabbing");
    });

    discHit?.addEventListener("pointermove", (e) => {
      if (!vinylAnim.scrubbingDisc) return;
      const currAngle = pointerAngle(e);
      let delta = currAngle - vinylAnim.lastPointerAngle;
      if (delta > Math.PI) delta -= 2 * Math.PI;
      if (delta < -Math.PI) delta += 2 * Math.PI;
      vinylAnim.lastPointerAngle = currAngle;

      // Spin the record right under the user's cursor/finger!
      vinylAnim.rotationDeg = (vinylAnim.rotationDeg + (delta * 180) / Math.PI) % 360;

      const dur = currentDuration();
      // 1 full 360° turn = ~25% of song (clamped to 24..60s so scrubbing feels effortless)
      const secsPerTurn = Math.min(60, Math.max(24, dur * 0.25));
      vinylAnim.scrubSecs = Math.min(
        dur,
        Math.max(0, vinylAnim.scrubSecs + (delta / (2 * Math.PI)) * secsPerTurn)
      );

      updateArcVisuals(overlayEl, vinylAnim.scrubSecs, dur);
      const diff = vinylAnim.scrubSecs - vinylAnim.scrubStartSecs;
      const sign = diff >= 0 ? "+" : "-";
      showScrubBadge(
        overlayEl,
        `${formatTime(vinylAnim.scrubSecs)} (${sign}${Math.abs(Math.round(diff))}s)`
      );
    });

    const endDiscScrub = () => {
      if (!vinylAnim.scrubbingDisc) return;
      vinylAnim.scrubbingDisc = false;
      discHit?.classList.remove("grabbing");
      showScrubBadge(overlayEl, "");
      const moved = Math.abs(vinylAnim.scrubSecs - vinylAnim.scrubStartSecs);
      if (moved >= 0.4) {
        callbacks.seekTo(vinylAnim.scrubSecs);
      } else {
        // Quick tap on the vinyl disc acts as convenient Play/Pause!
        callbacks.togglePlayPause();
      }
    };
    discHit?.addEventListener("pointerup", endDiscScrub);
    discHit?.addEventListener("pointercancel", endDiscScrub);
  }

  syncTransport("vinyl");
  overlayEl
    .querySelector("#vinyl-tonearm")
    ?.classList.toggle("engaged", Boolean(state.playback.is_playing));

  if (!vinylAnim.scrubbingArc && !vinylAnim.scrubbingDisc) {
    updateArcVisuals(overlayEl, state.playback.position_secs || 0, currentDuration());
  }
  syncLyrics();
  syncSpectrum();
}
