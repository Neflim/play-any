import { Icons, eqBarsHtml } from "./icons.js";
import {
  renderLayoutCardsHtml,
  renderPaletteCardsHtml,
  bindAppearanceEvents,
} from "./appearance.js";
import {
  state,
  getTrack,
  mediaUrl,
  formatTime,
  formatTotalDuration,
  escapeHtml,
  codecClass,
  getFilteredTracks,
} from "./state.js";

function greetingText() {
  const h = new Date().getHours();
  if (h < 12) return "Buenos días";
  if (h < 20) return "Buenas tardes";
  return "Buenas noches";
}

function coverOrPlaceholder(coverRel, icon = Icons.music) {
  if (coverRel) {
    return `<img src="${mediaUrl(coverRel)}" loading="lazy" alt="" />`;
  }
  return `<div class="art-placeholder">${icon}</div>`;
}

export function playlistArtworkHtml(pl) {
  if (pl.cover_url) {
    return `<img src="${mediaUrl(pl.cover_url)}" loading="lazy" alt="" />`;
  }
  if (pl.collage_urls && pl.collage_urls.length >= 4) {
    return `
      <div class="collage-2x2">
        ${pl.collage_urls
          .slice(0, 4)
          .map((u) => `<img src="${mediaUrl(u)}" loading="lazy" alt="" />`)
          .join("")}
      </div>
    `;
  }
  if (pl.collage_urls && pl.collage_urls.length > 0) {
    return `<img src="${mediaUrl(pl.collage_urls[0])}" loading="lazy" alt="" />`;
  }
  return `<div class="art-placeholder">${Icons.playlist}</div>`;
}

function applySorting(tracks) {
  if (state.sortBy === "default") return tracks;
  const dir = state.sortDir === "desc" ? -1 : 1;
  return [...tracks].sort((a, b) => {
    switch (state.sortBy) {
      case "title":
        return a.title.localeCompare(b.title, "es", { sensitivity: "base" }) * dir;
      case "album":
        return a.album.localeCompare(b.album, "es", { sensitivity: "base" }) * dir;
      case "codec":
        return a.codec.localeCompare(b.codec) * dir;
      case "duration":
        return ((a.duration_secs || 0) - (b.duration_secs || 0)) * dir;
      default:
        return 0;
    }
  });
}

function sortArrow(col) {
  if (state.sortBy !== col) return "";
  return `<span class="sort-arrow">${state.sortDir === "asc" ? "▲" : "▼"}</span>`;
}

// Shared Spotify-style Track Table Renderer (with Sorting, Multi-Select & Playlist Drag-Reorder)
function renderTrackTable(rawTracks, options = {}) {
  const { showAlbum = true, playlistId = null } = options;
  const tracks = applySorting(rawTracks);

  if (!tracks.length) {
    return `
      <div class="empty-state">
        <div class="empty-icon">${Icons.music}</div>
        <div class="empty-title">No hay canciones para mostrar</div>
        <div class="empty-desc">
          Probá limpiando los filtros o descargá música en <b>Opus</b> o <b>FLAC</b> con Download Any.
        </div>
      </div>
    `;
  }

  const activeId = state.playback.track_id;
  const isPlaying = state.playback.is_playing;
  const canDragReorder = Boolean(playlistId) && state.sortBy === "default" && !state.searchQuery.trim() && state.formatFilter === "ALL";
  const showCheckboxes = state.selectMode || state.selectedTrackIds.size > 0;

  const rows = tracks
    .map((t, idx) => {
      const isActive = t.id === activeId;
      const isSelected = state.selectedTrackIds.has(t.id);
      return `
        <div
          class="track-row ${isActive ? "active" : ""} ${isActive && !isPlaying ? "paused" : ""} ${isSelected ? "selected" : ""}"
          data-track-row="${t.id}"
          data-row-idx="${idx}"
          data-playlist-ctx="${playlistId || ""}"
          ${canDragReorder ? `draggable="true" data-pl-drag-idx="${idx}"` : ""}
        >
          <div class="track-idx">
            ${
              showCheckboxes
                ? `<span class="select-check ${isSelected ? "checked" : ""}" data-select-box="${t.id}">${isSelected ? Icons.check : ""}</span>`
                : `<span class="idx-num">${isActive && isPlaying ? eqBarsHtml() : idx + 1}</span>
                   <span class="idx-play">${isActive && isPlaying ? Icons.pause : Icons.play}</span>`
            }
          </div>

          <div class="track-main">
            <div class="track-thumb">${coverOrPlaceholder(t.cover_url)}</div>
            <div class="track-text">
              <div class="track-title">
                <span style="overflow:hidden;text-overflow:ellipsis;">${escapeHtml(t.title)}</span>
                ${t.canvas_url ? `<span class="mini-canvas-tag" title="Tiene Canvas en loop">CANVAS</span>` : ""}
              </div>
              <div class="track-artist">
                <span class="track-artist-link" data-open-artist="${escapeHtml(t.artist)}">${escapeHtml(t.artist)}</span>
              </div>
            </div>
          </div>

          ${
            showAlbum
              ? `<div class="track-album hide-narrow" data-open-album="${escapeHtml(t.album)}|||${escapeHtml(t.album_artist || t.artist)}">${escapeHtml(t.album)}</div>`
              : `<div class="track-album hide-narrow"></div>`
          }

          <div>
            <span class="codec-badge ${codecClass(t.codec)}">${escapeHtml(t.quality_badge)}</span>
          </div>

          <div class="track-end">
            <button
              class="row-action-btn ${t.liked ? "liked" : ""}"
              data-like-track="${t.id}"
              title="${t.liked ? "Quitar de Me gusta" : "Me gusta"}"
            >
              ${t.liked ? Icons.heartFilled : Icons.heart}
            </button>
            <span class="track-dur">${formatTime(t.duration_secs)}</span>
            <button class="row-action-btn" data-track-menu="${t.id}" title="Más opciones">
              ${Icons.more}
            </button>
          </div>
        </div>
      `;
    })
    .join("");

  return `
    <div class="track-table-head">
      <div style="text-align:center;">
        <button class="sort-col ${state.sortBy === "default" ? "active" : ""}" data-sort-col="default" title="Orden original">#</button>
      </div>
      <div>
        <button class="sort-col ${state.sortBy === "title" ? "active" : ""}" data-sort-col="title">Título ${sortArrow("title")}</button>
      </div>
      <div class="hide-narrow">
        ${
          showAlbum
            ? `<button class="sort-col ${state.sortBy === "album" ? "active" : ""}" data-sort-col="album">Álbum ${sortArrow("album")}</button>`
            : ""
        }
      </div>
      <div>
        <button class="sort-col ${state.sortBy === "codec" ? "active" : ""}" data-sort-col="codec">Formato ${sortArrow("codec")}</button>
      </div>
      <div class="col-right">
        <button class="sort-col ${state.sortBy === "duration" ? "active" : ""}" data-sort-col="duration" title="Ordenar por duración">
          ${Icons.clock.replace("<svg ", '<svg style="width:14px;height:14px;" ')} ${sortArrow("duration")}
        </button>
      </div>
    </div>
    <div class="track-list" data-track-queue="${tracks.map((t) => t.id).join(",")}" data-playlist-reorder="${canDragReorder ? playlistId : ""}">
      ${rows}
    </div>
  `;
}

