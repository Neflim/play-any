// Controles de reproducción. La barra inferior, el modo Cine, el Vinilo, el mini-reproductor y
// la ventana de la bandeja comparten todo esto: cada uno usa los mismos IDs con su prefijo
// (`bar-play`, `cinema-play`, `vinyl-play`, `mini-play`, `fly-play`).
import { Icons } from "./icons.js";
import { state, getCurrentTrack, formatTime } from "./state.js";

const REPEAT_TITLES = {
  off: "Repetir desactivado",
  all: "Repetir cola",
  one: "Repetir canción",
};

/** Cambia el ícono solo si hace falta: reemplazarlo justo durante un clic hace que se pierda. */
function setIcon(button, name) {
  if (!button || button.dataset.shownIcon === name) return;
  button.dataset.shownIcon = name;
  button.innerHTML = Icons[name];
}

function setText(el, text) {
  if (el && el.textContent !== text) el.textContent = text;
}

function setSlider(slider, percent) {
  slider.value = String((percent / 100) * Number(slider.max));
  slider.style.setProperty("--pct", `${percent.toFixed(2)}%`);
}

export function currentDuration() {
  return state.playback.duration_secs || getCurrentTrack()?.duration_secs || 0;
}

/** Posición real: los avisos llegan cada 250 ms y entre uno y otro la música sigue. */
export function livePosition() {
  const pb = state.playback;
  const since = pb.is_playing ? (performance.now() - state.playbackAt) / 1000 : 0;
  return (pb.position_secs || 0) + Math.min(since, 1);
}

function showTimes(el, secs) {
  const total = currentDuration();
  setText(el("time-cur"), formatTime(secs));
  setText(el("time-dur"), formatTime(total));
  setText(el("time-rem"), `-${formatTime(Math.max(0, total - secs))}`);
}

/** Conecta los controles de una vista recién dibujada. Los que no tiene se ignoran. */
export function bindTransport(prefix, callbacks) {
  const el = (name) => document.getElementById(`${prefix}-${name}`);
  const actions = {
    play: callbacks.togglePlayPause,
    prev: callbacks.prevTrack,
    next: callbacks.nextTrack,
    shuffle: callbacks.toggleShuffle,
    repeat: callbacks.cycleRepeat,
    mute: callbacks.toggleMute,
  };
  for (const [name, action] of Object.entries(actions)) {
    el(name)?.addEventListener("click", (e) => {
      // Si queda enfocado, la barra espaciadora lo apretaría otra vez
      e.currentTarget.blur();
      action();
    });
  }

  const volume = el("volume");
  volume?.addEventListener("input", () => {
    setSlider(volume, Number(volume.value));
    callbacks.setVolume(Number(volume.value) / 100);
  });

  const seek = el("seek");
  const target = () => (Number(seek.value) / Number(seek.max)) * currentDuration();
  seek?.addEventListener("input", () => {
    seek.dataset.dragging = "1";
    seek.style.setProperty("--pct", `${(Number(seek.value) / Number(seek.max)) * 100}%`);
    showTimes(el, target());
  });
  seek?.addEventListener("change", () => {
    delete seek.dataset.dragging;
    callbacks.seekTo(target());
  });
}

/** Refleja el estado actual en los controles de una vista. */
export function syncTransport(prefix) {
  const el = (name) => document.getElementById(`${prefix}-${name}`);
  const pb = state.playback;

  setIcon(el("play"), pb.is_playing ? "pause" : "play");
  el("shuffle")?.classList.toggle("active", Boolean(pb.shuffle));

  const repeat = el("repeat");
  if (repeat) {
    setIcon(repeat, pb.repeat_mode === "one" ? "repeatOne" : "repeat");
    repeat.classList.toggle("active", pb.repeat_mode !== "off");
    repeat.title = REPEAT_TITLES[pb.repeat_mode] || REPEAT_TITLES.off;
  }

  const level = pb.muted ? 0 : pb.volume;
  const mute = el("mute");
  if (mute) {
    setIcon(mute, level <= 0.001 ? "volumeMute" : level < 0.45 ? "volumeLow" : "volumeHigh");
    mute.classList.toggle("active", level <= 0.001);
  }
  const volume = el("volume");
  if (volume && document.activeElement !== volume) setSlider(volume, Math.round(level * 100));

  const seek = el("seek");
  if (seek && !seek.dataset.dragging) {
    const total = currentDuration();
    const secs = pb.position_secs || 0;
    setSlider(seek, total > 0 ? Math.min(100, (secs / total) * 100) : 0);
    showTimes(el, secs);
  }
}
