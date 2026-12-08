#!/usr/bin/env node
// Zero-install stdio JSON-RPC 2.0 MCP server backed by pure-Rust synmesh.wasm (Apache-2.0)
import { createInterface } from 'node:readline';
import { writeFileSync, mkdirSync, appendFileSync } from 'node:fs';
import { dirname, extname } from 'node:path';
import { loadSynMesh } from '../lib/index.mjs';

export const TOOLS = [
  {
    name: 'eval',
    description:
      'Evaluate SynMesh-Pipe DSL (mm, Z-up, 1-turn out[]/preview=true/lint=true, or undo/checkpoint/rollback). Keeps prior valid scene on error. DSL: param k=v [lo..hi step s] | ["a","b"]; def f(x)=...; let tmp=...; part p=...; metric m=...; assert cond ["msg"]; [e for i in range(n)]. Primitives: box(x,y,z)|rounded_box|cyl(r,h)|cone(r1,r2,h)|sphere|torus|gear|thread|arc_tube|pipe|loft|extrude2d|revolve|text3d|hull. Ops (|): add|cut|intersect|shell(w,floor)|deform|bisect|move|rotate|scale|mirror|on|align|ground|pattern_grid|pattern_radial|mat(clear_acrylic|frosted_acrylic|neon_cyan|neon_pink|neon_amber|brushed_steel|matte_black|bambu_orange|oak_wood|gold|matte_white). Queries: clearance|grounded|watertight|intersects|vol_cm3.',
    inputSchema: {
      type: 'object',
      properties: {
        code: { type: 'string' },
        params: { type: 'object' },
        strict: { type: 'boolean', default: true },
        lint: { type: 'boolean', default: true },
        preview: { type: 'boolean', default: false },
        undo: { type: 'boolean', default: false },
        checkpoint: { type: 'string' },
        rollback: { type: 'string' },
        view: { type: 'string', default: 'quad' },
        out: { type: 'array', items: { type: 'string' } },
        size: { type: 'integer', default: 320 },
      },
    },
  },
  {
    name: 'inspect',
    description:
      'Inspect active scene or single part DFM, bbox, metrics, lint, section_z, or clearance_with.',
    inputSchema: {
      type: 'object',
      properties: {
        part: { type: 'string' },
        lint: { type: 'boolean', default: false },
        section_z: { type: 'number' },
        clearance_with: { type: 'string' },
      },
    },
  },
  {
    name: 'params',
    description: 'Get JSON Schema and resolved values for all declared params.',
    inputSchema: { type: 'object', properties: {} },
  },
  {
    name: 'export',
    description:
      'Export active scene to .glb, .3mf, .stl, .obj, .svg, .png, or turntable dir.',
    inputSchema: {
      type: 'object',
      properties: {
        path: { type: 'string' },
        paths: { type: 'array', items: { type: 'string' } },
        format: {
          type: 'string',
          enum: ['glb', '3mf', 'stl', 'obj', 'svg', 'png', 'turntable'],
        },
        view: { type: 'string', default: 'quad' },
        frames: { type: 'integer', default: 24 },
        size: { type: 'integer', default: 512 },
      },
    },
  },
];

let logPath = process.env.SYNMESH_MCP_LOG || '';
const cliArgs = process.argv.slice(2);
for (let i = 0; i < cliArgs.length; i++) {
  if (cliArgs[i] === '--log' && cliArgs[i + 1]) {
    logPath = cliArgs[i + 1];
    i++;
  }
}
if (logPath) {
  const dir = dirname(logPath);
  if (dir && dir !== '.') mkdirSync(dir, { recursive: true });
}

const engine = await loadSynMesh();
let session = engine.createSession();
let lastMeta = null;
let callSeq = 0;

function logCall(tool, rev, elapsedMs, ok, summaryLine) {
  if (!logPath) return;
  callSeq++;
  const entry = {
    seq: callSeq,
    ts_ms: Date.now(),
    tool,
    rev,
    elapsed_ms: Math.round(elapsedMs * 100) / 100,
    ok,
    summary: summaryLine,
  };
  try {
    appendFileSync(logPath, JSON.stringify(entry) + '\n');
  } catch {}
}

function writeExport(pathStr, format, size, view) {
  const fmt = (format || extname(pathStr).replace('.', '') || 'glb').toLowerCase();
  if (fmt === 'turntable') {
    throw new Error('turntable directory export requires native `synmesh`; use .png/.glb/.3mf/.stl/.obj/.svg in WASM MCP');
  }
  const bytes = session.exportBytes(fmt, size || 400, view || 'quad');
  const dir = dirname(pathStr);
  if (dir && dir !== '.') mkdirSync(dir, { recursive: true });
  writeFileSync(pathStr, bytes);
  return {
    fmt,
    bytes,
    msg:
      fmt === 'png'
        ? `Rendered ${view || 'quad'} PNG (${bytes.length} bytes) -> ${pathStr}`
        : `Exported ${fmt.toUpperCase()} (${bytes.length} bytes) -> ${pathStr}`,
  };
}

