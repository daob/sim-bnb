// Browser side of src/persist.rs (SAV-1): IndexedDB slots, file export and import.
// wasm-bindgen bundles this file with game.js. Every async function rejects with a string.

const DB = "simbnb";
const STORE = "saves";

function open() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB, 1);
    req.onupgradeneeded = () => req.result.createObjectStore(STORE);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}

async function withStore(mode, f) {
  const db = await open();
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction(STORE, mode);
      const req = f(tx.objectStore(STORE));
      tx.oncomplete = () => resolve(req.result);
      tx.onerror = tx.onabort = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}

const text = (e) => String(e && e.message ? e.message : e);

// `bytes` is a view into wasm memory: copy it before the first await.
export async function idb_put(key, bytes) {
  const copy = bytes.slice();
  try {
    await withStore("readwrite", (s) => s.put(copy, key));
    navigator.storage?.persist?.();
    return null;
  } catch (e) {
    throw text(e);
  }
}

export async function idb_get(key) {
  try {
    const v = await withStore("readonly", (s) => s.get(key));
    return v ? new Uint8Array(v) : null;
  } catch (e) {
    throw text(e);
  }
}

export function download(name, bytes) {
  const url = URL.createObjectURL(new Blob([bytes.slice()], { type: "application/octet-stream" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 10000);
}

// Resolves with the chosen file's bytes, or null when the dialog is cancelled.
export function pick_file() {
  return new Promise((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = ".simbnb,.json";
    input.oncancel = () => resolve(null);
    input.onchange = () => {
      const f = input.files && input.files[0];
      if (!f) return resolve(null);
      f.arrayBuffer().then((b) => resolve(new Uint8Array(b)), (e) => reject(text(e)));
    };
    input.click();
  });
}