// ======================= HOME VIEW =======================
function renderHomeView() {
  const allTracks = state.library.tracks;
  const filtered = getFilteredTracks(allTracks);

  if (!allTracks.length) {
    return `
      <div class="greeting-row">
        <div>
          <h1 class="greeting-title">${greetingText()}</h1>
          <p class="greeting-sub">Tu reproductor de escritorio de alta fidelidad para Opus y FLAC</p>
        </div>
      </div>

      <div class="empty-state">
        <div class="empty-icon">${Icons.sparkles}</div>
        <div class="empty-title">Tu biblioteca está lista para arrancar</div>
        <div class="empty-desc">
          ${
            state.library.download_any_detected
              ? `Detectamos <b>Download Any</b> en tu PC (carpeta <code>${escapeHtml(state.library.download_any_output_dir || "Descargas")}</code>). Apenas descargues un tema en <b>Opus</b> o <b>FLAC</b>, va a aparecer acá automáticamente con su portada, artista y Canvas.`
              : `Agregá una carpeta donde guardes tu música en <b>Opus</b>, <b>FLAC</b>, M4A o MP3 para organizarla estilo Spotify.`
          }
        </div>
        <div style="display:flex;gap:10px;flex-wrap:wrap;justify-content:center;margin-top:6px;">
          <button class="btn-primary" id="empty-add-folder">${Icons.folder}<span>Agregar carpeta de música</span></button>
          ${
            state.library.ytdlp_available
              ? `<button class="btn-secondary" id="empty-quick-dl">${Icons.download}<span>Descargar canción ahora</span></button>`
              : ""
          }
        </div>
      </div>
    `;
  }

  const activeDaFmt =
    state.library.preferred_download_any_format || state.library.download_any_audio_format;
  const showOpusBanner =
    state.library.download_any_detected &&
    activeDaFmt &&
    activeDaFmt !== "Opus" &&
    activeDaFmt !== "Flac";

  const likedTracks = allTracks.filter((t) => t.liked);
  const opusCount = allTracks.filter((t) => t.codec === "OPUS").length;
  const flacCount = allTracks.filter((t) => t.codec === "FLAC").length;

  const quickTracks = filtered.slice(0, 5);
  const quickCardsHtml = `
    <div class="quick-card" data-nav-target="liked">
      <div class="quick-card-art liked-grad">${Icons.heartFilled}</div>
      <div class="quick-card-title">Tus Me Gusta (${likedTracks.length})</div>
      <button class="quick-card-play" data-play-list="${likedTracks.map((t) => t.id).join(",")}" title="Reproducir Me Gusta">${Icons.play}</button>
    </div>
    ${quickTracks
      .map((t) => {
        const isCurrent = t.id === state.playback.track_id;
        return `
          <div class="quick-card ${isCurrent && state.playback.is_playing ? "is-playing" : ""}" data-quick-play="${t.id}" data-ctx-track="${t.id}">
            <div class="quick-card-art">${coverOrPlaceholder(t.cover_url)}</div>
            <div class="quick-card-title">${escapeHtml(t.title)}</div>
            <button class="quick-card-play" data-quick-play="${t.id}">
              ${isCurrent && state.playback.is_playing ? Icons.pause : Icons.play}
            </button>
          </div>
        `;
      })
      .join("")}
  `;

  const recentShelf = filtered.slice(0, 10);
  const artistsShelf = state.library.artists.slice(0, 8);
  const albumsShelf = state.library.albums.slice(0, 8);

  return `
    <div class="greeting-row">
      <div>
        <h1 class="greeting-title">${greetingText()}</h1>
        <p class="greeting-sub">
          ${allTracks.length} ${allTracks.length === 1 ? "canción" : "canciones"} ·
          ${opusCount} OPUS · ${flacCount} FLAC
        </p>
      </div>
    </div>

    ${
      showOpusBanner
        ? `
      <div class="da-banner">
        <div class="da-banner-text">
          <div class="da-banner-title">
            <span style="color:var(--accent);">${Icons.sparkles.replace("<svg ", '<svg style="width:16px;height:16px;" ')}</span>
            Mejorá la calidad desde Download Any
          </div>
          <div class="da-banner-desc">
            Tu Download Any está configurado en <b>${escapeHtml(activeDaFmt)}</b>. Cambialo a <b>Opus</b> en un clic para descargar audio de YouTube sin recodificar y con mayor fidelidad.
          </div>
        </div>
        <button class="btn-primary" id="banner-switch-opus" style="flex-shrink:0;">Cambiar a Opus</button>
      </div>
    `
        : ""
    }

    <div class="quick-grid">${quickCardsHtml}</div>

    <div class="section-header">
      <h2 class="section-title">Recién descargado y añadido</h2>
      <button class="section-link" data-nav-target="songs">Ver todo</button>
    </div>
    <div class="card-grid">
      ${recentShelf
        .map((t) => {
          const isCurrent = t.id === state.playback.track_id;
          return `
            <div class="media-card ${isCurrent && state.playback.is_playing ? "is-playing" : ""}" data-card-play="${t.id}" data-ctx-track="${t.id}">
              <div class="card-art-wrap">
                ${coverOrPlaceholder(t.cover_url)}
                ${t.canvas_url ? `<span class="card-canvas-chip">${Icons.canvas}CANVAS</span>` : ""}
                <button class="card-more-btn" data-card-menu="${t.id}" title="Opciones / Añadir a playlist">
                  ${Icons.more}
                </button>
                <button class="card-play-fab" data-card-play="${t.id}">
                  ${isCurrent && state.playback.is_playing ? Icons.pause : Icons.play}
                </button>
              </div>
              <div class="card-title" title="${escapeHtml(t.title)}">${escapeHtml(t.title)}</div>
              <div class="card-sub">
                <span class="codec-badge ${codecClass(t.codec)}" style="padding:1px 5px;font-size:9.5px;">${escapeHtml(t.codec)}</span>
                <span style="overflow:hidden;text-overflow:ellipsis;">${escapeHtml(t.artist)}</span>
              </div>
            </div>
          `;
        })
        .join("")}
    </div>

    ${
      artistsShelf.length
        ? `
      <div class="section-header">
        <h2 class="section-title">Tus artistas</h2>
        <button class="section-link" data-nav-target="artists">Ver todos</button>
      </div>
      <div class="card-grid">
        ${artistsShelf
          .map(
            (a) => `
          <div class="media-card" data-open-artist="${escapeHtml(a.name)}">
            <div class="card-art-wrap round">
              ${coverOrPlaceholder(a.cover_url, Icons.artist)}
              <button class="card-play-fab" data-play-artist="${escapeHtml(a.name)}">${Icons.play}</button>
            </div>
            <div class="card-title">${escapeHtml(a.name)}</div>
            <div class="card-sub">Artista · ${a.track_count} ${a.track_count === 1 ? "tema" : "temas"}</div>
          </div>
        `
          )
          .join("")}
      </div>
    `
        : ""
    }

    ${
      albumsShelf.length
        ? `
      <div class="section-header">
        <h2 class="section-title">Álbumes y colecciones</h2>
        <button class="section-link" data-nav-target="albums">Ver todos</button>
      </div>
      <div class="card-grid">
        ${albumsShelf
          .map(
            (al) => `
          <div class="media-card" data-open-album="${escapeHtml(al.name)}|||${escapeHtml(al.artist)}">
            <div class="card-art-wrap">
              ${coverOrPlaceholder(al.cover_url, Icons.album)}
              <button class="card-play-fab" data-play-album="${escapeHtml(al.name)}|||${escapeHtml(al.artist)}">${Icons.play}</button>
            </div>
            <div class="card-title">${escapeHtml(al.name)}</div>
            <div class="card-sub">${escapeHtml(al.artist)}${al.year ? ` · ${al.year}` : ""}</div>
          </div>
        `
          )
          .join("")}
      </div>
    `
        : ""
    }
  `;
}

