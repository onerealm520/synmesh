export interface EvalOptions {
  params?: Record<string, number | string | boolean>;
  strict?: boolean;
  size?: number;
  wasm?: string | URL | Response | ArrayBuffer | Uint8Array | WebAssembly.Module;
}

export interface EvalResult {
  report: Record<string, unknown>;
  summary: string;
  schema: Record<string, unknown>;
  values: Record<string, unknown>;
  elapsedMs: number;
}

export class SynMeshEngine {
  eval(code: string, opts?: EvalOptions): EvalResult;
  exportBytes(format: 'glb' | '3mf' | 'stl' | 'obj' | 'svg' | 'png', size?: number): Uint8Array;
  lint(): { lint: Record<string, unknown>; summary: string };
  spec(gbnf?: boolean): string;
  bench(): { fuzz: Record<string, unknown>; plate: Record<string, unknown>; totalMs: number };
}

export function loadSynMesh(source?: EvalOptions['wasm']): Promise<SynMeshEngine>;
export function evalPipe(code: string, opts?: EvalOptions): Promise<EvalResult>;
export function exportMesh(code: string, format?: 'glb' | '3mf' | 'stl' | 'obj' | 'svg', opts?: EvalOptions): Promise<Uint8Array>;
export function renderPng(code: string, size?: number, opts?: EvalOptions): Promise<Uint8Array>;
