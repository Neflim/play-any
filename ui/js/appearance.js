import { Icons } from "./icons.js";
import { state, escapeHtml } from "./state.js";

// 6 genuinely distinct structural UI architectures (independent from color palette!)
export const UI_LAYOUTS = [
  {
    id: "spotify",
    name: "Estudio Clásico",
    tag: "3 columnas",
    desc: "Sidebar izquierda completa, biblioteca central, panel Canvas derecho y barra inferior.",
    wireframe: `
      <div class="wf wf-spotify">
        <div class="wf-top">
          <div class="wf-side"><span></span><span></span><span></span></div>
          <div class="wf-main"><div class="wf-grid"><i></i><i></i><i></i></div></div>
          <div class="wf-right"></div>
        </div>
        <div class="wf-player"><span></span><span class="wf-bar"></span><span></span></div>
      </div>
    `,
  },
  {
    id: "apple-top",
    name: "Barra Superior",
    tag: "Estilo Apple",
    desc: "Sin columna izquierda: navegación y playlists en barra horizontal arriba + reproductor cápsula abajo.",
    wireframe: `
      <div class="wf wf-apple">
        <div class="wf-navtop"><i></i><span></span><span></span><span></span></div>
        <div class="wf-top">
          <div class="wf-main"><div class="wf-grid"><i></i><i></i><i></i><i></i></div></div>
          <div class="wf-right"></div>
        </div>
        <div class="wf-player floating"><span></span><span class="wf-bar"></span><span></span></div>
      </div>
    `,
  },
  {
    id: "dock-floating",
    name: "Isla Flotante",
    tag: "Aura Glass",
    desc: "Fondo atmosférico reactivo a la portada, rail lateral flotante y reproductor cápsula suspendido.",
    wireframe: `
      <div class="wf wf-dock">
        <div class="wf-aura"></div>
        <div class="wf-top">
          <div class="wf-rail"><i></i><i></i><i></i></div>
          <div class="wf-main glass"><div class="wf-grid"><i></i><i></i><i></i></div></div>
          <div class="wf-right glass"></div>
        </div>
        <div class="wf-player pill"><span></span><span class="wf-bar"></span><span></span></div>
      </div>
    `,
  },
  {
    id: "studio-deck",
    name: "Mesa de Estudio",
    tag: "Deck Arriba",
    desc: "Reproductor protagonista arriba tipo equipo Hi-Fi, bordes precisos y filas compactas de alta densidad.",
    wireframe: `
      <div class="wf wf-deck">
        <div class="wf-player deck-top"><span></span><span class="wf-bar"></span><span></span></div>
        <div class="wf-top">
          <div class="wf-side"><span></span><span></span></div>
          <div class="wf-main dense"><em></em><em></em><em></em><em></em></div>
          <div class="wf-right"></div>
        </div>
      </div>
    `,
  },
  {
    id: "canvas-cinema",
    name: "Enfoque Canvas",
    tag: "Video Ancho",
    desc: "Rail compacto de íconos a la izquierda para darle máximo protagonismo al Canvas de 10s+.",
    wireframe: `
      <div class="wf wf-canvas">
        <div class="wf-top">
          <div class="wf-rail"><i></i><i></i><i></i></div>
          <div class="wf-main"><div class="wf-grid"><i></i><i></i></div></div>
          <div class="wf-right wide"></div>
        </div>
        <div class="wf-player"><span></span><span class="wf-bar"></span><span></span></div>
      </div>
    `,
  },
  {
    id: "vinyl-retro",
    name: "Vinilo Retro",
    tag: "Tocadiscos",
    desc: "Al elegir un tema abre el disco giratorio con barra circular; portadas con vinilo asomando al pasar el mouse.",
    wireframe: `
      <div class="wf wf-vinyl">
        <div class="wf-vinyl-ring">
          <div class="wf-vinyl-disc"><i></i></div>
        </div>
      </div>
    `,
  },
];