// ======================= PLAYLIST SUGGESTIONS =======================
function renderPlaylistSuggestions(playlist) {
  const inPlaylist = new Set(playlist.track_ids);
  const candidates = state.library.tracks.filter((t) => !inPlaylist.has(t.id));
  if (!candidates.length) return "";

  const played = candidates
    .filter((t) => (t.last_played_unix || 0) > 0)
    .sort((a, b) => (b.last_played_unix || 0) - (a.last_played_unix || 0));

  const picked = [...played.slice(0, 6)];
  if (picked.length < 5) {
    const pickedIds = new Set(picked.map((t) => t.id));
    for (const t of candidates) {
      if (picked.length >= 5) break;
      if (!pickedIds.has(t.id)) {
        picked.push(t);
        pickedIds.add(t.id);
      }
    }
  }

  const hasPlayed = played.length > 0;
  return `
    <section class="playlist-suggestions">
      <div class="playlist-suggestions-head">
        <h3>${hasPlayed ? "Escuchadas recientemente" : "Sugeridas de tu biblioteca"}</h3>
        <p>Agregá canciones a <b>${escapeHtml(playlist.name)}</b> con un solo clic.</p>
      </div>
      ${picked
        .map(
          (t) => `
        <div class="suggestion-row" data-ctx-track="${t.id}">
          <div class="track-thumb" style="width:42px;height:42px;cursor:pointer;" data-quick-play="${t.id}" title="Escuchar vista previa">
            ${coverOrPlaceholder(t.cover_url)}
          </div>
          <div class="track-text" style="flex:1;min-width:0;">
            <div class="track-title">${escapeHtml(t.title)}</div>
            <div class="track-artist">${escapeHtml(t.artist)} · ${escapeHtml(t.album)}</div>
          </div>
          <span class="codec-badge ${codecClass(t.codec)} hide-narrow">${escapeHtml(t.codec)}</span>
          <button
            class="suggestion-add-btn"
            data-quick-add-pl="${playlist.id}"
            data-quick-add-track="${t.id}"
          >
            ${Icons.plus}
            <span>Agregar</span>
          </button>
        </div>
      `
        )
        .join("")}
    </section>
  `;
}

// ======================= SONGS / LIKED / PLAYLIST / ARTIST / ALBUM DETAIL =======================
function renderCollectionView({
  kicker,
  title,
  subtitle,
  coverUrl,
  isRound,
  isLikedHero,
  tracks,
  playlist = null,
  artistSummary = null,
}) {
  const totalDur = tracks.reduce((acc, t) => acc + (t.duration_secs || 0), 0);
  const trackIdsStr = tracks.map((t) => t.id).join(",");
  const canEditCover = Boolean(playlist) || Boolean(artistSummary);

  const heroArtInner = isLikedHero
    ? Icons.heartFilled
    : playlist
      ? playlistArtworkHtml(playlist)
      : coverOrPlaceholder(coverUrl, isRound ? Icons.artist : Icons.music);

  const hasCustomCover = playlist
    ? Boolean(playlist.cover_url)
    : artistSummary
      ? Boolean(artistSummary.has_custom_cover)
      : false;

  return `
    <div class="hero-header">
      <div
        class="hero-cover ${isRound ? "round" : ""} ${isLikedHero ? "liked-grad" : ""} ${canEditCover ? "editable" : ""}"
        ${playlist ? `data-pick-pl-cover="${playlist.id}"` : artistSummary ? `data-pick-artist-cover="${escapeHtml(artistSummary.name)}"` : ""}
        ${canEditCover ? `title="Clic para cambiar la foto"` : ""}
      >
        ${heroArtInner}
        ${
          canEditCover
            ? `<div class="cover-edit-overlay">${Icons.camera}<span>Cambiar foto</span></div>`
            : ""
        }
      </div>
      <div class="hero-meta">
        <span class="hero-kicker">${escapeHtml(kicker)}</span>
        <h1 class="hero-title">${escapeHtml(title)}</h1>
        ${subtitle ? `<p style="color:var(--text-secondary);font-size:13.5px;">${escapeHtml(subtitle)}</p>` : ""}
        <div class="hero-stats">
          <span><b>${tracks.length}</b> ${tracks.length === 1 ? "canción" : "canciones"}</span>
          <span>·</span>
          <span>${formatTotalDuration(totalDur)}</span>
          ${tracks.some((t) => t.codec === "FLAC") ? `<span class="codec-badge badge-flac">FLAC Lossless</span>` : ""}
          ${tracks.some((t) => t.codec === "OPUS") ? `<span class="codec-badge badge-opus">OPUS Native</span>` : ""}
        </div>
      </div>
    </div>

    <div class="hero-actions" style="flex-wrap:wrap;">
      <button class="big-play-btn" data-play-list="${trackIdsStr}" title="Reproducir todo" ${tracks.length ? "" : "disabled"}>
        ${Icons.play}
      </button>
      <button class="btn-secondary" data-shuffle-list="${trackIdsStr}" ${tracks.length ? "" : "disabled"}>
        ${Icons.shuffle}
        <span>Aleatorio</span>
      </button>
      ${
        tracks.length
          ? `
        <button class="btn-ghost ${state.selectMode ? "active" : ""}" id="btn-toggle-select-mode" style="${state.selectMode ? "border-color:var(--accent);color:var(--accent);" : ""}">
          ${Icons.checkSquare}
          <span>${state.selectMode ? "Listo" : "Seleccionar varias"}</span>
        </button>
      `
          : ""
      }
      ${
        playlist
          ? `
        <button class="btn-secondary" data-open-multi-add="${playlist.id}">${Icons.plus}<span>Agregar canciones</span></button>
        <button class="btn-ghost" data-pick-pl-cover="${playlist.id}">${Icons.camera}<span>Foto</span></button>
        ${hasCustomCover ? `<button class="btn-ghost" data-clear-pl-cover="${playlist.id}">Quitar foto</button>` : ""}
        <button class="btn-ghost" data-edit-playlist="${playlist.id}">${Icons.edit}<span>Editar</span></button>
        <button class="btn-ghost" data-delete-playlist="${playlist.id}" style="color:var(--danger);">${Icons.trash}<span>Eliminar</span></button>
      `
          : ""
      }
      ${
        artistSummary
          ? `
        <button class="btn-ghost" data-pick-artist-cover="${escapeHtml(artistSummary.name)}">${Icons.camera}<span>Cambiar foto</span></button>
        ${hasCustomCover ? `<button class="btn-ghost" data-clear-artist-cover="${escapeHtml(artistSummary.name)}">Restaurar foto</button>` : ""}
      `
          : ""
      }
    </div>

    ${renderTrackTable(tracks, { showAlbum: kicker !== "Álbum", playlistId: playlist?.id || null })}
    ${playlist ? renderPlaylistSuggestions(playlist) : ""}
  `;
}

