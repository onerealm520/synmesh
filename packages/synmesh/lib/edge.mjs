// Pure Web-Standards (Zero node:* imports) universal wrapper for SynMesh WASM
// Works in Cloudflare Workers, Vercel Edge, Deno, Bun, Browsers, and Node.js
// License: Apache-2.0

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export class SynMeshSession {
  constructor(engine, sid) {
    this.engine = engine;
    this.sid = sid;
    this.disposed = false;
  }

  _ensureActive() {
    if (this.disposed) {
      throw new Error('SynMeshSession has been disposed');
    }
  }

  eval(code, { params = null, strict = true } = {}) {
    this._ensureActive();
    const pStr = params && Object.keys(params).length ? JSON.stringify(params) : '';
    const t0 = performance.now();
    const ok = this.engine._withRecovery(() => {
      const [sp, sl] = this.engine._writeStr(code);
      const [pp, pl] = this.engine._writeStr(pStr);
      try {
        return this.engine.exports.synmesh_eval_session(this.sid, sp, sl, pp, pl, strict ? 1 : 0);
      } finally {
        this.engine._free(sp, sl);
        this.engine._free(pp, pl);
      }
    });
    const elapsedMs = performance.now() - t0;
    if (!ok) throw new Error(this.engine._readErr());
    const meta = JSON.parse(decoder.decode(this.engine._readOutBytes()));
    meta.elapsedMs = elapsedMs;
    return meta;
  }

  exportBytes(format, size = 400, view = 'quad') {
    this._ensureActive();
    const ok = this.engine._withRecovery(() => {
      const [fp, fl] = this.engine._writeStr(format);
      const [vp, vl] = this.engine._writeStr(view || 'quad');
      try {
        return this.engine.exports.synmesh_export_session(this.sid, fp, fl, vp, vl, size);
      } finally {
        this.engine._free(fp, fl);
        this.engine._free(vp, vl);
      }
    });
    if (!ok) throw new Error(this.engine._readErr());
    return this.engine._readOutBytes();
  }

  lint() {
    this._ensureActive();
    const ok = this.engine._withRecovery(() => this.engine.exports.synmesh_lint_session(this.sid));
    if (!ok) throw new Error(this.engine._readErr());
    return JSON.parse(decoder.decode(this.engine._readOutBytes()));
  }

  tx(op, name = '') {
    this._ensureActive();
    const ok = this.engine._withRecovery(() => {
      const [opPtr, opLen] = this.engine._writeStr(op);
      const [namePtr, nameLen] = this.engine._writeStr(name || '');
      try {
        return this.engine.exports.synmesh_tx_session(this.sid, opPtr, opLen, namePtr, nameLen);
      } finally {
        this.engine._free(opPtr, opLen);
        this.engine._free(namePtr, nameLen);
      }
    });
    if (!ok) throw new Error(this.engine._readErr());
    return JSON.parse(decoder.decode(this.engine._readOutBytes()));
  }

  inspectPart(part = '', { sectionZ = null, clearanceWith = '' } = {}) {
    this._ensureActive();
    const hasSection = typeof sectionZ === 'number' && Number.isFinite(sectionZ);
    const ok = this.engine._withRecovery(() => {
      const [pp, pl] = this.engine._writeStr(part || '');
      const [op, ol] = this.engine._writeStr(clearanceWith || '');
      try {
        return this.engine.exports.synmesh_inspect_part_session(
          this.sid,
          pp,
          pl,
          hasSection ? sectionZ : 0.0,
          hasSection ? 1 : 0,
          op,
          ol,
        );
      } finally {
        this.engine._free(pp, pl);
        this.engine._free(op, ol);
      }
    });
    if (!ok) throw new Error(this.engine._readErr());
    return decoder.decode(this.engine._readOutBytes());
  }

  dispose() {
    if (this.disposed) return false;
    this.disposed = true;
    try {
      return this.engine.exports.synmesh_session_free(this.sid) !== 0;
    } catch {
      return false;
    }
  }
}

export class SynMeshEngine {
  constructor(instance, moduleRef = null) {
    this.exports = instance.exports;
    this.moduleRef = moduleRef;
  }

  _reinstantiate() {
    if (!this.moduleRef) return false;
    const fresh = new WebAssembly.Instance(this.moduleRef, {});
    this.exports = fresh.exports;
    return true;
  }

