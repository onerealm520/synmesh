#!/usr/bin/env python3
"""Generate high-impact 2-column comparison + 6-card studio showcase hero (assets/hero.svg)."""
import base64
import os
import shutil

os.makedirs("assets", exist_ok=True)

CARDS = [
    ("out/02_acrylic_display_case_4view.png", "assets/case_4view.png", "GLASS + LED CASE", "KHR_transmission + Bloom · 1.6ms"),
    ("out/03_cyberpunk_neon_sign_4view.png", "assets/neon_4view.png", "CYBERPUNK NEON", "HDR Emissive + 360° Turntable"),
    ("out/07_scifi_thruster_loft_pipe_4view.png", "assets/thruster_4view.png", "SCI-FI THRUSTER", "Loft + Contour Shell + 3D Pipe"),
    ("out/08_meshing_gears_4view.png", "assets/gears_4view.png", "MESHING GEARS", "gear() + def macro + [for i]"),
    ("out/09_titanium_bolt_thread_4view.png", "assets/bolt_4view.png", "TITANIUM BOLT", "Watertight Helical thread()"),
    ("out/10_ceramic_mug_arc_4view.png", "assets/mug_4view.png", "CERAMIC MUG", "Contour shell() + arc_tube()"),
]

def b64_png(path):
    with open(path, "rb") as f:
        return base64.b64encode(f.read()).decode("ascii")

card_svgs = []
for idx, (src, dst, title, subtitle) in enumerate(CARDS):
    shutil.copyfile(src, dst)
    col = idx % 3
    row = idx // 3
    x = 640 + col * 310
    y = 216 + row * 320
    w = 296
    h = 304
    data = b64_png(src)
    card_svgs.append(f"""
  <g>
    <rect x="{x}" y="{y}" width="{w}" height="{h}" rx="12" fill="#0d1526" stroke="#23324a" stroke-width="1.4"/>
    <clipPath id="clip_{idx}"><rect x="{x+8}" y="{y+8}" width="280" height="232" rx="8"/></clipPath>
    <image x="{x+8}" y="{y+8}" width="280" height="232" clip-path="url(#clip_{idx})" href="data:image/png;base64,{data}" preserveAspectRatio="xMidYMid slice"/>
    <circle cx="{x+18}" cy="{y+261}" r="3.5" fill="#34d399"/>
    <text x="{x+28}" y="{y+265}" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="13" font-weight="800" fill="#f1f5f9">{title}</text>
    <text x="{x+w-10}" y="{y+265}" text-anchor="end" font-family="ui-monospace, Menlo, monospace" font-size="10.5" font-weight="700" fill="#34d399">WT=OK</text>
    <text x="{x+14}" y="{y+287}" font-family="ui-monospace, Menlo, monospace" font-size="11" fill="#7dd3fc">{subtitle}</text>
  </g>""")