// ======================= STATS / TU RESUMEN VIEW =======================
function renderStatsView() {
  const tracks = state.library.tracks;
  const totalPlays = tracks.reduce((sum, t) => sum + (t.play_count || 0), 0);
  const totalDur = tracks.reduce((sum, t) => sum + (t.duration_secs || 0), 0);
  const opusCount = tracks.filter((t) => t.codec === "OPUS").length;
  const flacCount = tracks.filter((t) => t.codec === "FLAC").length;
  const canvasCount = tracks.filter((t) => Boolean(t.canvas_url)).length;

  const topTracks = [...tracks]
    .filter((t) => (t.play_count || 0) > 0)
    .sort((a, b) => b.play_count - a.play_count || (b.last_played_unix || 0) - (a.last_played_unix || 0))
    .slice(0, 10);

  const artistPlayMap = new Map();
  for (const t of tracks) {
    if (!t.play_count) continue;
    const prev = artistPlayMap.get(t.artist) || { name: t.artist, plays: 0, cover: null };
    prev.plays += t.play_count;
    if (!prev.cover) {
      const aSum = state.library.artists.find((a) => a.name === t.artist);
      prev.cover = aSum?.cover_url || t.cover_url || null;
    }
    artistPlayMap.set(t.artist, prev);
  }
  const topArtists = [...artistPlayMap.values()]
    .sort((a, b) => b.plays - a.plays)
    .slice(0, 8);

  const recentPlayed = [...tracks]
    .filter((t) => (t.last_played_unix || 0) > 0)
    .sort((a, b) => (b.last_played_unix || 0) - (a.last_played_unix || 0))
    .slice(0, 8);

  return `
    <div class="greeting-row">
      <div>
        <h1 class="greeting-title">Tu Resumen</h1>
        <p class="greeting-sub">Estadísticas locales de tu escucha en Play Any (100% privadas en tu PC)</p>
      </div>
      ${
        topTracks.length
          ? `<button class="btn-primary" data-play-list="${topTracks.map((t) => t.id).join(",")}">${Icons.play}<span>Reproducir mi Top</span></button>`
          : ""
      }
    </div>

    <div class="stats-kpi-grid">
      <div class="kpi-card">
        <span class="kpi-label">Reproducciones</span>
        <span class="kpi-value" style="color:var(--accent);">${totalPlays}</span>
        <span class="kpi-sub">Total acumuladas</span>
      </div>
      <div class="kpi-card">
        <span class="kpi-label">Tu Biblioteca</span>
        <span class="kpi-value">${tracks.length}</span>
        <span class="kpi-sub">${formatTotalDuration(totalDur)} de música</span>
      </div>
      <div class="kpi-card">
        <span class="kpi-label">Alta Calidad</span>
        <span class="kpi-value">${opusCount + flacCount}</span>
        <span class="kpi-sub">${opusCount} OPUS · ${flacCount} FLAC</span>
      </div>
      <div class="kpi-card">
        <span class="kpi-label">Con Canvas</span>
        <span class="kpi-value">${canvasCount}</span>
        <span class="kpi-sub">Loops visuales activos</span>
      </div>
    </div>

    ${
      topTracks.length
        ? `
      <div class="stats-two-col">
        <div class="settings-card">
          <h3>${Icons.stats} Top canciones más escuchadas</h3>
          <div style="display:flex;flex-direction:column;gap:4px;">
            ${topTracks
              .map(
                (t, i) => `
              <div class="suggestion-row" style="cursor:pointer;" data-quick-play="${t.id}" data-ctx-track="${t.id}">
                <span style="width:22px;text-align:center;font-weight:800;color:${i < 3 ? "var(--accent)" : "var(--text-muted)"};">${i + 1}</span>
                <div class="track-thumb" style="width:38px;height:38px;">${coverOrPlaceholder(t.cover_url)}</div>
                <div class="track-text" style="flex:1;">
                  <div class="track-title" style="font-size:13.5px;">${escapeHtml(t.title)}</div>
                  <div class="track-artist">${escapeHtml(t.artist)}</div>
                </div>
                <span class="codec-badge ${codecClass(t.codec)}">${t.play_count}x</span>
              </div>
            `
              )
              .join("")}
          </div>
        </div>

        <div style="display:flex;flex-direction:column;gap:16px;">
          <div class="settings-card">
            <h3>${Icons.artist} Artistas más escuchados</h3>
            <div style="display:flex;flex-direction:column;gap:4px;">
              ${topArtists
                .map(
                  (a, i) => `
                <div class="suggestion-row" style="cursor:pointer;" data-open-artist="${escapeHtml(a.name)}">
                  <span style="width:22px;text-align:center;font-weight:800;color:${i < 3 ? "var(--accent)" : "var(--text-muted)"};">${i + 1}</span>
                  <div class="track-thumb" style="width:38px;height:38px;border-radius:50%;">${coverOrPlaceholder(a.cover, Icons.artist)}</div>
                  <div class="track-text" style="flex:1;">
                    <div class="track-title" style="font-size:13.5px;">${escapeHtml(a.name)}</div>
                    <div class="track-artist">${a.plays} ${a.plays === 1 ? "reproducción" : "reproducciones"}</div>
                  </div>
                </div>
              `
                )
                .join("")}
            </div>
          </div>

          <div class="settings-card">
            <h3>${Icons.clock} Historial reciente</h3>
            <div style="display:flex;flex-direction:column;gap:4px;">
              ${recentPlayed
                .map(
                  (t) => `
                <div class="suggestion-row" style="cursor:pointer;" data-quick-play="${t.id}" data-ctx-track="${t.id}">
                  <div class="track-thumb" style="width:34px;height:34px;">${coverOrPlaceholder(t.cover_url)}</div>
                  <div class="track-text" style="flex:1;">
                    <div class="track-title" style="font-size:13px;">${escapeHtml(t.title)}</div>
                    <div class="track-artist">${escapeHtml(t.artist)}</div>
                  </div>
                </div>
              `
                )
                .join("")}
            </div>
          </div>
        </div>
      </div>
    `
        : `
      <div class="empty-state">
        <div class="empty-icon">${Icons.stats}</div>
        <div class="empty-title">Todavía no hay historial suficiente</div>
        <div class="empty-desc">Escuchá algunas canciones y acá va a aparecer tu Top personal de temas y artistas más repetidos.</div>
      </div>
    `
    }
  `;
}

// ======================= ARTISTS & ALBUMS GRIDS =======================
function renderArtistsView() {
  const q = state.searchQuery.trim().toLowerCase();
  const artists = state.library.artists.filter(
    (a) => !q || a.name.toLowerCase().includes(q)
  );
  if (!artists.length) {
    return `
      <div class="empty-state">
        <div class="empty-icon">${Icons.artist}</div>
        <div class="empty-title">No se encontraron artistas</div>
        <div class="empty-desc">Descargá canciones con metadatos activados para ver tus artistas ordenados automáticamente acá.</div>
      </div>
    `;
  }
  return `
    <div class="section-header" style="margin-bottom:20px;">
      <h1 class="greeting-title">Artistas</h1>
      <span style="color:var(--text-muted);font-size:13px;">${artists.length} artistas</span>
    </div>
    <div class="card-grid">
      ${artists
        .map(
          (a) => `
        <div class="media-card" data-open-artist="${escapeHtml(a.name)}">
          <div class="card-art-wrap round">
            ${coverOrPlaceholder(a.cover_url, Icons.artist)}
            <button class="card-play-fab" data-play-artist="${escapeHtml(a.name)}">${Icons.play}</button>
          </div>
          <div class="card-title">${escapeHtml(a.name)}</div>
          <div class="card-sub">${a.track_count} ${a.track_count === 1 ? "canción" : "canciones"} · ${a.album_count} ${a.album_count === 1 ? "álbum" : "álbumes"}</div>
        </div>
      `
        )
        .join("")}
    </div>
  `;
}

