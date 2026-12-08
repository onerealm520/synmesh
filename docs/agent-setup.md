# SynMesh Agent Setup Runbook

> **Anti-Truncation Self-Check (For AI Agents):** Verify that the final line of this document equals `<!-- END SYNMESH AGENT SETUP -->` before taking any action. If missing, re-fetch the complete file before proceeding.

Use this runbook to configure **SynMesh (`v0.1.5`, Apache-2.0)** for **Claude Code**, **Cursor**, **Codex**, or **Antigravity**.

## Strict Safety & Engineering Rules

1. **Always show the exact JSON diff and ask the user for confirmation** before editing any global or workspace configuration file (`~/.gemini/config/mcp_config.json`, `.mcp.json`, `~/.claude.json`, `.cursor/mcp.json`, etc.).
2. **Never bypass `--strict`** or disable watertight manifold checks (`strict: true`) to hide invalid geometry or failing `assert` spatial contracts.
3. **Prefer zero-install WASM (`npx -y synmesh mcp`)** unless the user explicitly asks to compile or install the native Rust binary (`cargo install synmesh`).

---

## Step 1: Compact 4-Question Onboarding Prompt

Ask the user these 4 short questions in a single prompt before configuring:

1. Which AI client(s) should SynMesh be connected to? (`Antigravity` / `Claude Code` / `Cursor` / `Codex`)
2. Scope: **Global** config or **Current Workspace** only?
3. Runtime mode: **Zero-install WASM via `npx -y synmesh mcp`** (Recommended, 689 KB gzipped, Node >= 18) or **Native Rust binary** (`cargo install synmesh`, `2.7 MB`)?
4. Do you also want the **SynMesh Agent Skill** (`SKILL.md`) installed into your agent skills folder?

---

## Step 2: Apply Approved MCP Config

### Option A — Zero-Install WASM (`npx -y synmesh mcp`, Recommended)

```json
{
  "mcpServers": {
    "synmesh": {
      "command": "npx",
      "args": ["-y", "synmesh", "mcp"]
    }
  }
}
```

### Option B — Native Rust Binary (`cargo install synmesh`)

```json
{
  "mcpServers": {
    "synmesh": {
      "command": "synmesh",
      "args": ["mcp"]
    }
  }
}
```

Optional JSONL tool telemetry log: add `"--log", "/tmp/synmesh-mcp.jsonl"` to `args` or set `SYNMESH_MCP_LOG`.

---

## Step 3: Live JSON-RPC Probe (`tools/list`)

Run this command to confirm the server boots cleanly and exposes the 4 tools (`eval`, `inspect`, `params`, `export`, ~530 tokens total with embedded DSL quick-reference):

```bash
printf '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"probe","version":"1.0"}}}\n{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}\n' | npx -y synmesh mcp
```

Expected response contains `"serverInfo":{"name":"synmesh","version":"0.1.5"}` and 4 tools (`eval`, `inspect`, `params`, `export`).

---

## Step 4: End-to-End `/tmp` Smoke Test (with `assert` Spatial Contract)

Verify watertight evaluation, `assert` spatial contract enforcement, 4-view PNG rendering, and GLB export in `/tmp`:

```bash
mkdir -p /tmp/synmesh-smoke
cat <<'EOF' > /tmp/synmesh-smoke/bracket.sm
param width = 60 [30..120 step 5] "Bracket Width" "mm"
part base = rounded_box(width, 40, 8, r=3, segs=20) | ground() | mat("matte_black")
part boss = cyl(10, 14, segs=24) | on(base) | mat("brushed_steel")
part lid = box(width - 10, 30, 4) | move(0, 0, 24) | mat("clear_acrylic")
assert grounded(base) "base must sit on build plate"
assert watertight(boss)
assert clearance(base, lid) >= 10.0 "insufficient vertical gap"
EOF

npx -y synmesh eval --strict \
  --out /tmp/synmesh-smoke/bracket.glb \
  --render /tmp/synmesh-smoke/bracket_4view.png \
  /tmp/synmesh-smoke/bracket.sm
```

Check that:
- Command exits `0`, prints `OK=true`, and writes `/tmp/synmesh-smoke/bracket.glb` and `/tmp/synmesh-smoke/bracket_4view.png`.
- Clean up `/tmp/synmesh-smoke` when done if desired.

<!-- END SYNMESH AGENT SETUP -->
