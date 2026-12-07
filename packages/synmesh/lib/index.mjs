// Zero-dependency universal JS/TS wrapper for SynMesh WASM (Node.js, Browsers, Cloudflare Workers, Deno)
// License: Apache-2.0

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export class SynMeshEngine {
  constructor(instance) {
    this.exports = instance.exports;
  }

  _writeStr(str) {
    const bytes = encoder.encode(str);
    if (bytes.length === 0) return [0, 0];
    const ptr = this.exports.synmesh_alloc(bytes.length);
    new Uint8Array(this.exports.memory.buffer, ptr, bytes.length).set(bytes);
    return [ptr, bytes.length];
  }

  _free(ptr, len) {
    if (ptr && len) this.exports.synmesh_dealloc(ptr, len);
  }

  _readOutBytes() {
    const ptr = this.exports.synmesh_last_ptr();
    const len = this.exports.synmesh_last_len();
    return new Uint8Array(this.exports.memory.buffer.slice(ptr, ptr + len));
  }

  _readErr() {
    const ptr = this.exports.synmesh_last_err_ptr();
    const len = this.exports.synmesh_last_err_len();
    return decoder.decode(new Uint8Array(this.exports.memory.buffer, ptr, len));
  }

  eval(code, { params = null, strict = true } = {}) {
    const [sp, sl] = this._writeStr(code);
    const pStr = params && Object.keys(params).length ? JSON.stringify(params) : '';
    const [pp, pl] = this._writeStr(pStr);
    const t0 = performance.now();
    const ok = this.exports.synmesh_eval(sp, sl, pp, pl, strict ? 1 : 0);
    const elapsedMs = performance.now() - t0;
    this._free(sp, sl);
    this._free(pp, pl);
    if (!ok) throw new Error(this._readErr());
    const meta = JSON.parse(decoder.decode(this._readOutBytes()));
    meta.elapsedMs = elapsedMs;
    return meta;
  }

  exportBytes(format, size = 400) {
    const [fp, fl] = this._writeStr(format);
    const ok = this.exports.synmesh_export(fp, fl, size);
    this._free(fp, fl);
    if (!ok) throw new Error(this._readErr());
    return this._readOutBytes();
  }

  lint() {
    const ok = this.exports.synmesh_lint();
    if (!ok) throw new Error(this._readErr());
    return JSON.parse(decoder.decode(this._readOutBytes()));
  }

  spec(gbnf = false) {
    this.exports.synmesh_spec(gbnf ? 1 : 0);
    return decoder.decode(this._readOutBytes());
  }

  bench() {
    const t0 = performance.now();
    const ok = this.exports.synmesh_bench();
    const totalMs = performance.now() - t0;
    if (!ok) throw new Error(this._readErr());
    const data = JSON.parse(decoder.decode(this._readOutBytes()));
    data.totalMs = totalMs;
    return data;
  }
}

let cachedEngine = null;

/**
 * Load SynMesh WASM engine.
 * - In Node.js: omit `source` to auto-load bundled `wasm/synmesh.wasm`.
 * - In Browsers/Edge: pass a URL string, Response, ArrayBuffer, Uint8Array, or WebAssembly.Module.
 */
export async function loadSynMesh(source = null) {
  if (!source && cachedEngine) return cachedEngine;

  let wasmModuleOrBytes;
  if (!source) {
    // Node.js auto-load bundled wasm/synmesh.wasm
    const { readFile } = await import('node:fs/promises');
    const wasmUrl = new URL('../wasm/synmesh.wasm', import.meta.url);
    wasmModuleOrBytes = await readFile(wasmUrl);
  } else if (source instanceof WebAssembly.Module) {
    const instance = await WebAssembly.instantiate(source, {});
    return new SynMeshEngine(instance);
  } else if (typeof source === 'string' || source instanceof URL) {
    const resp = await fetch(source);
    if (!resp.ok) throw new Error(`Failed to fetch ${source}: ${resp.status}`);
    wasmModuleOrBytes = await resp.arrayBuffer();
  } else if (typeof Response !== 'undefined' && source instanceof Response) {
    wasmModuleOrBytes = await source.arrayBuffer();
  } else {
    wasmModuleOrBytes = source;
  }

  const { instance } = await WebAssembly.instantiate(wasmModuleOrBytes, {});
  const eng = new SynMeshEngine(instance);
  if (!source) cachedEngine = eng;
  return eng;
}

export async function evalPipe(code, opts = {}) {
  const eng = await loadSynMesh(opts.wasm || null);
  return eng.eval(code, opts);
}

export async function exportMesh(code, format = 'glb', opts = {}) {
  const eng = await loadSynMesh(opts.wasm || null);
  eng.eval(code, opts);
  return eng.exportBytes(format, opts.size || 400);
}

export async function renderPng(code, size = 400, opts = {}) {
  const eng = await loadSynMesh(opts.wasm || null);
  eng.eval(code, opts);
  return eng.exportBytes('png', size);
}