function renderAlbumsView() {
  const q = state.searchQuery.trim().toLowerCase();
  const albums = state.library.albums.filter(
    (al) => !q || al.name.toLowerCase().includes(q) || al.artist.toLowerCase().includes(q)
  );
  if (!albums.length) {
    return `
      <div class="empty-state">
        <div class="empty-icon">${Icons.album}</div>
        <div class="empty-title">No se encontraron álbumes</div>
        <div class="empty-desc">Los álbumes se agrupan automáticamente a partir de los tags de tus archivos Opus y FLAC.</div>
      </div>
    `;
  }
  return `
    <div class="section-header" style="margin-bottom:20px;">
      <h1 class="greeting-title">Álbumes</h1>
      <span style="color:var(--text-muted);font-size:13px;">${albums.length} álbumes</span>
    </div>
    <div class="card-grid">
      ${albums
        .map(
          (al) => `
        <div class="media-card" data-open-album="${escapeHtml(al.name)}|||${escapeHtml(al.artist)}">
          <div class="card-art-wrap">
            ${coverOrPlaceholder(al.cover_url, Icons.album)}
            ${al.has_lossless ? `<span class="card-canvas-chip" style="color:var(--gold);">FLAC</span>` : ""}
            <button class="card-play-fab" data-play-album="${escapeHtml(al.name)}|||${escapeHtml(al.artist)}">${Icons.play}</button>
          </div>
          <div class="card-title">${escapeHtml(al.name)}</div>
          <div class="card-sub">${escapeHtml(al.artist)} · ${al.track_count} temas</div>
        </div>
      `
        )
        .join("")}
    </div>
  `;
}

