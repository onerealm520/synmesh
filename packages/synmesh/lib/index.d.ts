export interface EvalOptions {
  params?: Record<string, number | string | boolean>;
  strict?: boolean;
  size?: number;
  view?: 'quad' | 'front' | 'back' | 'right' | 'left' | 'top' | 'iso';
  wasm?: string | URL | Response | ArrayBuffer | Uint8Array | WebAssembly.Module;
}

export interface EvalResult {
  report: Record<string, unknown>;
  summary: string;
  delta_summary: string;
  lint_warn: string | null;
  schema: Record<string, unknown>;
  values: Record<string, unknown>;
  revision: number;
  sync_status: string | null;
  elapsedMs: number;
}

export interface TxResult {
  ok: boolean;
  op: 'undo' | 'checkpoint' | 'rollback';
  name?: string;
  revision: number;
  depth: number;
  summary: string;
  sync_status: string | null;
}

export interface InspectPartOptions {
  sectionZ?: number | null;
  clearanceWith?: string;
}

export type ExportFormat = 'glb' | '3mf' | 'stl' | 'obj' | 'svg' | 'png';

export class SynMeshSession {
  readonly sid: number;
  readonly disposed: boolean;
  eval(code: string, opts?: EvalOptions): EvalResult;
  exportBytes(format: ExportFormat, size?: number, view?: string): Uint8Array;
  lint(): { lint: Record<string, unknown>; summary: string; warn_summary: string | null };
  tx(op: 'undo' | 'checkpoint' | 'rollback', name?: string): TxResult;
  inspectPart(part?: string, opts?: InspectPartOptions): string;
  dispose(): boolean;
}

export class SynMeshEngine {
  createSession(): SynMeshSession;
  eval(code: string, opts?: EvalOptions): EvalResult;
  exportBytes(format: ExportFormat, size?: number, view?: string): Uint8Array;
  lint(): { lint: Record<string, unknown>; summary: string; warn_summary: string | null };
  spec(gbnf?: boolean): string;
  bench(): { fuzz: Record<string, unknown>; plate: Record<string, unknown>; totalMs: number };
}

export function loadSynMesh(source?: EvalOptions['wasm']): Promise<SynMeshEngine>;
export function createSession(source?: EvalOptions['wasm']): Promise<SynMeshSession>;
export function evalPipe(code: string, opts?: EvalOptions): Promise<EvalResult>;
export function exportMesh(code: string, format?: ExportFormat, opts?: EvalOptions): Promise<Uint8Array>;
export function renderPng(code: string, size?: number, opts?: EvalOptions): Promise<Uint8Array>;
