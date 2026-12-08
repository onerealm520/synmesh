// Universal Node.js / Bun / Deno / Edge wrapper for SynMesh WASM (Apache-2.0)
import {
  SynMeshEngine,
  SynMeshSession,
  loadSynMesh as loadEdge,
} from './edge.mjs';

export { SynMeshEngine, SynMeshSession };

let cachedEngine = null;

/**
 * Load SynMesh WASM engine.
 * - In Node.js/Bun/Deno: omit `source` to auto-load bundled `wasm/synmesh.wasm`.
 * - In Browsers/Edge: pass a URL string, Response, ArrayBuffer, Uint8Array, or WebAssembly.Module.
 */
export async function loadSynMesh(source = null) {
  if (!source && cachedEngine) return cachedEngine;
  if (!source) {
    const fsMod = 'node:' + 'fs/promises';
    const { readFile } = await import(fsMod);
    const wasmUrl = new URL('../wasm/synmesh.wasm', import.meta.url);
    const bytes = await readFile(wasmUrl);
    const eng = await loadEdge(bytes);
    cachedEngine = eng;
    return eng;
  }
  return loadEdge(source);
}

export async function createSession(source = null) {
  const eng = await loadSynMesh(source);
  return eng.createSession();
}

export async function evalPipe(code, opts = {}) {
  const eng = await loadSynMesh(opts.wasm || null);
  return eng.eval(code, opts);
}

export async function exportMesh(code, format = 'glb', opts = {}) {
  const eng = await loadSynMesh(opts.wasm || null);
  eng.eval(code, opts);
  return eng.exportBytes(format, opts.size || 400, opts.view || 'quad');
}

export async function renderPng(code, size = 400, opts = {}) {
  const eng = await loadSynMesh(opts.wasm || null);
  eng.eval(code, opts);
  return eng.exportBytes('png', size, opts.view || 'quad');
}