// ======================= SETTINGS VIEW =======================
function renderSettingsView() {
  const lib = state.library;
  const cfg = state.config;
  const effectiveFmt = lib.preferred_download_any_format || lib.download_any_audio_format || "No detectado";
  const diskFmt = lib.download_any_audio_format;
  const upd = state.updateInfo;
  const prog = state.updateProgress;

  return `
    <div class="greeting-row">
      <div>
        <h1 class="greeting-title">Configuración</h1>
        <p class="greeting-sub">Audio, apariencia, actualizaciones automáticas, escritorio y carpetas de música</p>
      </div>
    </div>

    <div class="settings-grid">
      <!-- AUDIO & ESCRITORIO -->
      <div class="settings-card">
        <h3>${Icons.sliders} Audio y Escritorio</h3>
        <p class="settings-desc">
          Ajustá el ecualizador de 10 bandas, la normalización de volumen, el crossfade y el comportamiento en segundo plano.
        </p>

        <div class="spec-grid">
          <div class="spec-item">
            <div class="spec-label">Ecualizador</div>
            <div class="spec-val" style="color:${cfg.eq_enabled ? "var(--accent)" : "var(--text-secondary)"};">
              ${cfg.eq_enabled ? `Activo (${escapeHtml(cfg.eq_preset)})` : "Desactivado"}
            </div>
          </div>
          <div class="spec-item">
            <div class="spec-label">Crossfade</div>
            <div class="spec-val">${cfg.crossfade_secs > 0 ? `${cfg.crossfade_secs} s` : "Off"}</div>
          </div>
        </div>

        <div>
          <button class="btn-primary" id="settings-open-eq">${Icons.sliders}<span>Abrir Ecualizador y Audio</span></button>
        </div>

        <div class="toggle-row">
          <div>
            <div style="font-size:13px;font-weight:700;">Discord Rich Presence</div>
            <div style="font-size:12px;color:var(--text-secondary);">Muestra lo que estás escuchando en Play Any en tu perfil de Discord.</div>
          </div>
          <button id="toggle-discord-rpc" class="switch ${cfg.discord_rpc_enabled ? "on" : ""}" role="switch"></button>
        </div>

        <div class="toggle-row">
          <div>
            <div style="font-size:13px;font-weight:700;">Minimizar a la bandeja al cerrar</div>
            <div style="font-size:12px;color:var(--text-secondary);">Al cerrar la ventana sigue sonando junto al reloj de Windows (System Tray).</div>
          </div>
          <button id="toggle-minimize-tray" class="switch ${cfg.minimize_to_tray ? "on" : ""}" role="switch"></button>
        </div>
      </div>

      <!-- ACTUALIZACIONES -->
      <div class="settings-card">
        <h3>${Icons.download} Actualizaciones de Play Any</h3>
        <div class="spec-grid">
          <div class="spec-item">
            <div class="spec-label">Versión instalada</div>
            <div class="spec-val">v${escapeHtml(lib.app_version || "1.0.6")}</div>
          </div>
          <div class="spec-item">
            <div class="spec-label">Estado</div>
            <div class="spec-val" style="color:${upd?.update_available ? "var(--accent)" : "var(--text-primary)"};">
              ${
                state.updateChecking
                  ? "Buscando..."
                  : upd
                    ? upd.update_available
                      ? `Nueva: v${escapeHtml(upd.latest_version)}`
                      : "Actualizada"
                    : "Sin comprobar"
              }
            </div>
          </div>
        </div>

        ${
          upd?.update_available
            ? `
          <div class="notice-box ok">
            <b>¡Disponible Play Any v${escapeHtml(upd.latest_version)}!</b> Podés actualizar automáticamente en un clic sin entrar a GitHub.
          </div>
          ${upd.release_notes ? `<div class="release-notes-box">${escapeHtml(upd.release_notes)}</div>` : ""}
        `
            : upd
              ? `<p class="settings-desc">${escapeHtml(upd.release_notes || "Ya estás usando la última versión publicada en GitHub.")}</p>`
              : `<p class="settings-desc">Play Any consulta los releases oficiales en GitHub (<code>Neflim/play-any</code>) y puede descargarse y reemplazarse solo.</p>`
        }

        ${
          state.updateInstalling && prog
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

        <div style="display:flex;gap:10px;flex-wrap:wrap;">
          <button class="btn-secondary" id="settings-check-updates" ${state.updateChecking || state.updateInstalling ? "disabled" : ""}>
            ${Icons.refresh}
            <span>${state.updateChecking ? "Comprobando..." : "Buscar actualizaciones"}</span>
          </button>
          ${
            upd?.update_available && upd.asset_download_url
              ? `
            <button class="btn-primary" id="settings-install-update" ${state.updateInstalling ? "disabled" : ""}>
              ${Icons.download}
              <span>${state.updateInstalling ? "Instalando..." : `Actualizar a v${escapeHtml(upd.latest_version)}`}</span>
            </button>
          `
              : upd?.update_available
                ? `<button class="btn-primary" id="settings-open-release">Abrir release en GitHub</button>`
                : ""
          }
        </div>

        <div class="toggle-row">
          <div>
            <div style="font-size:13px;font-weight:700;">Buscar actualizaciones al iniciar</div>
            <div style="font-size:12px;color:var(--text-secondary);">Te avisa con un botón arriba apenas salga una versión nueva.</div>
          </div>
          <button id="toggle-auto-updates" class="switch ${cfg.auto_check_updates ? "on" : ""}" role="switch"></button>
        </div>
      </div>

      <!-- DISEÑOS DE INTERFAZ (ARQUITECTURA REAL) -->
      <div class="settings-card settings-card-wide">
        <h3>${Icons.sparkles} Diseño de interfaz (Layouts)</h3>
        <p class="settings-desc">
          Cada diseño cambia la distribución real de Play Any: navegación superior, reproductor arriba tipo estudio, isla flotante, Canvas protagonista o tocadiscos Vinilo. También podés cambiar esto desde el ícono de paleta arriba en cualquier pantalla.
        </p>
        ${renderLayoutCardsHtml(cfg.ui_layout || "spotify")}
      </div>

      <!-- GAMA DE COLORES (INDEPENDIENTE DEL LAYOUT) -->
      <div class="settings-card settings-card-wide">
        <h3>${Icons.palette} Gama de colores</h3>
        <p class="settings-desc">
          Combiná cualquier paleta de colores con el diseño de interfaz que prefieras. Activá <b>Camaleón (Portada)</b> para que toda la app tome los colores de la canción actual.
        </p>
        ${renderPaletteCardsHtml(cfg.ui_palette || "emerald")}
      </div>

      <!-- INTEGRACION DOWNLOAD ANY -->
      <div class="settings-card">
        <h3>${Icons.link} Integración con Download Any</h3>
        <p class="settings-desc">
          ${
            lib.download_any_detected
              ? `<b>Download Any detectado.</b> Play Any vigila su carpeta de descargas en tiempo real y mantiene tu formato preferido sincronizado.`
              : `No se detectó la configuración de Download Any todavía. En cuanto la abras una vez, Play Any la vinculará automáticamente.`
          }
        </p>

        <div class="spec-grid">
          <div class="spec-item">
            <div class="spec-label">Formato preferido</div>
            <div class="spec-val">${escapeHtml(effectiveFmt)}</div>
          </div>
          <div class="spec-item">
            <div class="spec-label">Motor yt-dlp + FFmpeg</div>
            <div class="spec-val" style="color:${lib.ytdlp_available ? "var(--accent)" : "var(--gold)"};">
              ${lib.ytdlp_available ? "Listo (Descarga rápida)" : lib.ffmpeg_available ? "Solo FFmpeg" : "No encontrado"}
            </div>
          </div>
        </div>

        ${
          lib.download_any_detected
            ? `
          <div style="display:flex;flex-direction:column;gap:8px;">
            <div class="field-label">Formato de descarga de audio para Download Any:</div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              ${["Opus", "Flac", "M4a", "Mp3"]
                .map(
                  (fmt) => `
                <button class="pill ${effectiveFmt === fmt ? "active pill-opus" : ""}" data-set-da-fmt="${fmt}">
                  ${fmt === "Opus" ? "Opus (Recomendado YT)" : fmt === "Flac" ? "FLAC (Lossless)" : fmt}
                </button>
              `
                )
                .join("")}
            </div>
          </div>
          ${
            lib.download_any_running
              ? `<div class="notice-box">
                  <b>Download Any está abierto ahora:</b> cerralo y volvelo a abrir después de cambiar el formato para que tome <b>${escapeHtml(effectiveFmt)}</b>.
                </div>`
              : diskFmt && lib.preferred_download_any_format && diskFmt !== lib.preferred_download_any_format
                ? `<div class="notice-box">
                    El archivo de Download Any estaba en <b>${escapeHtml(diskFmt)}</b>; tocá de nuevo tu formato para resincronizarlo.
                  </div>`
                : ""
          }
        `
            : ""
        }

        <div class="toggle-row">
          <div>
            <div style="font-size:13px;font-weight:700;">Auto-detectar Canvas por ID de YouTube</div>
            <div style="font-size:12px;color:var(--text-secondary);">Si descargaste el audio y el video con el mismo [ID], los vincula solos.</div>
          </div>
          <button id="toggle-auto-canvas" class="switch ${cfg.auto_match_canvas_by_id ? "on" : ""}" role="switch"></button>
        </div>

        <div class="toggle-row">
          <div>
            <div style="font-size:13px;font-weight:700;">Dejar los videos listos para el celu</div>
            <div style="font-size:12px;color:var(--text-secondary);">Guarda una copia de cada Canvas en la carpeta <b>Canvas</b> de tu música, con el nombre de su canción. Al pasar tu música al celu, los videos van incluidos.</div>
          </div>
          <button id="toggle-music-canvas" class="switch ${cfg.canvas_in_music_folder ? "on" : ""}" role="switch"></button>
        </div>

        <div class="toggle-row">
          <div>
            <div style="font-size:13px;font-weight:700;">Exportar videos a otra carpeta</div>
            <div style="font-size:12px;color:var(--text-secondary);">Copia todos los Canvas donde elijas. En el celu, elegí esa carpeta en Config → Videos en las canciones.</div>
          </div>
          <button class="btn-secondary" id="settings-export-canvas">${Icons.canvas}<span>Exportar</span></button>
        </div>

        <div class="toggle-row">
          <div>
            <div style="font-size:13px;font-weight:700;">Sincronizar carpeta de Download Any</div>
            <div style="font-size:12px;color:var(--text-secondary);">Mantiene siempre incluida la carpeta de salida de Download Any.</div>
          </div>
          <button id="toggle-sync-da" class="switch ${cfg.sync_download_any_folder ? "on" : ""}" role="switch"></button>
        </div>
      </div>

      <!-- CARPETAS DE BIBLIOTECA -->
      <div class="settings-card">
        <h3>${Icons.folder} Carpetas de tu biblioteca</h3>
        <p class="settings-desc">
          Play Any escanea estas carpetas (y subcarpetas) buscando <b>.opus</b>, <b>.flac</b>, .m4a, .mp3 y .wav, con caché incremental instantánea.
        </p>

        <div class="folder-list">
          ${
            lib.folders.length
              ? lib.folders
                  .map(
                    (f) => `
              <div class="folder-row">
                <span class="folder-path" title="${escapeHtml(f)}">${escapeHtml(f)}</span>
                <button class="icon-btn-sm" data-remove-folder="${escapeHtml(f)}" title="Quitar carpeta" style="color:var(--danger);">
                  ${Icons.trash}
                </button>
              </div>
            `
                  )
                  .join("")
              : `<div style="font-size:12.5px;color:var(--text-muted);">No hay carpetas configuradas todavía.</div>`
          }
        </div>

        <div style="display:flex;gap:10px;margin-top:4px;flex-wrap:wrap;">
          <button class="btn-primary" id="settings-add-folder">${Icons.plus}<span>Agregar carpeta</span></button>
          <button class="btn-secondary" id="settings-rescan">${Icons.refresh}<span>Re-escanear ahora</span></button>
        </div>
      </div>
    </div>
  `;
}

