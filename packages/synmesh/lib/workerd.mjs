// Zero-boilerplate Cloudflare Workers (workerd) entrypoint for SynMesh WASM (Apache-2.0)
import wasmModule from '../wasm/synmesh.wasm';
import {
  SynMeshEngine,
  SynMeshSession,
  loadSynMesh as loadEdge,
} from './edge.mjs';

export { SynMeshEngine, SynMeshSession };

let cachedWorkerd = null;

export async function loadSynMesh(source = wasmModule) {
  if (source === wasmModule && cachedWorkerd) return cachedWorkerd;
  const eng = await loadEdge(source);
  if (source === wasmModule) cachedWorkerd = eng;
  return eng;
}

export async function createSession(source = wasmModule) {
  const eng = await loadSynMesh(source);
  return eng.createSession();
}

export async function evalPipe(code, opts = {}) {
  const eng = await loadSynMesh(opts.wasm || wasmModule);
  return eng.eval(code, opts);
}

export async function exportMesh(code, format = 'glb', opts = {}) {
  const eng = await loadSynMesh(opts.wasm || wasmModule);
  eng.eval(code, opts);
  return eng.exportBytes(format, opts.size || 400, opts.view || 'quad');
}

export async function renderPng(code, size = 400, opts = {}) {
  const eng = await loadSynMesh(opts.wasm || wasmModule);
  eng.eval(code, opts);
  return eng.exportBytes('png', size, opts.view || 'quad');
}
