#!/usr/bin/env node
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, extname } from 'node:path';
import { loadSynMesh } from '../lib/index.mjs';

const args = process.argv.slice(2);
const cmd = args[0];

if (!cmd || cmd === '-h' || cmd === '--help' || cmd === 'help') {
  console.log(`synmesh 0.1.5 — Zero-Install WASM CLI (Apache-2.0, pure Rust)

USAGE:
  synmesh eval [--strict] [--params '<json>'] [--out file.glb|3mf|stl|obj] [--render out.png] [--draw out.svg] <file|->
  synmesh render --out preview.png [--size 400] <file|->
  synmesh draw --out blueprint.svg <file|->
  synmesh lint [--json] <file|->
  synmesh params <file|->
  synmesh spec [--gbnf]
  synmesh bench
  synmesh mcp`);
  process.exit(0);
}

if (cmd === 'mcp') {
  await import('./synmesh-mcp.mjs');
} else {
  const engine = await loadSynMesh();
  const rest = args.slice(1);

  const readSrc = (p) => (p === '-' ? readFileSync(0, 'utf8') : readFileSync(p, 'utf8'));
  const writeOut = (p, bytes) => {
    const dir = dirname(p);
    if (dir && dir !== '.') mkdirSync(dir, { recursive: true });
    writeFileSync(p, bytes);
  };

  if (cmd === 'spec') {
    process.stdout.write(engine.spec(rest.includes('--gbnf')));
  } else if (cmd === 'bench') {
    const b = engine.bench();
    console.log(`=== SynMesh WASM Live Benchmark (Node.js) ===`);
    console.log(`800-Box Coplanar Fuzz: ${b.fuzz.passed}/${b.fuzz.total_cases} PASS (non-manifold=${b.fuzz.non_manifold_failures}, drift=${b.fuzz.volume_drift_failures}, max_err=${b.fuzz.max_rel_vol_error.toExponential(2)})`);
    console.log(`400-Hole Plate CSG:    WT=${b.plate.watertight}, genus=${b.plate.genus}, tris=${b.plate.triangles}`);
    console.log(`Total WASM time:       ${b.totalMs.toFixed(1)} ms`);
  } else if (cmd === 'params') {
    const file = rest[0];
    if (!file) throw new Error('params requires <file|->');
    const res = engine.eval(readSrc(file), { strict: false });
    console.log(JSON.stringify(res.schema, null, 2));
  } else if (cmd === 'lint') {
    const asJson = rest.includes('--json');
    const file = rest.find((a) => !a.startsWith('-') || a === '-');
    if (!file) throw new Error('lint requires <file|->');
    engine.eval(readSrc(file), { strict: false });
    const l = engine.lint();
    console.log(asJson ? JSON.stringify(l.lint, null, 2) : l.summary);
  } else if (cmd === 'eval' || cmd === 'render' || cmd === 'draw') {
    let strict = false;
    let params = null;
    let size = 400;
    const outs = [];
    let renderPath = null;
    let drawPath = null;
    let file = null;
    for (let i = 0; i < rest.length; i++) {
      const a = rest[i];
      if (a === '--strict') strict = true;
      else if (a === '--params') params = JSON.parse(rest[++i]);
      else if (a === '--size') size = parseInt(rest[++i], 10);
      else if (a === '--out' || a === '-o') outs.push(rest[++i]);
      else if (a === '--render') renderPath = rest[++i];
      else if (a === '--draw') drawPath = rest[++i];
      else if (!a.startsWith('-') || a === '-') file = a;
    }
    if (!file) throw new Error(`${cmd} requires <file|->`);
    const res = engine.eval(readSrc(file), { params, strict });
    if (cmd === 'render') renderPath = outs[0] || 'preview.png';
    if (cmd === 'draw') drawPath = outs[0] || 'blueprint.svg';

    if (cmd === 'eval') {
      for (const o of outs) {
        const fmt = extname(o).replace('.', '').toLowerCase() || 'glb';
        const bytes = engine.exportBytes(fmt, size);
        writeOut(o, bytes);
        console.error(`wrote ${o} (${bytes.length} bytes)`);
      }
    }
    if (renderPath) {
      const png = engine.exportBytes('png', size);
      writeOut(renderPath, png);
      console.error(`rendered ${renderPath} (${png.length} bytes)`);
    }
    if (drawPath) {
      const svg = engine.exportBytes('svg');
      writeOut(drawPath, svg);
      console.error(`wrote ${drawPath} (${svg.length} bytes)`);
    }
    console.log(res.summary);
  } else {
    console.error(`unknown subcommand: ${cmd}`);
    process.exit(1);
  }
}
