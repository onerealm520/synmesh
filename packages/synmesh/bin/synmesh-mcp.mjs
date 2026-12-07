#!/usr/bin/env node
// Zero-install stdio JSON-RPC 2.0 MCP server backed by pure-Rust synmesh.wasm (Apache-2.0)
import { createInterface } from 'node:readline';
import { writeFileSync, mkdirSync } from 'node:fs';
import { dirname, extname } from 'node:path';
import { loadSynMesh } from '../lib/index.mjs';

const TOOLS = [
  {
    name: 'eval',
    description: 'Evaluate SynMesh-Pipe 3D script (or undo=true to revert). Keeps previous valid scene on error. Supports 1-turn out[], lint=true, preview=true.',
    inputSchema: {
      type: 'object',
      properties: {
        code: { type: 'string', description: 'SynMesh-Pipe DSL source' },
        params: { type: 'object' },
        strict: { type: 'boolean', default: true },
        lint: { type: 'boolean', default: false },
        preview: { type: 'boolean', default: false },
        undo: { type: 'boolean', default: false },
        out: { type: 'array', items: { type: 'string' } },
        size: { type: 'integer', default: 320 }
      }
    }
  },
  {
    name: 'inspect',
    description: 'Inspect active scene DFM, bbox, metrics, or contact-graph lint=true.',
    inputSchema: {
      type: 'object',
      properties: { lint: { type: 'boolean', default: false } }
    }
  },
  {
    name: 'params',
    description: 'Get JSON Schema and resolved values for all declared script params.',
    inputSchema: { type: 'object', properties: {} }
  },
  {
    name: 'export',
    description: 'Export active scene to .glb, .3mf, .stl, .obj, .svg, or .png.',
    inputSchema: {
      type: 'object',
      properties: {
        path: { type: 'string' },
        format: { type: 'string', enum: ['glb', '3mf', 'stl', 'obj', 'svg', 'png'] },
        size: { type: 'integer', default: 512 }
      },
      required: ['path']
    }
  }
];

const engine = await loadSynMesh();
const history = []; // stores { code, params, meta } for clean undo

function writeExport(pathStr, format, size) {
  const fmt = (format || extname(pathStr).replace('.', '') || 'glb').toLowerCase();
  const bytes = engine.exportBytes(fmt, size || 400);
  const dir = dirname(pathStr);
  if (dir && dir !== '.') mkdirSync(dir, { recursive: true });
  writeFileSync(pathStr, bytes);
  return `Exported ${fmt.toUpperCase()} (${bytes.length} bytes) -> ${pathStr}`;
}

function handleCall(name, args = {}) {
  if (name === 'eval') {
    if (args.undo) {
      if (history.length <= 1) throw new Error('undo: no previous scene in history');
      history.pop();
      const prev = history[history.length - 1];
      const meta = engine.eval(prev.code, { params: prev.params, strict: true });
      prev.meta = meta;
      return [{ type: 'text', text: `UNDO OK (depth=${history.length})\n${meta.summary}` }];
    }
    if (!args.code) throw new Error('eval: missing required string code');
    const meta = engine.eval(args.code, { params: args.params || null, strict: args.strict ?? true });
    let text = meta.summary;
    if (args.lint) text += '\n' + engine.lint().summary;
    if (Array.isArray(args.out)) {
      for (const p of args.out) text += '\n' + writeExport(p, null, args.size || 320);
    }
    const content = [{ type: 'text', text }];
    if (args.preview) {
      const png = engine.exportBytes('png', args.size || 320);
      content.push({ type: 'image', data: Buffer.from(png).toString('base64'), mimeType: 'image/png' });
    }
    history.push({ code: args.code, params: args.params || null, meta });
    if (history.length > 20) history.shift();
    return content;
  }
  if (name === 'inspect') {
    if (!history.length) throw new Error('inspect: no active scene (call eval first)');
    let text = history[history.length - 1].meta.summary;
    if (args.lint) text += '\n' + engine.lint().summary;
    return [{ type: 'text', text }];
  }
  if (name === 'params') {
    if (!history.length) throw new Error('params: no active scene (call eval first)');
    const cur = history[history.length - 1].meta;
    return [{ type: 'text', text: JSON.stringify({ schema: cur.schema, values: cur.values }, null, 2) }];
  }
  if (name === 'export') {
    if (!history.length) throw new Error('export: no active scene (call eval first)');
    if (!args.path) throw new Error('export: missing required path');
    return [{ type: 'text', text: writeExport(args.path, args.format, args.size || 512) }];
  }
  throw new Error(`unknown tool '${name}'`);
}

const rl = createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on('line', (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  let req;
  try { req = JSON.parse(trimmed); } catch (e) {
    process.stdout.write(JSON.stringify({ jsonrpc: '2.0', id: null, error: { code: -32700, message: String(e) } }) + '\n');
    return;
  }
  if (req.id === undefined || req.id === null) return;
  let resp;
  if (req.method === 'initialize') {
    resp = { jsonrpc: '2.0', id: req.id, result: { protocolVersion: '2024-11-05', capabilities: { tools: {} }, serverInfo: { name: 'synmesh', version: '0.1.0' } } };
  } else if (req.method === 'ping') {
    resp = { jsonrpc: '2.0', id: req.id, result: {} };
  } else if (req.method === 'tools/list') {
    resp = { jsonrpc: '2.0', id: req.id, result: { tools: TOOLS } };
  } else if (req.method === 'tools/call') {
    try {
      const content = handleCall(req.params?.name, req.params?.arguments);
      resp = { jsonrpc: '2.0', id: req.id, result: { content, isError: false } };
    } catch (err) {
      resp = { jsonrpc: '2.0', id: req.id, result: { content: [{ type: 'text', text: `ERROR: ${err.message}` }], isError: true } };
    }
  } else {
    resp = { jsonrpc: '2.0', id: req.id, error: { code: -32601, message: `Method not found: ${req.method}` } };
  }
  process.stdout.write(JSON.stringify(resp) + '\n');
});
