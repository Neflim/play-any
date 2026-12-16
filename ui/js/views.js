import { Icons, eqBarsHtml } from "./icons.js";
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

// Shared Spotify-style Track Table Renderer
function renderTrackTable(tracks, options = {}) {
  const { showAlbum = true, playlistId = null } = options;
  if (!tracks.length) {
    return `
      <div class="empty-state">
        <div class="empty-icon">${Icons.music}</div>
        <div class="empty-title">No hay canciones para mostrar</div>
        <div class="empty-desc">
          Probá limpiando los filtros o descargá música en <b>Opus</b> o <b>FLAC</b> con Download Any en tus carpetas configuradas.
        </div>
      </div>
    `;
  }

  const activeId = state.playback.track_id;
  const isPlaying = state.playback.is_playing;

  const rows = tracks
    .map((t, idx) => {
      const isActive = t.id === activeId;
      return `
        <div
          class="track-row ${isActive ? "active" : ""} ${isActive && !isPlaying ? "paused" : ""}"
          data-track-row="${t.id}"
          data-playlist-ctx="${playlistId || ""}"
        >
          <div class="track-idx">
            <span class="idx-num">${isActive && isPlaying ? eqBarsHtml() : idx + 1}</span>
            <span class="idx-play">${isActive && isPlaying ? Icons.pause : Icons.play}</span>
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
      <div style="text-align:center;">#</div>
      <div>Título</div>
      <div class="hide-narrow">${showAlbum ? "Álbum" : ""}</div>
      <div>Formato</div>
      <div class="col-right" title="Duración">${Icons.clock.replace("<svg ", '<svg style="width:14px;height:14px;" ')}</div>
    </div>
    <div class="track-list" data-track-queue="${tracks.map((t) => t.id).join(",")}">
      ${rows}
    </div>
  `;
}

// ======================= HOME VIEW =======================
function renderHomeView() {
  const allTracks = state.library.tracks;
  const filtered = getFilteredTracks(allTracks);

  // Empty library onboarding (2x1 with Download Any)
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
            state.library.download_any_detected && state.library.download_any_audio_format !== "Opus"
              ? `<button class="btn-secondary" id="empty-switch-opus">${Icons.sparkles}<span>Configurar Download Any en Opus</span></button>`
              : ""
          }
        </div>
      </div>
    `;
  }

  // Smart 2x1 tip banner when Download Any is detected on MP3
  const showOpusBanner =
    state.library.download_any_detected &&
    state.library.download_any_audio_format &&
    state.library.download_any_audio_format !== "Opus" &&
    state.library.download_any_audio_format !== "Flac";

  const likedTracks = allTracks.filter((t) => t.liked);
  const opusCount = allTracks.filter((t) => t.codec === "OPUS").length;
  const flacCount = allTracks.filter((t) => t.codec === "FLAC").length;

  // Spotify-style 6 quick-access tiles (Liked + 5 recent/most played tracks)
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
          <div class="quick-card ${isCurrent && state.playback.is_playing ? "is-playing" : ""}" data-quick-play="${t.id}">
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
            Combo 2x1 con Download Any detectado
          </div>
          <div class="da-banner-desc">
            Tu Download Any está descargando audio en <b>${escapeHtml(state.library.download_any_audio_format)}</b>. Cambialo a <b>Opus</b> en un clic para bajar música de YouTube sin recodificar y con calidad nativa.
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
            <div class="media-card ${isCurrent && state.playback.is_playing ? "is-playing" : ""}" data-card-play="${t.id}">
              <div class="card-art-wrap">
                ${coverOrPlaceholder(t.cover_url)}
                ${
                  t.canvas_url
                    ? `<span class="card-canvas-chip">${Icons.canvas}CANVAS</span>`
                    : ""
                }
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

// ======================= SONGS / LIKED / PLAYLIST / ARTIST / ALBUM DETAIL =======================
function renderCollectionView({ kicker, title, subtitle, coverUrl, isRound, isLikedHero, tracks, playlist = null }) {
  const totalDur = tracks.reduce((acc, t) => acc + (t.duration_secs || 0), 0);
  const trackIdsStr = tracks.map((t) => t.id).join(",");

  return `
    <div class="hero-header">
      <div class="hero-cover ${isRound ? "round" : ""} ${isLikedHero ? "liked-grad" : ""}">
        ${isLikedHero ? Icons.heartFilled : coverOrPlaceholder(coverUrl, isRound ? Icons.artist : Icons.music)}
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

    <div class="hero-actions">
      <button class="big-play-btn" data-play-list="${trackIdsStr}" title="Reproducir todo" ${tracks.length ? "" : "disabled"}>
        ${Icons.play}
      </button>
      <button class="btn-secondary" data-shuffle-list="${trackIdsStr}" ${tracks.length ? "" : "disabled"}>
        ${Icons.shuffle}
        <span>Aleatorio</span>
      </button>
      ${
        playlist
          ? `
        <button class="btn-ghost" data-edit-playlist="${playlist.id}">${Icons.edit}<span>Editar</span></button>
        <button class="btn-ghost" data-delete-playlist="${playlist.id}" style="color:var(--danger);">${Icons.trash}<span>Eliminar</span></button>
      `
          : ""
      }
    </div>

    ${renderTrackTable(tracks, { showAlbum: kicker !== "Álbum", playlistId: playlist?.id || null })}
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

// ======================= SETTINGS & DOWNLOAD ANY 2x1 VIEW =======================
function renderSettingsView() {
  const lib = state.library;
  const cfg = state.config;
  const daFmt = lib.download_any_audio_format || "No detectado";

  return `
    <div class="greeting-row">
      <div>
        <h1 class="greeting-title">Configuración y Combo 2x1</h1>
        <p class="greeting-sub">Integración directa con Download Any, carpetas de música y motor de Canvas</p>
      </div>
    </div>

    <div class="settings-grid">
      <div class="settings-card">
        <h3>${Icons.link} Integración con Download Any</h3>
        <p class="settings-desc">
          ${
            lib.download_any_detected
              ? `<b>Download Any detectado correctamente.</b> Play Any escucha automáticamente su carpeta de descargas para que cada canción aparezca al instante.`
              : `No se detectó la configuración de Download Any todavía. En cuanto la abras una vez, Play Any la vinculará automáticamente.`
          }
        </p>

        <div class="spec-grid">
          <div class="spec-item">
            <div class="spec-label">Formato actual</div>
            <div class="spec-val">${escapeHtml(daFmt)}</div>
          </div>
          <div class="spec-item">
            <div class="spec-label">FFmpeg Canvas</div>
            <div class="spec-val" style="color:${lib.ffmpeg_available ? "var(--accent)" : "var(--gold)"};">
              ${lib.ffmpeg_available ? "Listo (Download Any)" : "No encontrado"}
            </div>
          </div>
        </div>

        ${
          lib.download_any_detected
            ? `
          <div style="display:flex;flex-direction:column;gap:8px;">
            <div class="field-label">Cambiar formato de audio en Download Any:</div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              ${["Opus", "Flac", "M4a", "Mp3"]
                .map(
                  (fmt) => `
                <button class="pill ${daFmt === fmt ? "active pill-opus" : ""}" data-set-da-fmt="${fmt}">
                  ${fmt === "Opus" ? "Opus (Recomendado YT)" : fmt === "Flac" ? "FLAC (Lossless)" : fmt}
                </button>
              `
                )
                .join("")}
            </div>
          </div>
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
            <div style="font-size:13px;font-weight:700;">Sincronizar carpeta de Download Any</div>
            <div style="font-size:12px;color:var(--text-secondary);">Mantiene siempre incluida la carpeta de salida de Download Any.</div>
          </div>
          <button id="toggle-sync-da" class="switch ${cfg.sync_download_any_folder ? "on" : ""}" role="switch"></button>
        </div>
      </div>

      <div class="settings-card">
        <h3>${Icons.folder} Carpetas de tu biblioteca</h3>
        <p class="settings-desc">
          Play Any escanea estas carpetas (y subcarpetas) buscando <b>.opus</b>, <b>.flac</b>, .m4a, .mp3 y .wav, y actualiza la app en vivo cuando llegan archivos nuevos.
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

        <div style="display:flex;gap:10px;margin-top:4px;">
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
      subtitle: "Ordenadas desde lo más reciente descargado · Motor Rust nativo para Opus y FLAC",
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
    html = renderCollectionView({
      kicker: "Artista",
      title: param || "Artista",
      subtitle: `${new Set(artistTracks.map((t) => t.album)).size} álbumes en tu biblioteca`,
      coverUrl: artistTracks.find((t) => t.cover_url)?.cover_url || null,
      isRound: true,
      tracks: artistTracks,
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
        subtitle: pl.description || "Playlist personalizada en Play Any",
        coverUrl: plTracks.find((t) => t.cover_url)?.cover_url || null,
        tracks: plTracks,
        playlist: pl,
      });
    }
  } else if (type === "settings") {
    html = renderSettingsView();
  }

  container.innerHTML = html;
  bindMainViewEvents(container, callbacks);
}

