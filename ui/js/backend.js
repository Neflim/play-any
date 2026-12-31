// Puente con la parte nativa (Rust), que se usa igual desde todas las ventanas.
const tauri = window.__TAURI__;

export async function invoke(cmd, args = {}) {
  if (!tauri?.core) throw new Error("Tauri runtime no disponible");
  return tauri.core.invoke(cmd, args);
}

export async function listen(event, handler) {
  return tauri?.event?.listen(event, handler);
}
