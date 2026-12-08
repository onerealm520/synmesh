/// GBNF Constrained Decoding Grammar for local LLMs (llama.cpp / vLLM / Outlines).
/// Guarantees 100% syntactically valid SynMesh-Pipe scripts on every generation!
pub const GBNF_GRAMMAR: &str = r#"root ::= ws (stmt (nl stmt)*)? ws

stmt ::= param-stmt | def-stmt | let-stmt | part-stmt | metric-stmt | assert-stmt | assign-stmt | expr

def-stmt ::= "def" sp ident "(" ws (def-param (ws "," ws def-param)*)? ws ")" sp "=" sp expr
def-param ::= ident (sp "=" sp expr)?

param-stmt ::= "param" sp ident sp "=" sp expr (sp param-constraint)? (sp string)*
param-constraint ::= "[" ws number ".." number (sp "step" sp number)? ws "]"
                   | "[" ws string (ws "," ws string)* ws "]"

let-stmt    ::= "let" sp ident sp "=" sp expr
part-stmt   ::= ("part" | "export") sp ident sp "=" sp expr
metric-stmt ::= "metric" sp ident sp "=" sp expr
assert-stmt ::= "assert" sp expr (sp string)?
assign-stmt ::= ident sp "=" sp expr

expr ::= if-expr | pipe-expr
if-expr ::= "if" sp or-expr sp "then" sp expr sp "else" sp expr
pipe-expr ::= or-expr (ws "|" ws ident ("(" ws arg-list? ws ")")?)*

or-expr  ::= and-expr (sp "or" sp and-expr)*
and-expr ::= not-expr (sp "and" sp not-expr)*
not-expr ::= "not" sp not-expr | cmp-expr
cmp-expr ::= add-expr (sp ("==" | "!=" | "<=" | ">=" | "<" | ">") sp add-expr)?
add-expr ::= mul-expr (sp ("+" | "-") sp mul-expr)*
mul-expr ::= unary-expr (sp ("*" | "/") sp unary-expr)*
unary-expr ::= "-" unary-expr | primary

primary ::= number | string | "true" | "false"
          | ident ("(" ws arg-list? ws ")")?
          | "(" ws expr (ws "," ws expr)* ws ")"
          | "[" ws expr sp "for" sp ident sp "in" sp expr ws "]"
          | "[" ws (expr (ws "," ws expr)*)? ws "]"

arg-list ::= arg (ws "," ws arg)*
arg ::= (ident sp "=" sp)? expr

ident  ::= [a-zA-Z_] [a-zA-Z0-9_]*
number ::= "-"? [0-9]+ ("." [0-9]+)?
string ::= "\"" [^"\\\n]* "\""
sp     ::= [ \t]+
ws     ::= [ \t\r\n]*
nl     ::= ([ \t]* ("\n" | ";") [ \t]*)+
"#;

/// Ultra-compact LLM reference specification for system prompts & `synmesh spec`.
pub const COMPACT_SPEC: &str = r#"# SynMesh-Pipe DSL v0.1.5 (Apache-2.0, millimeters, Z-up)

STATEMENTS:
  param name = default [min..max step s] "Label" "mm"   # JSON Schema param (or ["optA","optB"])
  def macro(a, b=1) = expr                               # reusable parametric macro
  let tmp = expr                                         # helper (not exported)
  part name = expr                                       # named solid emitted to GLB/3MF/STL/OBJ/SVG/PNG
  metric name = expr                                     # computed KPI (price, mass, etc.)
  assert expr ["message"]                                # spatial contract (fails eval with exact delta)
  section(solid, z) | clearance(solidA, solidB)          # spatial diagnostics
  [expr for i in range(n)]                               # list comprehensions

PRIMITIVES (all centered at origin):
  box(sx, sy, sz) | cube(s) | rounded_box(sx, sy, sz, r=4, segs=24)
  cyl(r, h, segs=32) | cone(r1, r2, h, segs=32) | sphere(r, segs=32) | torus(R, r, segs=32)
  gear(teeth, module=2, h=8, bore=0) | thread(r_minor, r_major, pitch, turns)
  arc_tube(rx, rz, start=-85, end=85, r=4, center=(x,y,z)) | text3d("TEXT", size=14, depth=3)
  extrude2d([(x,y)...], h, holes=[...]) | revolve([(r,z)...], segs=32, deg=360)
  pipe([(x,y,z)...], r, segs=20) | loft([(z,r)...], segs=32) | hull(a, b, ...) | load("part.stl|obj|glb")

PIPE OPS (lhs | op(...)):
  add(s, at=[(x,y,z)...]) | cut(s, at=[(x,y,z)...]) | intersect(s)
  shell(wall, floor=wall) | deform("bend"|"twist"|"taper", amount, axis="z") | bisect(normal=(0,0,1), offset=0)
  simplify(tol=0.05) | decimate(tol=0.05)
  move(dx, dy, dz) | rotate(rx, ry, rz) | scale(sx, sy, sz) | mirror(nx, ny, nz)
  on(target) | align("x"|"y"|"z", "min"|"center"|"max", val=0) | ground()
  pattern_linear(n, dx, dy, dz) | pattern_grid(nx, ny, dx, dy, centered=true) | pattern_radial(n, r)
  mat("preset", color=[r,g,b,a], metallic=0, roughness=0.4, transmission=0, ior=1.49, emission=[r,g,b], emissive_strength=1)

MATERIAL PRESETS:
  clear_acrylic, frosted_acrylic, neon_cyan, neon_pink, neon_amber,
  brushed_steel, matte_black, bambu_orange, oak_wood, gold, matte_white

QUERIES & HELPERS:
  grounded(s, tol=0.15), watertight(s), intersects(a, b), clearance(a, b)
  vol(s), vol_cm3(s), area(s), tris(s), genus(s), size_x/y/z(s), min_x/y/z(s), max_x/y/z(s)
  grid_points(nx, ny, dx, dy), min, max, abs, sqrt, sin, cos, floor, ceil, round, clamp
"#;