function bindMainViewEvents(container, callbacks) {
  // Navigation links inside content
  container.querySelectorAll("[data-nav-target]").forEach((el) => {
    el.addEventListener("click", (e) => {
      if (e.target.closest("button[data-play-list]")) return;
      callbacks.navigateTo(el.dataset.navTarget);
    });
  });

  // Track rows (click to play, click artist/album/like/menu)
  container.querySelectorAll("[data-track-row]").forEach((row) => {
    row.addEventListener("click", (e) => {
      if (e.target.closest("[data-like-track]") || e.target.closest("[data-track-menu]") || e.target.closest("[data-open-artist]") || e.target.closest("[data-open-album]")) {
        return;
      }
      const trackId = row.dataset.trackRow;
      if (trackId === state.playback.track_id) {
        callbacks.togglePlayPause();
        return;
      }
      const listEl = row.closest("[data-track-queue]");
      const queueIds = listEl ? listEl.dataset.trackQueue.split(",").filter(Boolean) : null;
      callbacks.playTrack(trackId, queueIds);
    });

    row.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      callbacks.openTrackContextMenu(row.dataset.trackRow, e.clientX, e.clientY, row.dataset.playlistCtx || null);
    });
  });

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

  // Play / Shuffle collection buttons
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

  // Home / Settings specific buttons
  container.querySelector("#empty-add-folder")?.addEventListener("click", () => callbacks.addFolder());
  container.querySelector("#settings-add-folder")?.addEventListener("click", () => callbacks.addFolder());
  container.querySelector("#settings-rescan")?.addEventListener("click", () => callbacks.rescanLibrary());
  container.querySelector("#banner-switch-opus")?.addEventListener("click", () => callbacks.setDownloadAnyFormat("Opus"));
  container.querySelector("#empty-switch-opus")?.addEventListener("click", () => callbacks.setDownloadAnyFormat("Opus"));

  container.querySelectorAll("[data-set-da-fmt]").forEach((btn) => {
    btn.addEventListener("click", () => callbacks.setDownloadAnyFormat(btn.dataset.setDaFmt));
  });
  container.querySelectorAll("[data-remove-folder]").forEach((btn) => {
    btn.addEventListener("click", () => callbacks.removeFolder(btn.dataset.removeFolder));
  });
  container.querySelector("#toggle-auto-canvas")?.addEventListener("click", () => {
    callbacks.updatePreferences({ auto_match_canvas_by_id: !state.config.auto_match_canvas_by_id });
  });
  container.querySelector("#toggle-sync-da")?.addEventListener("click", () => {
    callbacks.updatePreferences({ sync_download_any_folder: !state.config.sync_download_any_folder });
  });
}
