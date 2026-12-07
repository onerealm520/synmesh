// Minimal zero-dependency JS wrapper around pure-Rust `synmesh.wasm` (Apache-2.0)

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export class SynMeshWasm {
  constructor(instance, wasmBytesLen) {
    this.exports = instance.exports;
    this.wasmBytesLen = wasmBytesLen;
  }

  static async load(url = './synmesh.wasm') {
    const resp = await fetch(url);
    if (!resp.ok) throw new Error(`Failed to fetch ${url}: ${resp.status}`);
    const bytes = await resp.arrayBuffer();
    const { instance } = await WebAssembly.instantiate(bytes, {});
    return new SynMeshWasm(instance, bytes.byteLength);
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

  eval(code, params = null, strict = true) {
    const [sp, sl] = this._writeStr(code);
    const pStr = params && Object.keys(params).length ? JSON.stringify(params) : '';
    const [pp, pl] = this._writeStr(pStr);
    const t0 = performance.now();
    const ok = this.exports.synmesh_eval(sp, sl, pp, pl, strict ? 1 : 0);
    const elapsedMs = performance.now() - t0;
    this._free(sp, sl);
    this._free(pp, pl);
    if (!ok) {
      throw new Error(this._readErr());
    }
    const meta = JSON.parse(decoder.decode(this._readOutBytes()));
    meta.elapsedMs = elapsedMs;
    return meta;
  }

  exportBytes(format, size = 360) {
    const [fp, fl] = this._writeStr(format);
    const t0 = performance.now();
    const ok = this.exports.synmesh_export(fp, fl, size);
    const elapsedMs = performance.now() - t0;
    this._free(fp, fl);
    if (!ok) {
      throw new Error(this._readErr());
    }
    return { bytes: this._readOutBytes(), elapsedMs };
  }

  bench() {
    const t0 = performance.now();
    const ok = this.exports.synmesh_bench();
    const elapsedMs = performance.now() - t0;
    if (!ok) throw new Error(this._readErr());
    const data = JSON.parse(decoder.decode(this._readOutBytes()));
    data.totalMs = elapsedMs;
    return data;
  }
}