function handleCall(name, args = {}) {
  if (name === 'eval') {
    if (args.undo) {
      const tx = session.tx('undo', '');
      let text = `UNDO OK (rev=r${tx.revision} depth=${tx.depth})\n${tx.summary}`;
      if (tx.sync_status) text += '\n' + tx.sync_status;
      return [{ type: 'text', text }];
    }
    if (args.rollback) {
      const tx = session.tx('rollback', args.rollback);
      let text = `ROLLBACK OK '${args.rollback}' (rev=r${tx.revision})\n${tx.summary}`;
      if (tx.sync_status) text += '\n' + tx.sync_status;
      return [{ type: 'text', text }];
    }
    if (!args.code) {
      if (args.checkpoint) {
        const tx = session.tx('checkpoint', args.checkpoint);
        return [{ type: 'text', text: `CHECKPOINT OK '${args.checkpoint}' (rev=r${tx.revision})` }];
      }
      throw new Error("eval: missing required string 'code' (or pass undo=true / rollback)");
    }

    const view = args.view || 'quad';
    const size = args.size || 320;
    const doLint = args.lint ?? true;
    const meta = session.eval(args.code, {
      params: args.params || null,
      strict: args.strict ?? true,
    });
    lastMeta = meta;

    let text = meta.delta_summary || meta.summary;
    if (doLint && meta.lint_warn) {
      text += '\n' + meta.lint_warn;
    }

    if (args.checkpoint) {
      session.tx('checkpoint', args.checkpoint);
    }

    if (Array.isArray(args.out)) {
      for (const p of args.out) {
        const res = writeExport(p, null, size, view);
        text += '\n' + res.msg;
      }
    }

    const content = [];
    if (args.preview) {
      const png = session.exportBytes('png', size, view);
      content.push({ type: 'image', data: Buffer.from(png).toString('base64'), mimeType: 'image/png' });
    }

    if (meta.sync_status) {
      const fresh = session.inspectPart('', {});
      const syncLine = fresh.split('\n').find((l) => l.startsWith('sync:'));
      if (syncLine) text += '\n' + syncLine;
    }

    content.unshift({ type: 'text', text });
    return content;
  }

  if (name === 'inspect') {
    let text = session.inspectPart(args.part || '', {
      sectionZ: typeof args.section_z === 'number' ? args.section_z : null,
      clearanceWith: args.clearance_with || '',
    });
    if (args.lint) {
      const l = session.lint();
      const lines = text.split('\n');
      const syncIdx = lines.findIndex((x) => x.startsWith('sync:'));
      if (syncIdx >= 0) {
        const sync = lines.splice(syncIdx, 1)[0];
        text = lines.join('\n') + '\n' + l.summary + '\n' + sync;
      } else {
        text += '\n' + l.summary;
      }
    }
    return [{ type: 'text', text }];
  }

  if (name === 'params') {
    if (!lastMeta) throw new Error('params: no active scene (call eval first)');
    return [
      {
        type: 'text',
        text: JSON.stringify({ schema: lastMeta.schema, values: lastMeta.values }, null, 2),
      },
    ];
  }

  if (name === 'export') {
    const targets = [];
    if (Array.isArray(args.paths)) {
      for (const p of args.paths) if (typeof p === 'string') targets.push(p);
    }
    if (typeof args.path === 'string') targets.push(args.path);
    if (!targets.length) throw new Error("export: provide 'path' or 'paths'");

    const view = args.view || 'quad';
    const size = args.size || 512;
    const msgs = [];
    const pngBlocks = [];
    for (const pstr of targets) {
      const res = writeExport(pstr, args.format, size, view);
      msgs.push(res.msg);
      if (res.fmt === 'png') {
        pngBlocks.push({
          type: 'image',
          data: Buffer.from(res.bytes).toString('base64'),
          mimeType: 'image/png',
        });
      }
    }
    return [{ type: 'text', text: msgs.join('\n') }, ...pngBlocks];
  }

  throw new Error(`unknown tool '${name}'`);
}

const rl = createInterface({ input: process.stdin, crlfDelay: Infinity });
rl.on('line', (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  let req;
  try {
    req = JSON.parse(trimmed);
  } catch (e) {
    process.stdout.write(
      JSON.stringify({ jsonrpc: '2.0', id: null, error: { code: -32700, message: String(e) } }) + '\n',
    );
    return;
  }
  if (req.id === undefined || req.id === null) return;
  let resp;
  if (req.method === 'initialize') {
    resp = {
      jsonrpc: '2.0',
      id: req.id,
      result: {
        protocolVersion: '2024-11-05',
        capabilities: { tools: {} },
        serverInfo: { name: 'synmesh', version: '0.1.5' },
      },
    };
  } else if (req.method === 'ping') {
    resp = { jsonrpc: '2.0', id: req.id, result: {} };
  } else if (req.method === 'tools/list') {
    resp = { jsonrpc: '2.0', id: req.id, result: { tools: TOOLS } };
  } else if (req.method === 'tools/call') {
    const t0 = performance.now();
    const toolName = req.params?.name || '';
    try {
      const content = handleCall(toolName, req.params?.arguments);
      const elapsedMs = performance.now() - t0;
      const firstLine = String(content[0]?.text || '').split('\n')[0] || '';
      logCall(toolName, lastMeta?.revision || 0, elapsedMs, true, firstLine);
      resp = { jsonrpc: '2.0', id: req.id, result: { content, isError: false } };
    } catch (err) {
      const elapsedMs = performance.now() - t0;
      if (String(err.message || '').includes('WASM trap recovered')) {
        session = engine.createSession();
        lastMeta = null;
      }
      logCall(toolName, lastMeta?.revision || 0, elapsedMs, false, String(err.message).split('\n')[0]);
      resp = {
        jsonrpc: '2.0',
        id: req.id,
        result: { content: [{ type: 'text', text: `ERROR: ${err.message}` }], isError: true },
      };
    }
  } else {
    resp = {
      jsonrpc: '2.0',
      id: req.id,
      error: { code: -32601, message: `Method not found: ${req.method}` },
    };
  }
  process.stdout.write(JSON.stringify(resp) + '\n');
});
