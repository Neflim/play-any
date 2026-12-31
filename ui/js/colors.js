// Colores que salen de la portada de la canción.
const DEFAULT_RGB = [30, 215, 96];
const HUE_BINS = 24;
const colorCache = new Map();
let wantedUrl = null;

/** Píxeles del cuadrado central de una imagen: a los costados las de YouTube traen relleno. */
export async function coverPixels(url, size) {
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.src = url;
  await img.decode();
  const canvas = document.createElement("canvas");
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext("2d");
  const side = Math.min(img.naturalWidth, img.naturalHeight);
  ctx.drawImage(
    img,
    (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side,
    0, 0, size, size
  );
  return ctx.getImageData(0, 0, size, size).data;
}

/**
 * El color que más se ve en la portada. Agrupa los píxeles por tono, y cada uno pesa según lo
 * vivo que es: un punto suelto muy saturado ya no le gana al color que cubre media tapa.
 */
function dominantColor(pixels) {
  const bins = Array.from({ length: HUE_BINS }, () => [0, 0, 0, 0]);
  const all = [0, 0, 0, 0];
  const add = (sum, r, g, b, weight) => {
    sum[0] += r * weight;
    sum[1] += g * weight;
    sum[2] += b * weight;
    sum[3] += weight;
  };
  for (let i = 0; i < pixels.length; i += 4) {
    const [r, g, b] = [pixels[i], pixels[i + 1], pixels[i + 2]];
    add(all, r, g, b, 1);
    const [hue, sat, light] = rgbToHsl(r, g, b);
    if (light < 0.1 || light > 0.93 || sat < 0.12) continue;
    const vivid = sat * (1 - Math.abs(2 * light - 1));
    add(bins[Math.floor(hue / (360 / HUE_BINS)) % HUE_BINS], r, g, b, vivid);
  }
  // Los tonos vecinos suman la mitad, para no partir un mismo color en dos grupos
  const weight = (i) => bins[(i + HUE_BINS) % HUE_BINS][3];
  const score = (i) => weight(i) + (weight(i - 1) + weight(i + 1)) / 2;
  const best = bins.map((_, i) => i).reduce((a, b) => (score(b) > score(a) ? b : a));
  // Portadas en blanco y negro: su gris promedio
  const colorful = bins[best][3] > (pixels.length / 4) * 0.012;
  const [r, g, b, total] = colorful ? bins[best] : all;
  return [r, g, b].map((v) => Math.round(v / (total || 1)));
}

/** Toma de la portada los colores de ambiente y de la paleta "Camaleón". */
export async function updateAmbientFromCover(url) {
  if (url === wantedUrl) return;
  wantedUrl = url;
  if (url && !colorCache.has(url)) {
    try {
      colorCache.set(url, dominantColor(await coverPixels(url, 48)));
    } catch {
      // Sin portada legible quedan los colores de siempre
    }
  }
  // Mientras se leía la imagen pudo empezar otra canción
  if (url !== wantedUrl) return;
  applyAmbient(colorCache.get(url) || DEFAULT_RGB);
}

function rgbToHsl(r, g, b) {
  r /= 255;
  g /= 255;
  b /= 255;
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const l = (max + min) / 2;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === r) h = (g - b) / d + (g < b ? 6 : 0);
  else if (max === g) h = (b - r) / d + 2;
  else h = (r - g) / d + 4;
  return [h * 60, s, l];
}

function hslToRgb(h, s, l) {
  h = ((h % 360) + 360) % 360;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  let r = 0, g = 0, b = 0;
  if (h < 60) [r, g, b] = [c, x, 0];
  else if (h < 120) [r, g, b] = [x, c, 0];
  else if (h < 180) [r, g, b] = [0, c, x];
  else if (h < 240) [r, g, b] = [0, x, c];
  else if (h < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  return [
    Math.round((r + m) * 255),
    Math.round((g + m) * 255),
    Math.round((b + m) * 255),
  ];
}

function applyAmbient([r, g, b]) {
  const root = document.documentElement.style;
  root.setProperty("--ambient-r", String(r));
  root.setProperty("--ambient-g", String(g));
  root.setProperty("--ambient-b", String(b));

  // Build harmonious high-contrast dynamic palette tokens for "Camaleón (Portada)"
  const [h, s, l] = rgbToHsl(r, g, b);
  const isMono = s < 0.08;
  const accS = isMono ? 0.1 : Math.min(0.9, Math.max(0.58, s * 1.15));
  const accL = isMono ? 0.76 : Math.min(0.66, Math.max(0.54, l));
  const [ar, ag, ab] = hslToRgb(h, accS, accL);
  const [hr, hg, hb] = hslToRgb(h, accS, Math.min(0.78, accL + 0.08));
  const [sr, sg, sb] = hslToRgb(h + 28, accS, Math.min(0.76, accL + 0.08));
  const lum = (0.299 * ar + 0.587 * ag + 0.114 * ab) / 255;

  const bgS = isMono ? 4 : Math.round(Math.min(30, s * 46));
  const hRound = Math.round(h);
  root.setProperty("--dyn-accent", `rgb(${ar}, ${ag}, ${ab})`);
  root.setProperty("--dyn-accent-hover", `rgb(${hr}, ${hg}, ${hb})`);
  root.setProperty("--dyn-accent-dim", `rgba(${ar}, ${ag}, ${ab}, 0.17)`);
  root.setProperty("--dyn-on-accent", lum > 0.46 ? "#07090b" : "#ffffff");
  root.setProperty("--dyn-bg-root", `hsl(${hRound}, ${bgS}%, 4%)`);
  root.setProperty("--dyn-bg-panel", `hsl(${hRound}, ${bgS}%, 8.5%)`);
  root.setProperty("--dyn-bg-elevated", `hsl(${hRound}, ${bgS}%, 12.5%)`);
  root.setProperty(
    "--dyn-brand-grad",
    `linear-gradient(135deg, rgb(${ar}, ${ag}, ${ab}) 0%, rgb(${sr}, ${sg}, ${sb}) 100%)`
  );
  root.setProperty("--dyn-arc-end", `rgb(${sr}, ${sg}, ${sb})`);
}