// ======================= MAIN DISPATCHER =======================
export function renderMainView(container, callbacks) {
  const { type, param } = state.view;
  let html = "";

  if (type === "home") {
    html = renderHomeView();
  } else if (type === "songs") {
    const tracks = getFilteredTracks(state.library.tracks);
    html = renderCollectionView({
      kicker: "Tu biblioteca",
      title: "Todas las canciones",
      subtitle: "Ordenadas desde lo más reciente · Usá Ctrl+Clic, Shift+Clic o Seleccionar varias para armar playlists rápido",
      coverUrl: tracks.find((t) => t.cover_url)?.cover_url || null,
      tracks,
    });
  } else if (type === "liked") {
    const tracks = getFilteredTracks(state.library.tracks.filter((t) => t.liked));
    html = renderCollectionView({
      kicker: "Playlist",
      title: "Tus Me Gusta",
      subtitle: "Tus canciones favoritas siempre a mano",
      isLikedHero: true,
      tracks,
    });
  } else if (type === "artists") {
    html = renderArtistsView();
  } else if (type === "artist") {
    const artistTracks = getFilteredTracks(
      state.library.tracks.filter((t) => t.artist === param)
    );
    const artistSummary = state.library.artists.find((a) => a.name === param) || {
      name: param || "Artista",
      cover_url: artistTracks.find((t) => t.cover_url)?.cover_url || null,
      has_custom_cover: false,
    };
    html = renderCollectionView({
      kicker: "Artista",
      title: artistSummary.name,
      subtitle: `${new Set(artistTracks.map((t) => t.album)).size} álbumes en tu biblioteca`,
      coverUrl: artistSummary.cover_url,
      isRound: true,
      tracks: artistTracks,
      artistSummary,
    });
  } else if (type === "albums") {
    html = renderAlbumsView();
  } else if (type === "album") {
    const [albumName, albumArtist] = (param || "").split("|||");
    const albumTracks = getFilteredTracks(
      state.library.tracks.filter(
        (t) =>
          t.album === albumName &&
          ((t.album_artist || t.artist) === albumArtist || !albumArtist)
      )
    ).sort((a, b) => (a.track_number || 9999) - (b.track_number || 9999));

    html = renderCollectionView({
      kicker: "Álbum",
      title: albumName || "Álbum",
      subtitle: albumArtist || "",
      coverUrl: albumTracks.find((t) => t.cover_url)?.cover_url || null,
      tracks: albumTracks,
    });
  } else if (type === "playlist") {
    const pl = state.library.playlists.find((p) => p.id === param);
    if (!pl) {
      html = renderHomeView();
    } else {
      const plTracks = getFilteredTracks(
        pl.track_ids.map((id) => getTrack(id)).filter(Boolean)
      );
      html = renderCollectionView({
        kicker: "Playlist",
        title: pl.name,
        subtitle: pl.description || "Arrastrá canciones para cambiar el orden · Clic en la portada para personalizarla",
        coverUrl: pl.cover_url || plTracks.find((t) => t.cover_url)?.cover_url || null,
        tracks: plTracks,
        playlist: pl,
      });
    }
  } else if (type === "stats") {
    html = renderStatsView();
  } else if (type === "settings") {
    html = renderSettingsView();
  }

  const prevScrollTop = container.scrollTop;
  container.innerHTML = html;
  bindMainViewEvents(container, callbacks);
  if (prevScrollTop > 0) {
    container.scrollTop = prevScrollTop;
  }
}

