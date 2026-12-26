// What the Android back button closes first. Each open layer (a dialog, a sheet, the phone's filter panel) registers
// how to close it. The shell calls window.__atlasBack(): it closes the newest layer and returns true, or returns false
// when nothing is open, so the shell goes back in history or leaves the app.

interface Layer {
  close: () => void;
}

const layers: Layer[] = [];

/** Adds a layer on top. The returned function removes it, and is safe to call after the layer has already closed. */
export function registerBack(close: () => void): () => void {
  const layer: Layer = { close };
  layers.push(layer);
  return () => {
    const at = layers.indexOf(layer);
    if (at !== -1) layers.splice(at, 1);
  };
}

/** Closes the newest open layer. True when there was one. */
export function handleBack(): boolean {
  const top = layers.pop();
  if (!top) return false;
  top.close();
  return true;
}

if (typeof window !== 'undefined') {
  window.__atlasBack = handleBack;
}