svg = f"""<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" viewBox="0 0 1600 900">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#050811"/>
      <stop offset="55%" stop-color="#0a1224"/>
      <stop offset="100%" stop-color="#070b18"/>
    </linearGradient>
    <linearGradient id="brand" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="#38bdf8"/>
      <stop offset="52%" stop-color="#818cf8"/>
      <stop offset="100%" stop-color="#f472b6"/>
    </linearGradient>
    <radialGradient id="glow1" cx="15%" cy="12%" r="40%">
      <stop offset="0%" stop-color="#38bdf8" stop-opacity="0.16"/>
      <stop offset="100%" stop-color="#38bdf8" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="glow2" cx="85%" cy="15%" r="38%">
      <stop offset="0%" stop-color="#a855f7" stop-opacity="0.14"/>
      <stop offset="100%" stop-color="#a855f7" stop-opacity="0"/>
    </radialGradient>
  </defs>

  <rect width="1600" height="900" rx="20" fill="url(#bg)"/>
  <rect width="1600" height="900" rx="20" fill="url(#glow1)"/>
  <rect width="1600" height="900" rx="20" fill="url(#glow2)"/>
  <rect x="1" y="1" width="1598" height="898" rx="19" fill="none" stroke="#1e293b" stroke-width="2"/>

  <!-- Top Header -->
  <rect x="40" y="34" width="54" height="54" rx="13" fill="url(#brand)"/>
  <text x="67" y="72" text-anchor="middle" font-family="Inter, -apple-system, sans-serif" font-size="32" font-weight="900" fill="#04101f">S</text>
  <text x="112" y="70" font-family="Inter, -apple-system, sans-serif" font-size="40" font-weight="900" letter-spacing="3" fill="#f8fafc">SYNMESH</text>
  <rect x="344" y="40" width="4" height="40" rx="2" fill="#34d399"/>
  <text x="364" y="56" font-family="ui-monospace, Menlo, monospace" font-size="16" font-weight="700" fill="#e2e8f0">APACHE-2.0 PURE-RUST HEADLESS 3D ENGINE FOR AI AGENTS &amp; WEB WASM</text>
  <text x="364" y="79" font-family="ui-monospace, Menlo, monospace" font-size="13" fill="#94a3b8">MANIFOLD-RUST CSG  ·  PBR GLASS &amp; LED  ·  MULTI-COLOR 3MF  ·  ZERO-GPU RENDERS  ·  LIVE BROWSER PLAYGROUND</text>

  <!-- Ribbon KPI Strip -->
  <g font-family="ui-monospace, Menlo, monospace" font-weight="800" font-size="14">
    <rect x="40" y="108" width="210" height="36" rx="7" fill="#10b981"/>
    <text x="145" y="131" text-anchor="middle" fill="#03150e">APACHE-2.0 · 0 GPL</text>

    <rect x="260" y="108" width="246" height="36" rx="7" fill="#38bdf8"/>
    <text x="383" y="131" text-anchor="middle" fill="#031321">800/800 FUZZ · 83ms</text>

    <rect x="516" y="108" width="254" height="36" rx="7" fill="#818cf8"/>
    <text x="643" y="131" text-anchor="middle" fill="#080c24">400 HOLES · 107ms</text>

    <rect x="780" y="108" width="240" height="36" rx="7" fill="#c084fc"/>
    <text x="900" y="131" text-anchor="middle" fill="#180726">~391 TOK MCP (4 TOOLS)</text>

    <rect x="1030" y="108" width="262" height="36" rx="7" fill="#fbbf24"/>
    <text x="1161" y="131" text-anchor="middle" fill="#1e1302">2.7MB NATIVE / 660KB WASM</text>

    <rect x="1302" y="108" width="258" height="36" rx="7" fill="#0f172a" stroke="#34d399" stroke-width="1.5"/>
    <text x="1431" y="131" text-anchor="middle" fill="#34d399">18/18 TESTS · WT=OK</text>
  </g>

  <!-- Left Column: Problem vs Solution -->
  <rect x="40" y="172" width="576" height="270" rx="14" fill="#120d16" stroke="#f43f5e" stroke-opacity="0.55" stroke-width="1.5"/>
  <text x="60" y="200" font-family="ui-monospace, Menlo, monospace" font-size="13" font-weight="800" fill="#fb7185">OLD STACKS // BLENDER BPY &amp; GPL-3.0 CUSTOM CSG</text>
  <g font-family="ui-monospace, Menlo, monospace" font-size="13.5" fill="#fda4af">
    <text x="60" y="236">✗  Blender: 953 MB install · ~15k–20k tok MCP · GPU/GUI heavy</text>
    <text x="60" y="270">✗  GPL-3.0 copyleft blocks commercial SaaS &amp; client-side WASM</text>
    <text x="60" y="304">✗  Naive CSG: 64/800 coplanar box failures &amp; 3–11s on 400 holes</text>
    <text x="60" y="338">✗  No first-class JSON Schema params or auto-slider playground</text>
    <text x="60" y="372">✗  Multi-turn agent round-trips without 1-turn fused out[]</text>
  </g>
  <rect x="60" y="394" width="536" height="32" rx="6" fill="#2a0f18" stroke="#f43f5e" stroke-opacity="0.35"/>
  <text x="74" y="415" font-family="ui-monospace, Menlo, monospace" font-size="12" fill="#fecdd3">Result: broken commercial licensing, coplanar crashes &amp; slow loops</text>

  <rect x="40" y="460" width="576" height="380" rx="14" fill="#091614" stroke="#10b981" stroke-opacity="0.65" stroke-width="1.5"/>
  <text x="60" y="490" font-family="ui-monospace, Menlo, monospace" font-size="13" font-weight="800" fill="#34d399">SYNMESH-PIPE // APACHE-2.0 · 1-TURN MCP · BROWSER WASM</text>
  <g font-family="ui-monospace, Menlo, monospace" font-size="13.5">
    <text x="60" y="528" fill="#64748b">01</text><text x="90" y="528" fill="#c084fc">param</text><text x="142" y="528" fill="#e2e8f0"> width = 220 [100..500 step 10] "Width"</text>
    <text x="60" y="558" fill="#64748b">02</text><text x="90" y="558" fill="#c084fc">def</text><text x="126" y="558" fill="#e2e8f0"> ring(n, r) = [(r*cos(360*i/n), r*sin(360*i/n), 0)</text>
    <text x="60" y="584" fill="#64748b">03</text><text x="116" y="584" fill="#7dd3fc">for i in range(n)]</text>
    <text x="60" y="618" fill="#64748b">04</text><text x="90" y="618" fill="#38bdf8">part</text><text x="134" y="618" fill="#e2e8f0"> wheel = gear(24, module=2.5, h=10, bore=5)</text>
    <text x="60" y="648" fill="#64748b">05</text><text x="108" y="648" fill="#34d399">| cut(cyl(3.5, 14), at=ring(6, 17))</text>
    <text x="60" y="678" fill="#64748b">06</text><text x="108" y="678" fill="#f472b6">| ground() | mat("gold")</text>
    <text x="60" y="712" fill="#64748b">07</text><text x="90" y="712" fill="#fbbf24">metric</text><text x="150" y="712" fill="#e2e8f0"> est_price = vol_cm3(wheel) * 0.12 + 8.0</text>
  </g>
  <rect x="60" y="744" width="536" height="76" rx="8" fill="#06221c" stroke="#10b981" stroke-opacity="0.4"/>
  <text x="76" y="770" font-family="ui-monospace, Menlo, monospace" font-size="12.5" font-weight="700" fill="#6ee7b7">✓ Zero C++ · Zero GPU · 34/34 permissive crates (0 GPL)</text>
  <text x="76" y="794" font-family="ui-monospace, Menlo, monospace" font-size="12.5" font-weight="700" fill="#7dd3fc">✓ 1-turn eval(out=[".glb",".3mf",".png"], lint=true)</text>
  <text x="76" y="814" font-family="ui-monospace, Menlo, monospace" font-size="11.5" fill="#94a3b8">   .GLB (PBR+Glass+LED+Tex) · .3MF · .STL · .OBJ · .SVG · Turntable</text>

  <!-- Right Column Frame + 6 Real Zero-GPU Studio Renders -->
  <rect x="628" y="172" width="932" height="668" rx="14" fill="#080e1c" stroke="#38bdf8" stroke-opacity="0.4" stroke-width="1.5"/>
  <text x="646" y="200" font-family="ui-monospace, Menlo, monospace" font-size="13" font-weight="800" fill="#38bdf8">PURE-RUST ZERO-GPU STUDIO RENDERS // 6 REAL SYNMESH MODELS</text>
  <text x="1542" y="200" text-anchor="end" font-family="ui-monospace, Menlo, monospace" font-size="12" font-weight="700" fill="#34d399">100% WATERTIGHT · MANIFOLD-RUST</text>
  {"".join(card_svgs)}

  <!-- Bottom Format Ribbon -->
  <g font-family="ui-monospace, Menlo, monospace" font-size="12.5" font-weight="700">
    <text x="40" y="874" fill="#34d399">CLI</text>
    <text x="82" y="874" fill="#334155">·</text>
    <text x="102" y="874" fill="#38bdf8">MCP (~391 TOK)</text>
    <text x="234" y="874" fill="#334155">·</text>
    <text x="254" y="874" fill="#c084fc">GBNF</text>
    <text x="306" y="874" fill="#334155">·</text>
    <text x="326" y="874" fill="#fbbf24">BROWSER WASM PLAYGROUND</text>
    <text x="536" y="874" fill="#334155">·</text>
    <text x="556" y="874" fill="#cbd5e1">IMPORT: .STL .OBJ .GLB   |   EXPORT: .GLB .3MF .STL .OBJ .SVG .PNG .MP4(FRAMES)</text>
  </g>
</svg>
"""

with open("assets/hero.svg", "w") as f:
    f.write(svg)
print("Generated 6-card comparison assets/hero.svg:", len(svg), "bytes")