function bindMainViewEvents(container, callbacks) {
  container.querySelectorAll("[data-nav-target]").forEach((el) => {
    el.addEventListener("click", (e) => {
      if (e.target.closest("button[data-play-list]")) return;
      callbacks.navigateTo(el.dataset.navTarget);
    });
  });

  // Sortable columns
  container.querySelectorAll("[data-sort-col]").forEach((btn) => {
    btn.addEventListener("click", () => {
      callbacks.toggleSort(btn.dataset.sortCol);
    });
  });

  // Multi-select mode toggle
  container.querySelector("#btn-toggle-select-mode")?.addEventListener("click", () => {
    callbacks.toggleSelectMode();
  });

  // Track rows (play, multi-select via Ctrl/Shift/SelectMode, right-click menu)
  container.querySelectorAll("[data-track-row]").forEach((row) => {
    row.addEventListener("click", (e) => {
      if (
        e.target.closest("[data-like-track]") ||
        e.target.closest("[data-track-menu]") ||
        e.target.closest("[data-open-artist]") ||
        e.target.closest("[data-open-album]")
      ) {
        return;
      }
      const trackId = row.dataset.trackRow;
      const listEl = row.closest("[data-track-queue]");
      const visibleIds = listEl ? listEl.dataset.trackQueue.split(",").filter(Boolean) : [];

      if (
        state.selectMode ||
        state.selectedTrackIds.size > 0 ||
        e.ctrlKey ||
        e.metaKey ||
        e.shiftKey ||
        e.target.closest("[data-select-box]")
      ) {
        callbacks.handleTrackSelect(trackId, visibleIds, {
          shiftKey: e.shiftKey,
          ctrlKey: e.ctrlKey || e.metaKey || state.selectMode || state.selectedTrackIds.size > 0,
        });
        return;
      }

      if (trackId === state.playback.track_id) {
        if (state.config.ui_layout === "vinyl-retro" && !state.vinylMode) {
          if (!state.playback.is_playing) callbacks.togglePlayPause();
          callbacks.toggleVinylMode(true);
          return;
        }
        callbacks.togglePlayPause();
        return;
      }
      callbacks.playTrack(trackId, visibleIds);
    });

    row.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      callbacks.openTrackContextMenu(row.dataset.trackRow, e.clientX, e.clientY, row.dataset.playlistCtx || null);
    });
  });

  // Drag & Drop playlist track reordering
  const reorderList = container.querySelector("[data-playlist-reorder]");
  const reorderPlId = reorderList?.dataset.playlistReorder;
  if (reorderPlId) {
    let dragFromIdx = null;
    reorderList.querySelectorAll("[data-pl-drag-idx]").forEach((row) => {
      row.addEventListener("dragstart", () => {
        dragFromIdx = Number(row.dataset.plDragIdx);
        row.classList.add("dragging");
      });
      row.addEventListener("dragend", () => {
        row.classList.remove("dragging");
        reorderList.querySelectorAll(".drag-over-top,.drag-over-bottom").forEach((n) => {
          n.classList.remove("drag-over-top", "drag-over-bottom");
        });
      });
      row.addEventListener("dragover", (e) => {
        if (dragFromIdx === null) return;
        e.preventDefault();
        const targetIdx = Number(row.dataset.plDragIdx);
        row.classList.toggle("drag-over-top", targetIdx < dragFromIdx);
        row.classList.toggle("drag-over-bottom", targetIdx > dragFromIdx);
      });
      row.addEventListener("dragleave", () => {
        row.classList.remove("drag-over-top", "drag-over-bottom");
      });
      row.addEventListener("drop", (e) => {
        e.preventDefault();
        const targetIdx = Number(row.dataset.plDragIdx);
        row.classList.remove("drag-over-top", "drag-over-bottom");
        if (dragFromIdx !== null && dragFromIdx !== targetIdx) {
          callbacks.reorderPlaylist(reorderPlId, dragFromIdx, targetIdx);
        }
        dragFromIdx = null;
      });
    });
  }

  container.querySelectorAll("[data-like-track]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      callbacks.toggleLike(btn.dataset.likeTrack);
    });
  });

  container.querySelectorAll("[data-track-menu]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const row = btn.closest("[data-track-row]");
      const rect = btn.getBoundingClientRect();
      callbacks.openTrackContextMenu(btn.dataset.trackMenu, rect.left - 180, rect.bottom + 4, row?.dataset.playlistCtx || null);
    });
  });

  // Quick cards & recent cards play
  container.querySelectorAll("[data-quick-play], [data-card-play]").forEach((el) => {
    el.addEventListener("click", (e) => {
      if (e.target.closest("[data-card-menu]")) return;
      e.stopPropagation();
      const id = el.dataset.quickPlay || el.dataset.cardPlay;
      if (id === state.playback.track_id) {
        callbacks.togglePlayPause();
      } else {
        const queue = getFilteredTracks(state.library.tracks).map((t) => t.id);
        callbacks.playTrack(id, queue);
      }
    });
  });

  container.querySelectorAll("[data-ctx-track]").forEach((el) => {
    el.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      callbacks.openTrackContextMenu(el.dataset.ctxTrack, e.clientX, e.clientY, null);
    });
  });

  container.querySelectorAll("[data-card-menu]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const rect = btn.getBoundingClientRect();
      callbacks.openTrackContextMenu(btn.dataset.cardMenu, rect.left - 190, rect.bottom + 4, null);
    });
  });

  container.querySelectorAll("[data-quick-add-pl]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      callbacks.addTrackToPlaylist(btn.dataset.quickAddPl, btn.dataset.quickAddTrack);
    });
  });

  // Custom cover pickers & multi-add modal
  container.querySelectorAll("[data-pick-pl-cover]").forEach((el) => {
    el.addEventListener("click", () => callbacks.pickPlaylistCover(el.dataset.pickPlCover));
  });
  container.querySelectorAll("[data-clear-pl-cover]").forEach((el) => {
    el.addEventListener("click", () => callbacks.clearPlaylistCover(el.dataset.clearPlCover));
  });
  container.querySelectorAll("[data-pick-artist-cover]").forEach((el) => {
    el.addEventListener("click", () => callbacks.pickArtistCover(el.dataset.pickArtistCover));
  });
  container.querySelectorAll("[data-clear-artist-cover]").forEach((el) => {
    el.addEventListener("click", () => callbacks.clearArtistCover(el.dataset.clearArtistCover));
  });
  container.querySelectorAll("[data-open-multi-add]").forEach((btn) => {
    btn.addEventListener("click", () => callbacks.openMultiAdd(btn.dataset.openMultiAdd));
  });

  // Artist / Album open & play
  container.querySelectorAll("[data-open-artist]").forEach((el) => {
    el.addEventListener("click", (e) => {
      if (e.target.closest("[data-play-artist]")) return;
      e.stopPropagation();
      callbacks.navigateTo("artist", el.dataset.openArtist);
    });
  });
  container.querySelectorAll("[data-play-artist]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const tracks = state.library.tracks.filter((t) => t.artist === btn.dataset.playArtist);
      if (tracks.length) callbacks.playTrack(tracks[0].id, tracks.map((t) => t.id));
    });
  });
  container.querySelectorAll("[data-open-album]").forEach((el) => {
    el.addEventListener("click", (e) => {
      if (e.target.closest("[data-play-album]")) return;
      e.stopPropagation();
      callbacks.navigateTo("album", el.dataset.openAlbum);
    });
  });
  container.querySelectorAll("[data-play-album]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const [alName, alArtist] = btn.dataset.playAlbum.split("|||");
      const tracks = state.library.tracks.filter(
        (t) => t.album === alName && (t.album_artist || t.artist) === alArtist
      );
      if (tracks.length) callbacks.playTrack(tracks[0].id, tracks.map((t) => t.id));
    });
  });

  // Collection play / shuffle
  container.querySelectorAll("[data-play-list]").forEach((btn) => {
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const ids = btn.dataset.playList.split(",").filter(Boolean);
      if (ids.length) callbacks.playTrack(ids[0], ids);
    });
  });
  container.querySelectorAll("[data-shuffle-list]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const ids = btn.dataset.shuffleList.split(",").filter(Boolean);
      if (!ids.length) return;
      const shuffled = [...ids].sort(() => Math.random() - 0.5);
      callbacks.playTrack(shuffled[0], shuffled);
    });
  });

  // Playlist edit / delete
  container.querySelectorAll("[data-edit-playlist]").forEach((btn) => {
    btn.addEventListener("click", () => callbacks.openEditPlaylist(btn.dataset.editPlaylist));
  });
  container.querySelectorAll("[data-delete-playlist]").forEach((btn) => {
    btn.addEventListener("click", () => callbacks.deletePlaylist(btn.dataset.deletePlaylist));
  });

  // Home / Settings controls
  container.querySelector("#empty-add-folder")?.addEventListener("click", () => callbacks.addFolder());
  container.querySelector("#empty-quick-dl")?.addEventListener("click", () => callbacks.openQuickDownload());
  container.querySelector("#settings-add-folder")?.addEventListener("click", () => callbacks.addFolder());
  container.querySelector("#settings-export-canvas")?.addEventListener("click", () => callbacks.exportCanvases());
  container.querySelector("#settings-rescan")?.addEventListener("click", () => callbacks.rescanLibrary());
  container.querySelector("#settings-open-eq")?.addEventListener("click", () => callbacks.openEqModal());
  container.querySelector("#banner-switch-opus")?.addEventListener("click", () => callbacks.setDownloadAnyFormat("Opus"));

  container.querySelectorAll("[data-set-da-fmt]").forEach((btn) => {
    btn.addEventListener("click", () => callbacks.setDownloadAnyFormat(btn.dataset.setDaFmt));
  });
  container.querySelectorAll("[data-remove-folder]").forEach((btn) => {
    btn.addEventListener("click", () => callbacks.removeFolder(btn.dataset.removeFolder));
  });
  container.querySelector("#toggle-auto-canvas")?.addEventListener("click", () => {
    callbacks.updatePreferences({ auto_match_canvas_by_id: !state.config.auto_match_canvas_by_id });
  });
  container.querySelector("#toggle-music-canvas")?.addEventListener("click", () => {
    callbacks.setCanvasInMusicFolder(!state.config.canvas_in_music_folder);
  });
  container.querySelector("#toggle-sync-da")?.addEventListener("click", () => {
    callbacks.updatePreferences({ sync_download_any_folder: !state.config.sync_download_any_folder });
  });
  container.querySelector("#toggle-auto-updates")?.addEventListener("click", () => {
    callbacks.updatePreferences({ auto_check_updates: !state.config.auto_check_updates });
  });
  container.querySelector("#toggle-discord-rpc")?.addEventListener("click", () => {
    callbacks.updatePreferences({ discord_rpc_enabled: !state.config.discord_rpc_enabled });
  });
  container.querySelector("#toggle-minimize-tray")?.addEventListener("click", () => {
    callbacks.updatePreferences({ minimize_to_tray: !state.config.minimize_to_tray });
  });
  bindAppearanceEvents(container, callbacks);
  container.querySelector("#settings-check-updates")?.addEventListener("click", () => callbacks.checkUpdates(false));
  container.querySelector("#settings-install-update")?.addEventListener("click", () => callbacks.installUpdate());
  container.querySelector("#settings-open-release")?.addEventListener("click", () => {
    if (state.updateInfo?.release_url) callbacks.openExternalUrl(state.updateInfo.release_url);
  });
}