  _withRecovery(fn) {
    try {
      return fn();
    } catch (err) {
      if (err instanceof WebAssembly.RuntimeError && this._reinstantiate()) {
        throw new Error(`WASM trap recovered cleanly (engine reset): ${err.message}`);
      }
      throw err;
    }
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

  createSession() {
    const sid = this._withRecovery(() => this.exports.synmesh_session_new());
    return new SynMeshSession(this, sid);
  }

  eval(code, { params = null, strict = true } = {}) {
    const pStr = params && Object.keys(params).length ? JSON.stringify(params) : '';
    const t0 = performance.now();
    const ok = this._withRecovery(() => {
      const [sp, sl] = this._writeStr(code);
      const [pp, pl] = this._writeStr(pStr);
      try {
        return this.exports.synmesh_eval(sp, sl, pp, pl, strict ? 1 : 0);
      } finally {
        this._free(sp, sl);
        this._free(pp, pl);
      }
    });
    const elapsedMs = performance.now() - t0;
    if (!ok) throw new Error(this._readErr());
    const meta = JSON.parse(decoder.decode(this._readOutBytes()));
    meta.elapsedMs = elapsedMs;
    return meta;
  }

  exportBytes(format, size = 400, view = 'quad') {
    const ok = this._withRecovery(() => {
      const [fp, fl] = this._writeStr(format);
      const [vp, vl] = this._writeStr(view || 'quad');
      try {
        return this.exports.synmesh_export_session(0, fp, fl, vp, vl, size);
      } finally {
        this._free(fp, fl);
        this._free(vp, vl);
      }
    });
    if (!ok) throw new Error(this._readErr());
    return this._readOutBytes();
  }

  lint() {
    const ok = this._withRecovery(() => this.exports.synmesh_lint());
    if (!ok) throw new Error(this._readErr());
    return JSON.parse(decoder.decode(this._readOutBytes()));
  }

  spec(gbnf = false) {
    this._withRecovery(() => this.exports.synmesh_spec(gbnf ? 1 : 0));
    return decoder.decode(this._readOutBytes());
  }

  bench() {
    const t0 = performance.now();
    const ok = this._withRecovery(() => this.exports.synmesh_bench());
    const totalMs = performance.now() - t0;
    if (!ok) throw new Error(this._readErr());
    const data = JSON.parse(decoder.decode(this._readOutBytes()));
    data.totalMs = totalMs;
    return data;
  }
}

/**
 * Load SynMesh WASM engine in pure Web-Standards runtimes (Browsers, Cloudflare Workers, Edge, Deno).
 * Accepts a URL string, URL, Response, ArrayBuffer, Uint8Array, or WebAssembly.Module.
 */
export async function loadSynMesh(source) {
  if (!source) {
    throw new Error(
      'loadSynMesh(source) in edge/browser environments requires a URL, Response, BufferSource, or WebAssembly.Module',
    );
  }
  if (source instanceof WebAssembly.Module) {
    const instance = await WebAssembly.instantiate(source, {});
    return new SynMeshEngine(instance, source);
  }

  let bytes;
  if (typeof source === 'string' || source instanceof URL) {
    const resp = await fetch(source);
    if (!resp.ok) throw new Error(`Failed to fetch ${source}: ${resp.status}`);
    if (typeof WebAssembly.instantiateStreaming === 'function') {
      try {
        const cloned = resp.clone();
        const { module, instance } = await WebAssembly.instantiateStreaming(cloned, {});
        return new SynMeshEngine(instance, module);
      } catch {
        // Fallback when server lacks application/wasm MIME type
      }
    }
    bytes = await resp.arrayBuffer();
  } else if (typeof Response !== 'undefined' && source instanceof Response) {
    if (typeof WebAssembly.instantiateStreaming === 'function') {
      try {
        const cloned = source.clone();
        const { module, instance } = await WebAssembly.instantiateStreaming(cloned, {});
        return new SynMeshEngine(instance, module);
      } catch {
        // Fallback below
      }
    }
    bytes = await source.arrayBuffer();
  } else {
    bytes = source;
  }

  const mod = await WebAssembly.compile(bytes);
  const instance = await WebAssembly.instantiate(mod, {});
  return new SynMeshEngine(instance, mod);
}

export async function createSession(source) {
  const eng = await loadSynMesh(source);
  return eng.createSession();
}

export async function evalPipe(code, opts = {}) {
  const eng = await loadSynMesh(opts.wasm);
  return eng.eval(code, opts);
}

export async function exportMesh(code, format = 'glb', opts = {}) {
  const eng = await loadSynMesh(opts.wasm);
  eng.eval(code, opts);
  return eng.exportBytes(format, opts.size || 400, opts.view || 'quad');
}

export async function renderPng(code, size = 400, opts = {}) {
  const eng = await loadSynMesh(opts.wasm);
  eng.eval(code, opts);
  return eng.exportBytes('png', size, opts.view || 'quad');
}