// 8 independent color palettes compatible with EVERY UI layout!
export const UI_PALETTES = [
  {
    id: "emerald",
    name: "Spotify Verde",
    desc: "Grafito oscuro clásico y verde vibrante",
    swatches: ["#000000", "#121214", "#1ed760"],
  },
  {
    id: "crimson",
    name: "Apple Coral",
    desc: "Cristal translúcido y acento rojo coral",
    swatches: ["#0a0b10", "#1e2130", "#fa2d48"],
  },
  {
    id: "oled-cyan",
    name: "Tidal OLED Cian",
    desc: "Negro puro OLED y cian audiófilo",
    swatches: ["#000000", "#08090d", "#00e5ff"],
  },
  {
    id: "amber-vinyl",
    name: "Ámbar Analógico",
    desc: "Tonos cálidos espresso y dorado vintage",
    swatches: ["#0a0806", "#1c1610", "#f59e0b"],
  },
  {
    id: "violet-neon",
    name: "Amatista Synth",
    desc: "Índigo medianoche y violeta neón",
    swatches: ["#07050c", "#161124", "#a855f7"],
  },
  {
    id: "rose-gold",
    name: "Rosa Sakura",
    desc: "Obsidiana suave y rosa luminoso",
    swatches: ["#0b070a", "#1b1319", "#f472b6"],
  },
  {
    id: "ocean-blue",
    name: "Azul Zafiro",
    desc: "Pizarra profunda y azul cobalto limpio",
    swatches: ["#060b12", "#111b2a", "#38bdf8"],
  },
  {
    id: "adaptive",
    name: "Camaleón (Portada)",
    desc: "Adapta toda la paleta al color de la canción actual",
    swatches: ["#141418", "var(--accent)", "#fde047"],
    isAdaptive: true,
  },
];

export function renderLayoutCardsHtml(activeLayout) {
  return `
    <div class="layout-grid">
      ${UI_LAYOUTS.map(
        (l) => `
        <button class="layout-card ${activeLayout === l.id ? "active" : ""}" data-select-layout="${l.id}">
          <div class="layout-wireframe-box">${l.wireframe}</div>
          <div class="layout-card-head">
            <span class="theme-name">${escapeHtml(l.name)}</span>
            <span class="layout-tag">${escapeHtml(l.tag)}</span>
          </div>
          <div class="theme-desc">${escapeHtml(l.desc)}</div>
        </button>
      `
      ).join("")}
    </div>
  `;
}

export function renderPaletteCardsHtml(activePalette) {
  return `
    <div class="palette-grid">
      ${UI_PALETTES.map(
        (p) => `
        <button class="palette-card ${activePalette === p.id ? "active" : ""}" data-select-palette="${p.id}">
          <div class="palette-swatches ${p.isAdaptive ? "adaptive-swatch" : ""}">
            ${
              p.isAdaptive
                ? `<span class="palette-rainbow-bar"></span>`
                : p.swatches
                    .map((c) => `<span class="palette-dot" style="background:${c};"></span>`)
                    .join("")
            }
          </div>
          <div class="palette-meta">
            <div class="theme-name">${escapeHtml(p.name)}</div>
            <div class="theme-desc">${escapeHtml(p.desc)}</div>
          </div>
        </button>
      `
      ).join("")}
    </div>
  `;
}

export function bindAppearanceEvents(container, callbacks) {
  container.querySelectorAll("[data-select-layout]").forEach((btn) => {
    btn.addEventListener("click", () => {
      callbacks.setUiLayout(btn.dataset.selectLayout);
    });
  });

  container.querySelectorAll("[data-select-palette]").forEach((btn) => {
    btn.addEventListener("click", () => {
      callbacks.setUiPalette(btn.dataset.selectPalette);
    });
  });
}

export function openAppearanceModal(callbacks) {
  document.getElementById("modal-appearance")?.classList.add("open");
  renderAppearanceModal(callbacks);
}

export function renderAppearanceModal(callbacks) {
  const body = document.getElementById("modal-appearance-body");
  if (!body) return;
  const activeLayout = state.config.ui_layout || "spotify";
  const activePalette = state.config.ui_palette || "emerald";
  const layoutName = UI_LAYOUTS.find((l) => l.id === activeLayout)?.name || activeLayout;
  const paletteName = UI_PALETTES.find((p) => p.id === activePalette)?.name || activePalette;

  body.innerHTML = `
    <div class="appearance-summary-bar">
      <div style="display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
        <span class="codec-badge badge-opus">${Icons.sparkles} 48 combinaciones posibles</span>
        <span style="font-size:12.5px;color:var(--text-secondary);">
          Activo: <b>${escapeHtml(layoutName)}</b> + <b>${escapeHtml(paletteName)}</b>
        </span>
      </div>
    </div>

    <div class="appearance-block">
      <div class="appearance-block-head">
        <h4>1. Diseño de interfaz (arquitectura real)</h4>
        <span>Cambia dónde va la navegación, el reproductor y el protagonismo visual</span>
      </div>
      ${renderLayoutCardsHtml(activeLayout)}
    </div>

    <div class="appearance-block">
      <div class="appearance-block-head">
        <h4>2. Gama de colores (combinable con cualquier diseño)</h4>
        <span>Elegí tu paleta fija o activá <b>Camaleón</b> para seguir la portada</span>
      </div>
      ${renderPaletteCardsHtml(activePalette)}
    </div>
  `;

  bindAppearanceEvents(body, callbacks);
}
