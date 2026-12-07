# `synmesh` (Apache-2.0)

Zero-dependency WebAssembly edition of **SynMesh** — pure-Rust AI-agent-native headless 3D engine (`manifold-rust`, `~660 KB` gzipped WASM). Works in Node.js, Browsers, Cloudflare Workers, and Deno.

## Zero-Install CLI

```bash
npx -y synmesh bench
npx -y synmesh eval --strict --out part.glb --render preview.png model.sm
```

## Zero-Install MCP Server (Claude Code / Codex / Cursor / Antigravity)

```json
{
  "mcpServers": {
    "synmesh": {
      "command": "npx",
      "args": ["-y", "-p", "synmesh", "synmesh-mcp"]
    }
  }
}
```

## JavaScript / TypeScript API

```js
import { evalPipe, exportMesh, renderPng } from 'synmesh';

const meta = await evalPipe(`
  param w = 120 [40..300]
  part hood = box(w, 80, 60) | shell(3) | ground() | mat("clear_acrylic")
`, { params: { w: 180 }, strict: true });

const glb = await exportMesh(`part b = gear(20, module=2, h=8, bore=4)`, 'glb');
const png = await renderPng(`part b = gear(20, module=2, h=8, bore=4)`, 400);
```
