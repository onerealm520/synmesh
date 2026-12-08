use crate::ast::{BinOp, CallArg, Expr, ParamConstraint, Program, Stmt};
use synmesh_core::{
    bisect_solid, deform_solid, make_arc_tube, make_extrude_2d_holes, make_gear, make_thread,
    sample_bezier_3d, Material, ParamKind, ParamSpec, Scene, Solid,
};
use serde_json::{json, Map as JsonMap, Value as JsonValue};
use std::collections::HashMap;

#[allow(clippy::large_enum_variant)]
#[derive(Clone)]
pub enum Val {
    Number(f64),
    Str(String),
    Bool(bool),
    List(Vec<Val>),
    Solid(Solid),
    Unit,
}

impl Val {
    fn as_f64(&self, ctx: &str) -> Result<f64, String> {
        match self {
            Val::Number(v) => Ok(*v),
            _ => Err(format!("{}: expected number", ctx)),
        }
    }

    fn as_str(&self, ctx: &str) -> Result<&str, String> {
        match self {
            Val::Str(s) => Ok(s.as_str()),
            _ => Err(format!("{}: expected string", ctx)),
        }
    }

    fn as_bool(&self, ctx: &str) -> Result<bool, String> {
        match self {
            Val::Bool(b) => Ok(*b),
            _ => Err(format!("{}: expected boolean", ctx)),
        }
    }

    fn as_solid(&self, ctx: &str) -> Result<&Solid, String> {
        match self {
            Val::Solid(s) => Ok(s),
            _ => Err(format!("{}: expected 3D solid", ctx)),
        }
    }

    fn as_vec3(&self, ctx: &str) -> Result<[f64; 3], String> {
        match self {
            Val::List(v) if v.len() == 3 => Ok([
                v[0].as_f64(ctx)?,
                v[1].as_f64(ctx)?,
                v[2].as_f64(ctx)?,
            ]),
            Val::List(v) if v.len() == 2 => Ok([v[0].as_f64(ctx)?, v[1].as_f64(ctx)?, 0.0]),
            _ => Err(format!("{}: expected (x, y, z) tuple/list", ctx)),
        }
    }

    fn as_vec2(&self, ctx: &str) -> Result<[f64; 2], String> {
        match self {
            Val::List(v) if v.len() >= 2 => Ok([v[0].as_f64(ctx)?, v[1].as_f64(ctx)?]),
            _ => Err(format!("{}: expected (x, y) 2D point", ctx)),
        }
    }

    fn to_json(&self) -> JsonValue {
        match self {
            Val::Number(v) => json!(v),
            Val::Str(s) => json!(s),
            Val::Bool(b) => json!(b),
            Val::List(vs) => JsonValue::Array(vs.iter().map(Val::to_json).collect()),
            Val::Solid(s) => json!(format!("<Solid {}>", s.name)),
            Val::Unit => JsonValue::Null,
        }
    }
}

#[derive(Clone)]
struct MacroDef {
    params: Vec<(String, Option<Expr>)>,
    body: Expr,
}

pub struct Evaluator<'a> {
    env: HashMap<String, Val>,
    macros: HashMap<String, MacroDef>,
    scene: Scene,
    part_order: Vec<String>,
    part_map: HashMap<String, Solid>,
    overrides: Option<&'a JsonMap<String, JsonValue>>,
    strict: bool,
}

impl<'a> Evaluator<'a> {
    pub fn new(overrides: Option<&'a JsonMap<String, JsonValue>>, strict: bool) -> Self {
        Self {
            env: HashMap::new(),
            macros: HashMap::new(),
            scene: Scene::default(),
            part_order: Vec::new(),
            part_map: HashMap::new(),
            overrides,
            strict,
        }
    }

    pub fn eval_program(mut self, program: &Program) -> Result<Scene, String> {
        for stmt in &program.stmts {
            self.eval_stmt(stmt)?;
        }

        // Assemble final ordered parts
        for name in &self.part_order {
            if let Some(solid) = self.part_map.remove(name) {
                if self.strict && !solid.is_watertight() {
                    return Err(format!(
                        "strict check failed: part '{}' is not watertight or is empty ({:?})",
                        name,
                        solid.manifold.status()
                    ));
                }
                self.scene.parts.push(solid);
            }
        }

        Ok(self.scene)
    }

    fn register_part(&mut self, name: &str, mut solid: Solid) {
        solid.name = name.to_string();
        if !self.part_map.contains_key(name) {
            self.part_order.push(name.to_string());
        }
        self.part_map.insert(name.to_string(), solid);
    }

    fn eval_stmt(&mut self, stmt: &Stmt) -> Result<(), String> {
        match stmt {
            Stmt::Param {
                name,
                default,
                constraint,
                label,
                unit,
                line,
            } => {
                let default_val = self.eval_expr(default)?;
                let mut kind = match &default_val {
                    Val::Number(_) => ParamKind::Number,
                    Val::Str(_) => ParamKind::String,
                    Val::Bool(_) => ParamKind::Bool,
                    _ => {
                        return Err(format!(
                            "line {}: param '{}' default must be number, string, or bool",
                            line, name
                        ))
                    }
                };
                let (mut min, mut max, mut step, mut choices) = (None, None, None, None);
                if let Some(c) = constraint {
                    match c {
                        ParamConstraint::Range {
                            min: lo,
                            max: hi,
                            step: st,
                        } => {
                            min = Some(*lo);
                            max = Some(*hi);
                            step = *st;
                        }
                        ParamConstraint::Choices(ch) => {
                            kind = ParamKind::Enum;
                            choices = Some(ch.clone());
                        }
                    }
                }

                // Resolve runtime override from JSON `--params`
                let final_val = if let Some(ov) = self.overrides.and_then(|m| m.get(name)) {
                    match (&default_val, ov) {
                        (Val::Number(_), JsonValue::Number(n)) => {
                            let mut v = n.as_f64().ok_or_else(|| {
                                format!("param '{}': invalid numeric override", name)
                            })?;
                            if let (Some(lo), Some(hi)) = (min, max)
                                && (v < lo || v > hi)
                            {
                                if self.strict {
                                    return Err(format!(
                                        "param '{}': value {} out of allowed range [{}..{}]",
                                        name, v, lo, hi
                                    ));
                                }
                                v = v.clamp(lo, hi);
                            }
                            Val::Number(v)
                        }
                        (Val::Str(_), JsonValue::String(s)) => {
                            if let Some(ref ch) = choices
                                && !ch.contains(s)
                            {
                                return Err(format!(
                                    "param '{}': '{}' not in allowed choices {:?}",
                                    name, s, ch
                                ));
                            }
                            Val::Str(s.clone())
                        }
                        (Val::Bool(_), JsonValue::Bool(b)) => Val::Bool(*b),
                        _ => {
                            return Err(format!(
                                "param '{}': JSON override type mismatch (got {})",
                                name, ov
                            ))
                        }
                    }
                } else {
                    default_val.clone()
                };

                self.scene.params.push(ParamSpec {
                    name: name.clone(),
                    kind,
                    default: default_val.to_json(),
                    min,
                    max,
                    step,
                    choices,
                    label: label.clone(),
                    unit: unit.clone(),
                });
                self.scene
                    .resolved_params
                    .insert(name.clone(), final_val.to_json());
                self.env.insert(name.clone(), final_val);
                Ok(())
            }
            Stmt::Let { name, expr, .. } => {
                let v = self.eval_expr(expr)?;
                self.env.insert(name.clone(), v);
                Ok(())
            }
            Stmt::Part { name, expr, line } => {
                let v = self.eval_expr(expr)?;
                let mut solid = match &v {
                    Val::Solid(s) => s.clone(),
                    _ => {
                        return Err(format!(
                            "line {}: `part {}` must evaluate to a 3D solid",
                            line, name
                        ))
                    }
                };
                solid.name = name.clone();
                self.register_part(name, solid.clone());
                self.env.insert(name.clone(), Val::Solid(solid));
                Ok(())
            }
            Stmt::Assign { name, expr, .. } => {
                let mut v = self.eval_expr(expr)?;
                if let Val::Solid(ref mut s) = v {
                    s.name = name.clone();
                    if !name.starts_with('_') {
                        self.register_part(name, s.clone());
                    }
                }
                self.env.insert(name.clone(), v);
                Ok(())
            }
            Stmt::Metric { name, expr, line } => {
                let v = self.eval_expr(expr)?;
                let n = v.as_f64(&format!("line {}: metric '{}'", line, name))?;
                self.scene.metrics.insert(name.clone(), n);
                self.env.insert(name.clone(), Val::Number(n));
                Ok(())
            }
            Stmt::Assert {
                cond,
                message,
                line,
            } => {
                let msg_suffix = message
                    .as_deref()
                    .map(|m| format!(" ({})", m))
                    .unwrap_or_default();
                if let Expr::Binary {
                    op:
                        op @ (BinOp::Lt
                        | BinOp::Le
                        | BinOp::Gt
                        | BinOp::Ge
                        | BinOp::Eq
                        | BinOp::Ne),
                    lhs,
                    rhs,
                } = cond
                {
                    let lv = self.eval_expr(lhs)?;
                    let rv = self.eval_expr(rhs)?;
                    let (ok, op_str) = match op {
                        BinOp::Eq => (vals_eq(&lv, &rv), "=="),
                        BinOp::Ne => (!vals_eq(&lv, &rv), "!="),
                        BinOp::Lt => (lv.as_f64("<")? < rv.as_f64("<")?, "<"),
                        BinOp::Le => (lv.as_f64("<=")? <= rv.as_f64("<=")?, "<="),
                        BinOp::Gt => (lv.as_f64(">")? > rv.as_f64(">")?, ">"),
                        BinOp::Ge => (lv.as_f64(">=")? >= rv.as_f64(">=")?, ">="),
                        _ => unreachable!(),
                    };
                    if !ok {
                        if let (Val::Number(a), Val::Number(b)) = (&lv, &rv) {
                            let delta = a - b;
                            return Err(format!(
                                "line {}: assertion failed{}: got {:.4}, expected {} {:.4} (delta {:+.4})",
                                line, msg_suffix, a, op_str, b, delta
                            ));
                        }
                        return Err(format!(
                            "line {}: assertion failed{}: comparison '{}' evaluated to false",
                            line, msg_suffix, op_str
                        ));
                    }
                    return Ok(());
                }
                let v = self.eval_expr(cond)?;
                if !v.as_bool(&format!("line {}: assert", line))? {
                    return Err(format!(
                        "line {}: assertion failed{}: condition evaluated to false",
                        line, msg_suffix
                    ));
                }
                Ok(())
            }
            Stmt::Def {
                name,
                params,
                body,
                ..
            } => {
                self.macros.insert(
                    name.clone(),
                    MacroDef {
                        params: params.clone(),
                        body: body.clone(),
                    },
                );
                Ok(())
            }
            Stmt::ExprStmt { expr, .. } => {
                let _ = self.eval_expr(expr)?;
                Ok(())
            }
        }
    }

    fn eval_expr(&mut self, expr: &Expr) -> Result<Val, String> {
        match expr {
            Expr::Number(n) => Ok(Val::Number(*n)),
            Expr::Str(s) => Ok(Val::Str(s.clone())),
            Expr::Bool(b) => Ok(Val::Bool(*b)),
            Expr::Ident(name) => {
                if name == "PI" || name == "pi" {
                    return Ok(Val::Number(std::f64::consts::PI));
                }
                self.env
                    .get(name)
                    .cloned()
                    .ok_or_else(|| format!("undefined identifier '{}'", name))
            }
            Expr::List(items) | Expr::Tuple(items) => {
                let mut out = Vec::with_capacity(items.len());
                for it in items {
                    out.push(self.eval_expr(it)?);
                }
                Ok(Val::List(out))
            }
            Expr::ListComp { expr, var, iter } => {
                let iter_val = self.eval_expr(iter)?;
                let items = match iter_val {
                    Val::List(v) => v,
                    _ => return Err("list comprehension `in` target must be a list".to_string()),
                };
                let prev = self.env.get(var).cloned();
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    self.env.insert(var.clone(), item);
                    out.push(self.eval_expr(expr)?);
                }
                if let Some(p) = prev {
                    self.env.insert(var.clone(), p);
                } else {
                    self.env.remove(var);
                }
                Ok(Val::List(out))
            }
            Expr::UnaryNeg(inner) => {
                let v = self.eval_expr(inner)?.as_f64("unary '-'")?;
                Ok(Val::Number(-v))
            }
            Expr::UnaryNot(inner) => {
                let b = self.eval_expr(inner)?.as_bool("unary 'not'")?;
                Ok(Val::Bool(!b))
            }
            Expr::Binary { op, lhs, rhs } => {
                match op {
                    BinOp::And => {
                        let a = self.eval_expr(lhs)?.as_bool("and")?;
                        if !a {
                            return Ok(Val::Bool(false));
                        }
                        return Ok(Val::Bool(self.eval_expr(rhs)?.as_bool("and")?));
                    }
                    BinOp::Or => {
                        let a = self.eval_expr(lhs)?.as_bool("or")?;
                        if a {
                            return Ok(Val::Bool(true));
                        }
                        return Ok(Val::Bool(self.eval_expr(rhs)?.as_bool("or")?));
                    }
                    _ => {}
                }
                let lv = self.eval_expr(lhs)?;
                let rv = self.eval_expr(rhs)?;
                match op {
                    BinOp::And | BinOp::Or => unreachable!(),
                    BinOp::Add => match (lv, rv) {
                        (Val::Number(a), Val::Number(b)) => Ok(Val::Number(a + b)),
                        (Val::Str(a), Val::Str(b)) => Ok(Val::Str(a + &b)),
                        (Val::Solid(a), Val::Solid(b)) => Ok(Val::Solid(a.add(&b))),
                        _ => Err("invalid operands for '+'".to_string()),
                    },
                    BinOp::Sub => match (lv, rv) {
                        (Val::Number(a), Val::Number(b)) => Ok(Val::Number(a - b)),
                        (Val::Solid(a), Val::Solid(b)) => Ok(Val::Solid(a.cut(&b))),
                        _ => Err("invalid operands for '-'".to_string()),
                    },
                    BinOp::Mul => Ok(Val::Number(lv.as_f64("*")? * rv.as_f64("*")?)),
                    BinOp::Div => {
                        let d = rv.as_f64("/")?;
                        if d.abs() < 1e-12 {
                            return Err("division by zero".to_string());
                        }
                        Ok(Val::Number(lv.as_f64("/")? / d))
                    }
                    BinOp::Eq => Ok(Val::Bool(vals_eq(&lv, &rv))),
                    BinOp::Ne => Ok(Val::Bool(!vals_eq(&lv, &rv))),
                    BinOp::Lt => Ok(Val::Bool(lv.as_f64("<")? < rv.as_f64("<")?)),
                    BinOp::Le => Ok(Val::Bool(lv.as_f64("<=")? <= rv.as_f64("<=")?)),
                    BinOp::Gt => Ok(Val::Bool(lv.as_f64(">")? > rv.as_f64(">")?)),
                    BinOp::Ge => Ok(Val::Bool(lv.as_f64(">=")? >= rv.as_f64(">=")?)),
                }
            }
            Expr::If {
                cond,
                then_br,
                else_br,
            } => {
                let c = self.eval_expr(cond)?.as_bool("if condition")?;
                if c {
                    self.eval_expr(then_br)
                } else {
                    self.eval_expr(else_br)
                }
            }
            Expr::Call { name, args, line } => self.eval_call(name, None, args, *line),
            Expr::Pipe {
                lhs,
                func,
                args,
                line,
            } => {
                let target = self.eval_expr(lhs)?;
                self.eval_call(func, Some(target), args, *line)
            }
        }
    }

    fn eval_call(
        &mut self,
        name: &str,
        piped: Option<Val>,
        raw_args: &[CallArg],
        line: usize,
    ) -> Result<Val, String> {
        let mut pos: Vec<Val> = Vec::new();
        let mut kw: HashMap<String, Val> = HashMap::new();
        if let Some(p) = piped {
            pos.push(p);
        }
        for a in raw_args {
            let v = self.eval_expr(&a.value)?;
            if let Some(ref k) = a.name {
                kw.insert(k.clone(), v);
            } else {
                pos.push(v);
            }
        }
        let ctx = format!("line {}: {}()", line, name);

        // User-defined `def` macro invocation
        if let Some(mdef) = self.macros.get(name).cloned() {
            let mut saved: Vec<(String, Option<Val>)> = Vec::with_capacity(mdef.params.len());
            for (idx, (pname, def_expr)) in mdef.params.iter().enumerate() {
                let val = if let Some(v) = kw.get(pname) {
                    v.clone()
                } else if let Some(v) = pos.get(idx) {
                    v.clone()
                } else if let Some(de) = def_expr {
                    self.eval_expr(de)?
                } else {
                    return Err(format!("{}: missing parameter '{}'", ctx, pname));
                };
                saved.push((pname.clone(), self.env.get(pname).cloned()));
                self.env.insert(pname.clone(), val);
            }
            let res = self.eval_expr(&mdef.body);
            for (pname, old) in saved {
                if let Some(v) = old {
                    self.env.insert(pname, v);
                } else {
                    self.env.remove(&pname);
                }
            }
            return res;
        }

        match name {
            // --- Primitives ---
            "box" => {
                let sx = get_num(&pos, &kw, 0, &["x", "w", "sx"], &ctx)?;
                let sy = get_num(&pos, &kw, 1, &["y", "d", "sy"], &ctx)?;
                let sz = get_num(&pos, &kw, 2, &["z", "h", "sz"], &ctx)?;
                Ok(Val::Solid(Solid::cube(sx, sy, sz)))
            }
            "cube" => {
                let s = get_num(&pos, &kw, 0, &["s", "size"], &ctx)?;
                Ok(Val::Solid(Solid::cube(s, s, s)))
            }
            "rounded_box" | "rbox" => {
                let sx = get_num(&pos, &kw, 0, &["x", "w", "sx"], &ctx)?;
                let sy = get_num(&pos, &kw, 1, &["y", "d", "sy"], &ctx)?;
                let sz = get_num(&pos, &kw, 2, &["z", "h", "sz"], &ctx)?;
                let r = get_opt_num(&pos, &kw, 3, &["r", "radius"]).unwrap_or(4.0);
                let segs = get_opt_num(&pos, &kw, 4, &["segs", "segments"]).unwrap_or(24.0) as usize;
                Ok(Val::Solid(Solid::rounded_box(sx, sy, sz, r, segs)))
            }
            "cyl" | "cylinder" => {
                let r = if let Some(d) = kw.get("d").or_else(|| kw.get("diameter")) {
                    d.as_f64(&ctx)? * 0.5
                } else {
                    get_num(&pos, &kw, 0, &["r", "radius"], &ctx)?
                };
                let h = get_num(&pos, &kw, 1, &["h", "height"], &ctx)?;
                let segs = get_opt_num(&pos, &kw, 2, &["segs", "segments"]).unwrap_or(32.0) as i32;
                Ok(Val::Solid(Solid::cylinder(r, h, segs)))
            }
            "cone" => {
                let r1 = get_num(&pos, &kw, 0, &["r1", "r_low"], &ctx)?;
                let r2 = get_num(&pos, &kw, 1, &["r2", "r_high"], &ctx)?;
                let h = get_num(&pos, &kw, 2, &["h", "height"], &ctx)?;
                let segs = get_opt_num(&pos, &kw, 3, &["segs"]).unwrap_or(32.0) as i32;
                Ok(Val::Solid(Solid::cone(r1, r2, h, segs)))
            }
            "sphere" => {
                let r = get_num(&pos, &kw, 0, &["r", "radius"], &ctx)?;
                let segs = get_opt_num(&pos, &kw, 1, &["segs"]).unwrap_or(32.0) as i32;
                Ok(Val::Solid(Solid::sphere(r, segs)))
            }
            "torus" => {
                let major = get_num(&pos, &kw, 0, &["major", "R"], &ctx)?;
                let minor = get_num(&pos, &kw, 1, &["minor", "r"], &ctx)?;
                let segs = get_opt_num(&pos, &kw, 2, &["segs"]).unwrap_or(32.0) as i32;
                Ok(Val::Solid(Solid::torus(major, minor, segs)))
            }
            "text3d" | "text" => {
                let s = pos
                    .first()
                    .ok_or_else(|| format!("{}: missing text string", ctx))?
                    .as_str(&ctx)?;
                let size = get_opt_num(&pos, &kw, 1, &["size"]).unwrap_or(14.0);
                let depth = get_opt_num(&pos, &kw, 2, &["depth", "h"]).unwrap_or(3.0);
                Ok(Val::Solid(Solid::text3d(s, size, depth)))
            }
            "extrude" | "extrude2d" => {
                let pts_val = pos
                    .first()
                    .ok_or_else(|| format!("{}: missing 2D polygon points", ctx))?;
                let pts = match pts_val {
                    Val::List(list) => list
                        .iter()
                        .map(|p| p.as_vec2(&ctx))
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => return Err(format!("{}: points must be a list of (x, y)", ctx)),
                };
                let h = get_num(&pos, &kw, 1, &["h", "height"], &ctx)?;
                let twist = get_opt_num(&pos, &kw, 2, &["twist"]).unwrap_or(0.0);
                let scale_top = get_opt_num(&pos, &kw, 3, &["scale"]).unwrap_or(1.0);
                if let Some(Val::List(holes_val)) = kw.get("holes") {
                    let mut holes = Vec::with_capacity(holes_val.len());
                    for hv in holes_val {
                        match hv {
                            Val::List(hpts) => {
                                holes.push(
                                    hpts.iter()
                                        .map(|p| p.as_vec2(&ctx))
                                        .collect::<Result<Vec<_>, _>>()?,
                                );
                            }
                            _ => return Err(format!("{}: each hole must be a list of (x, y)", ctx)),
                        }
                    }
                    Ok(Val::Solid(make_extrude_2d_holes(pts, holes, h, twist, scale_top)))
                } else {
                    Ok(Val::Solid(Solid::extrude_2d(pts, h, twist, scale_top)))
                }
            }
            "gear" => {
                let teeth = get_num(&pos, &kw, 0, &["teeth", "z"], &ctx)? as usize;
                let module = get_opt_num(&pos, &kw, 1, &["module", "m"]).unwrap_or(2.0);
                let h = get_opt_num(&pos, &kw, 2, &["h", "height"]).unwrap_or(8.0);
                let pa = get_opt_num(&pos, &kw, 3, &["pressure_angle", "pa"]).unwrap_or(20.0);
                let bore = get_opt_num(&pos, &kw, 4, &["bore", "bore_r"]).unwrap_or(0.0);
                Ok(Val::Solid(make_gear(teeth, module, h, pa, bore)?))
            }
            "thread" => {
                let r_min = get_num(&pos, &kw, 0, &["r0", "r_minor"], &ctx)?;
                let r_max = get_num(&pos, &kw, 1, &["r1", "r_major"], &ctx)?;
                let pitch = get_num(&pos, &kw, 2, &["pitch", "p"], &ctx)?;
                let turns = get_num(&pos, &kw, 3, &["turns", "n"], &ctx)?;
                let segs = get_opt_num(&pos, &kw, 4, &["segs"]).unwrap_or(32.0) as usize;
                Ok(Val::Solid(make_thread(r_min, r_max, pitch, turns, segs)?))
            }
            "arc_tube" => {
                let center = kw
                    .get("center")
                    .map(|v| v.as_vec3(&ctx))
                    .transpose()?
                    .unwrap_or([0.0, 0.0, 0.0]);
                let rx = get_num(&pos, &kw, 0, &["rx"], &ctx)?;
                let rz = get_opt_num(&pos, &kw, 1, &["rz"]).unwrap_or(rx);
                let start = get_opt_num(&pos, &kw, 2, &["start"]).unwrap_or(-85.0);
                let end = get_opt_num(&pos, &kw, 3, &["end"]).unwrap_or(85.0);
                let r = get_opt_num(&pos, &kw, 4, &["r", "radius"]).unwrap_or(4.0);
                let segs = get_opt_num(&pos, &kw, 5, &["segs"]).unwrap_or(20.0) as usize;
                Ok(Val::Solid(make_arc_tube(center, rx, rz, start, end, r, segs)?))
            }
            "bezier" => {
                let pts_val = pos
                    .first()
                    .ok_or_else(|| format!("{}: missing control points", ctx))?;
                let ctrl = match pts_val {
                    Val::List(list) => list
                        .iter()
                        .map(|p| p.as_vec3(&ctx))
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => return Err(format!("{}: control points must be a list", ctx)),
                };
                let segs = get_opt_num(&pos, &kw, 1, &["segs"]).unwrap_or(24.0) as usize;
                let sampled = sample_bezier_3d(&ctrl, segs)?;
                Ok(Val::List(
                    sampled
                        .into_iter()
                        .map(|p| {
                            Val::List(vec![
                                Val::Number(p[0]),
                                Val::Number(p[1]),
                                Val::Number(p[2]),
                            ])
                        })
                        .collect(),
                ))
            }
            "revolve" => {
                let pts_val = pos
                    .first()
                    .ok_or_else(|| format!("{}: missing 2D profile points", ctx))?;
                let pts = match pts_val {
                    Val::List(list) => list
                        .iter()
                        .map(|p| p.as_vec2(&ctx))
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => return Err(format!("{}: points must be a list of (r, z)", ctx)),
                };
                let segs = get_opt_num(&pos, &kw, 1, &["segs"]).unwrap_or(32.0) as i32;
                let deg = get_opt_num(&pos, &kw, 2, &["deg", "degrees"]).unwrap_or(360.0);
                Ok(Val::Solid(Solid::revolve_2d(pts, segs, deg)))
            }
            "pipe" | "sweep" => {
                let pts_val = pos
                    .first()
                    .ok_or_else(|| format!("{}: missing 3D path points", ctx))?;
                let pts = match pts_val {
                    Val::List(list) => list
                        .iter()
                        .map(|p| p.as_vec3(&ctx))
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => return Err(format!("{}: points must be a list of (x, y, z)", ctx)),
                };
                let r = get_num(&pos, &kw, 1, &["r", "radius"], &ctx)?;
                let segs = get_opt_num(&pos, &kw, 2, &["segs"]).unwrap_or(20.0) as i32;
                Ok(Val::Solid(Solid::pipe(&pts, r, segs)?))
            }
            "loft" => {
                let st_val = pos
                    .first()
                    .ok_or_else(|| format!("{}: missing list of (z, r) or (z, rx, ry) stations", ctx))?;
                let stations = match st_val {
                    Val::List(list) => list
                        .iter()
                        .map(|item| match item {
                            Val::List(elems) if elems.len() == 2 => {
                                let z = elems[0].as_f64(&ctx)?;
                                let r = elems[1].as_f64(&ctx)?;
                                Ok((z, r, r))
                            }
                            Val::List(elems) if elems.len() >= 3 => {
                                let z = elems[0].as_f64(&ctx)?;
                                let rx = elems[1].as_f64(&ctx)?;
                                let ry = elems[2].as_f64(&ctx)?;
                                Ok((z, rx, ry))
                            }
                            _ => Err(format!("{}: each station must be (z, r) or (z, rx, ry)", ctx)),
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    _ => return Err(format!("{}: stations must be a list", ctx)),
                };
                let segs = get_opt_num(&pos, &kw, 1, &["segs"]).unwrap_or(32.0) as usize;
                Ok(Val::Solid(Solid::loft_rings(&stations, segs)?))
            }
            "load" => {
                let path = pos
                    .first()
                    .ok_or_else(|| format!("{}: missing file path string", ctx))?
                    .as_str(&ctx)?;
                #[cfg(not(target_arch = "wasm32"))]
                {
                    Ok(Val::Solid(Solid::load_file(path)?))
                }
                #[cfg(target_arch = "wasm32")]
                {
                    let _ = path;
                    Err(format!("{}: filesystem load() is not available in browser WASM", ctx))
                }
            }
            "hull" => {
                let mut solids = Vec::new();
                for v in &pos {
                    match v {
                        Val::Solid(s) => solids.push(s.clone()),
                        Val::List(ls) => {
                            for item in ls {
                                solids.push(item.as_solid(&ctx)?.clone());
                            }
                        }
                        _ => return Err(format!("{}: expected solid or list of solids", ctx)),
                    }
                }
                Ok(Val::Solid(Solid::hull(&solids)))
            }

            // --- CSG & Modifiers ---
            "add" | "union" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let other = req_solid(&pos, 1, &ctx)?;
                if let Some(at_val) = kw.get("at") {
                    let placements = extract_at_points(at_val, &ctx)?;
                    let copies: Vec<Solid> = placements
                        .into_iter()
                        .map(|[x, y, z]| other.translate(x, y, z))
                        .collect();
                    Ok(Val::Solid(base.add_batch(&copies)))
                } else {
                    Ok(Val::Solid(base.add(other)))
                }
            }
            "cut" | "sub" | "diff" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let cutter = req_solid(&pos, 1, &ctx)?;
                if let Some(at_val) = kw.get("at") {
                    let placements = extract_at_points(at_val, &ctx)?;
                    let copies: Vec<Solid> = placements
                        .into_iter()
                        .map(|[x, y, z]| cutter.translate(x, y, z))
                        .collect();
                    Ok(Val::Solid(base.cut_batch(&copies)))
                } else {
                    Ok(Val::Solid(base.cut(cutter)))
                }
            }
            "intersect" | "and" => {
                let a = req_solid(&pos, 0, &ctx)?;
                let b = req_solid(&pos, 1, &ctx)?;
                Ok(Val::Solid(a.intersect(b)))
            }
            "shell" | "hollow" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let wall = get_num(&pos, &kw, 1, &["wall", "t"], &ctx)?;
                let floor = get_opt_num(&pos, &kw, 2, &["floor", "bottom"]).unwrap_or(wall);
                Ok(Val::Solid(base.shell_open_top(wall, floor)))
            }
            "simplify" | "decimate" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let tol = get_opt_num(&pos, &kw, 1, &["tol", "tolerance", "ratio"]).unwrap_or(0.05);
                Ok(Val::Solid(base.simplify(tol)))
            }
            "deform" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let mode = pos
                    .get(1)
                    .ok_or_else(|| format!("{}: missing mode (\"bend\"|\"twist\"|\"taper\")", ctx))?
                    .as_str(&ctx)?;
                let amount = get_num(&pos, &kw, 2, &["angle", "factor", "amount"], &ctx)?;
                let axis = kw
                    .get("axis")
                    .and_then(|v| v.as_str(&ctx).ok())
                    .or_else(|| pos.get(3).and_then(|v| v.as_str(&ctx).ok()))
                    .unwrap_or("z");
                Ok(Val::Solid(deform_solid(base, mode, axis, amount)?))
            }
            "bisect" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let normal = kw
                    .get("normal")
                    .or_else(|| pos.get(1))
                    .map(|v| v.as_vec3(&ctx))
                    .transpose()?
                    .unwrap_or([0.0, 0.0, 1.0]);
                let offset = get_opt_num(&pos, &kw, 2, &["offset"]).unwrap_or(0.0);
                let keep_pos = kw
                    .get("keep_pos")
                    .and_then(|v| v.as_bool(&ctx).ok())
                    .unwrap_or(true);
                Ok(Val::Solid(bisect_solid(base, normal, offset, keep_pos)?))
            }
            "units" => {
                let u = pos
                    .first()
                    .ok_or_else(|| format!("{}: missing unit string", ctx))?
                    .as_str(&ctx)?;
                self.scene.unit_name = u.to_ascii_lowercase();
                Ok(Val::Unit)
            }
            "range" => {
                let (start, stop, step) = match pos.len() {
                    1 => (0.0, pos[0].as_f64(&ctx)?, 1.0),
                    2 => (pos[0].as_f64(&ctx)?, pos[1].as_f64(&ctx)?, 1.0),
                    3 => (pos[0].as_f64(&ctx)?, pos[1].as_f64(&ctx)?, pos[2].as_f64(&ctx)?),
                    _ => return Err(format!("{}: range takes 1 to 3 numeric arguments", ctx)),
                };
                if step.abs() < 1e-9 {
                    return Err(format!("{}: range step cannot be 0", ctx));
                }
                let mut out = Vec::new();
                let mut cur = start;
                let mut guard = 0usize;
                while ((step > 0.0 && cur < stop - 1e-9) || (step < 0.0 && cur > stop + 1e-9))
                    && guard < 10_000
                {
                    out.push(Val::Number(cur));
                    cur += step;
                    guard += 1;
                }
                Ok(Val::List(out))
            }

            // --- Transforms & Semantic Placement ---
            "move" | "translate" | "at" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let (dx, dy, dz) = if let Some(Val::List(_)) = pos.get(1) {
                    let v = pos[1].as_vec3(&ctx)?;
                    (v[0], v[1], v[2])
                } else {
                    let dx = get_opt_num(&pos, &kw, 1, &["x", "dx"]).unwrap_or(0.0);
                    let dy = get_opt_num(&pos, &kw, 2, &["y", "dy"]).unwrap_or(0.0);
                    let dz = get_opt_num(&pos, &kw, 3, &["z", "dz"]).unwrap_or(0.0);
                    (dx, dy, dz)
                };
                Ok(Val::Solid(base.translate(dx, dy, dz)))
            }
            "rotate" | "rot" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let rx = get_opt_num(&pos, &kw, 1, &["x", "rx"]).unwrap_or(0.0);
                let ry = get_opt_num(&pos, &kw, 2, &["y", "ry"]).unwrap_or(0.0);
                let rz = get_opt_num(&pos, &kw, 3, &["z", "rz"]).unwrap_or(0.0);
                Ok(Val::Solid(base.rotate(rx, ry, rz)))
            }
            "scale" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let sx = get_num(&pos, &kw, 1, &["x", "sx", "s"], &ctx)?;
                let sy = get_opt_num(&pos, &kw, 2, &["y", "sy"]).unwrap_or(sx);
                let sz = get_opt_num(&pos, &kw, 3, &["z", "sz"]).unwrap_or(sx);
                Ok(Val::Solid(base.scale(sx, sy, sz)))
            }
            "mirror" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let nx = get_opt_num(&pos, &kw, 1, &["x", "nx"]).unwrap_or(1.0);
                let ny = get_opt_num(&pos, &kw, 2, &["y", "ny"]).unwrap_or(0.0);
                let nz = get_opt_num(&pos, &kw, 3, &["z", "nz"]).unwrap_or(0.0);
                Ok(Val::Solid(base.mirror(nx, ny, nz)))
            }
            "on" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let target = req_solid(&pos, 1, &ctx)?;
                Ok(Val::Solid(base.on(target)))
            }
            "align" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let axis = pos
                    .get(1)
                    .ok_or_else(|| format!("{}: missing axis (\"x\"|\"y\"|\"z\")", ctx))?
                    .as_str(&ctx)?;
                let anchor = pos
                    .get(2)
                    .ok_or_else(|| format!("{}: missing anchor (\"min\"|\"center\"|\"max\")", ctx))?
                    .as_str(&ctx)?;
                let val = get_opt_num(&pos, &kw, 3, &["to", "val"]).unwrap_or(0.0);
                Ok(Val::Solid(base.align(axis, anchor, val)?))
            }
            "ground" => {
                let base = req_solid(&pos, 0, &ctx)?;
                Ok(Val::Solid(base.ground()))
            }

            // --- Patterns ---
            "pattern_linear" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let count = get_num(&pos, &kw, 1, &["n", "count"], &ctx)? as usize;
                let dx = get_opt_num(&pos, &kw, 2, &["dx", "x"]).unwrap_or(0.0);
                let dy = get_opt_num(&pos, &kw, 3, &["dy", "y"]).unwrap_or(0.0);
                let dz = get_opt_num(&pos, &kw, 4, &["dz", "z"]).unwrap_or(0.0);
                Ok(Val::Solid(base.pattern_linear(count, dx, dy, dz)))
            }
            "pattern_grid" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let nx = get_num(&pos, &kw, 1, &["nx"], &ctx)? as usize;
                let ny = get_num(&pos, &kw, 2, &["ny"], &ctx)? as usize;
                let dx = get_num(&pos, &kw, 3, &["dx"], &ctx)?;
                let dy = get_num(&pos, &kw, 4, &["dy"], &ctx)?;
                let centered = kw
                    .get("centered")
                    .and_then(|v| v.as_bool(&ctx).ok())
                    .or_else(|| pos.get(5).and_then(|v| v.as_bool(&ctx).ok()))
                    .unwrap_or(true);
                Ok(Val::Solid(base.pattern_grid(nx, ny, dx, dy, centered)))
            }
            "pattern_radial" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let count = get_num(&pos, &kw, 1, &["n", "count"], &ctx)? as usize;
                let radius = get_num(&pos, &kw, 2, &["r", "radius"], &ctx)?;
                Ok(Val::Solid(base.pattern_radial(count, radius)))
            }

            // --- PBR Materials ---
            "mat" | "material" => {
                let base = req_solid(&pos, 0, &ctx)?;
                let preset_name = pos
                    .get(1)
                    .and_then(|v| v.as_str(&ctx).ok())
                    .or_else(|| kw.get("preset").and_then(|v| v.as_str(&ctx).ok()))
                    .unwrap_or("custom");
                let mut m = Material::preset(preset_name);
                if let Some(Val::List(c)) = kw.get("color")
                    && c.len() >= 3
                {
                    m.color[0] = c[0].as_f64(&ctx)? as f32;
                    m.color[1] = c[1].as_f64(&ctx)? as f32;
                    m.color[2] = c[2].as_f64(&ctx)? as f32;
                    if c.len() >= 4 {
                        m.color[3] = c[3].as_f64(&ctx)? as f32;
                    }
                }
                if let Some(v) = kw.get("alpha") {
                    m.color[3] = v.as_f64(&ctx)? as f32;
                }
                if let Some(v) = kw.get("metallic") {
                    m.metallic = v.as_f64(&ctx)? as f32;
                }
                if let Some(v) = kw.get("roughness") {
                    m.roughness = v.as_f64(&ctx)? as f32;
                }
                if let Some(v) = kw.get("transmission") {
                    m.transmission = v.as_f64(&ctx)? as f32;
                }
                if let Some(v) = kw.get("ior") {
                    m.ior = v.as_f64(&ctx)? as f32;
                }
                if let Some(Val::List(e)) = kw.get("emission")
                    && e.len() >= 3
                {
                    m.emission = [
                        e[0].as_f64(&ctx)? as f32,
                        e[1].as_f64(&ctx)? as f32,
                        e[2].as_f64(&ctx)? as f32,
                    ];
                }
                if let Some(v) = kw.get("emissive_strength") {
                    m.emissive_strength = v.as_f64(&ctx)? as f32;
                }
                if let Some(v) = kw.get("texture_uri") {
                    m.texture_uri = Some(v.as_str(&ctx)?.to_string());
                }
                Ok(Val::Solid(base.clone().with_material(m)))
            }

            // --- Spatial Queries & Diagnostics ---
            "section" => {
                let s = req_solid(&pos, 0, &ctx)?;
                let z = get_num(&pos, &kw, 1, &["z"], &ctx)?;
                let info = s.section(z);
                let area = info.area;
                self.scene.sections.push((s.name.clone(), info));
                Ok(Val::Number(area))
            }
            "clearance" => {
                let a = req_solid(&pos, 0, &ctx)?;
                let b = req_solid(&pos, 1, &ctx)?;
                let limit = get_opt_num(&pos, &kw, 2, &["limit"]).unwrap_or(1000.0);
                let gap = a.clearance(b, limit);
                self.scene
                    .clearances
                    .push((a.name.clone(), b.name.clone(), gap));
                Ok(Val::Number(gap))
            }
            "grounded" => {
                let s = req_solid(&pos, 0, &ctx)?;
                let tol = get_opt_num(&pos, &kw, 1, &["tol"]).unwrap_or(0.15);
                Ok(Val::Bool(s.bbox().min[2].abs() <= tol))
            }
            "watertight" => {
                let s = req_solid(&pos, 0, &ctx)?;
                Ok(Val::Bool(s.is_watertight()))
            }
            "intersects" => {
                let a = req_solid(&pos, 0, &ctx)?;
                let b = req_solid(&pos, 1, &ctx)?;
                Ok(Val::Bool(a.intersect(b).volume() > 1e-2))
            }
            "vol" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.volume())),
            "vol_cm3" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.volume() / 1000.0)),
            "area" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.surface_area())),
            "tris" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.num_tri() as f64)),
            "genus" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.genus() as f64)),
            "size_x" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.bbox().size()[0])),
            "size_y" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.bbox().size()[1])),
            "size_z" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.bbox().size()[2])),
            "min_x" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.bbox().min[0])),
            "max_x" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.bbox().max[0])),
            "min_y" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.bbox().min[1])),
            "max_y" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.bbox().max[1])),
            "min_z" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.bbox().min[2])),
            "max_z" => Ok(Val::Number(req_solid(&pos, 0, &ctx)?.bbox().max[2])),

            // --- Point & Math Helpers ---
            "grid_points" => {
                let nx = get_num(&pos, &kw, 0, &["nx"], &ctx)? as usize;
                let ny = get_num(&pos, &kw, 1, &["ny"], &ctx)? as usize;
                let dx = get_num(&pos, &kw, 2, &["dx"], &ctx)?;
                let dy = get_num(&pos, &kw, 3, &["dy"], &ctx)?;
                let z = get_opt_num(&pos, &kw, 4, &["z"]).unwrap_or(0.0);
                let ox = -0.5 * (nx.saturating_sub(1) as f64) * dx;
                let oy = -0.5 * (ny.saturating_sub(1) as f64) * dy;
                let mut pts = Vec::with_capacity(nx * ny);
                for ix in 0..nx {
                    for iy in 0..ny {
                        pts.push(Val::List(vec![
                            Val::Number(ox + (ix as f64) * dx),
                            Val::Number(oy + (iy as f64) * dy),
                            Val::Number(z),
                        ]));
                    }
                }
                Ok(Val::List(pts))
            }
            "min" => Ok(Val::Number(
                get_num(&pos, &kw, 0, &["a"], &ctx)?.min(get_num(&pos, &kw, 1, &["b"], &ctx)?),
            )),
            "max" => Ok(Val::Number(
                get_num(&pos, &kw, 0, &["a"], &ctx)?.max(get_num(&pos, &kw, 1, &["b"], &ctx)?),
            )),
            "abs" => Ok(Val::Number(get_num(&pos, &kw, 0, &["x"], &ctx)?.abs())),
            "sqrt" => Ok(Val::Number(get_num(&pos, &kw, 0, &["x"], &ctx)?.sqrt())),
            "sin" => Ok(Val::Number(
                get_num(&pos, &kw, 0, &["deg"], &ctx)?.to_radians().sin(),
            )),
            "cos" => Ok(Val::Number(
                get_num(&pos, &kw, 0, &["deg"], &ctx)?.to_radians().cos(),
            )),
            "tan" => Ok(Val::Number(
                get_num(&pos, &kw, 0, &["deg"], &ctx)?.to_radians().tan(),
            )),
            "atan2" => Ok(Val::Number(
                get_num(&pos, &kw, 0, &["y"], &ctx)?
                    .atan2(get_num(&pos, &kw, 1, &["x"], &ctx)?)
                    .to_degrees(),
            )),
            "deg" => Ok(Val::Number(get_num(&pos, &kw, 0, &["rad"], &ctx)?.to_degrees())),
            "rad" => Ok(Val::Number(get_num(&pos, &kw, 0, &["deg"], &ctx)?.to_radians())),
            "floor" => Ok(Val::Number(get_num(&pos, &kw, 0, &["x"], &ctx)?.floor())),
            "ceil" => Ok(Val::Number(get_num(&pos, &kw, 0, &["x"], &ctx)?.ceil())),
            "round" => Ok(Val::Number(get_num(&pos, &kw, 0, &["x"], &ctx)?.round())),
            "clamp" => {
                let x = get_num(&pos, &kw, 0, &["x"], &ctx)?;
                let lo = get_num(&pos, &kw, 1, &["lo"], &ctx)?;
                let hi = get_num(&pos, &kw, 2, &["hi"], &ctx)?;
                Ok(Val::Number(x.clamp(lo, hi)))
            }
            _ => {
                if let Some(hint) = did_you_mean(name, self.macros.keys().map(String::as_str)) {
                    Err(format!(
                        "line {}: unknown function '{}' — did you mean '{}'?",
                        line, name, hint
                    ))
                } else {
                    Err(format!("line {}: unknown function '{}'", line, name))
                }
            }
        }
    }
}

const KNOWN_FUNCS: &[&str] = &[
    "box",
    "cube",
    "rounded_box",
    "rbox",
    "cyl",
    "cylinder",
    "cone",
    "sphere",
    "torus",
    "text3d",
    "text",
    "extrude",
    "extrude2d",
    "gear",
    "thread",
    "arc_tube",
    "bezier",
    "revolve",
    "pipe",
    "sweep",
    "loft",
    "load",
    "hull",
    "add",
    "union",
    "cut",
    "sub",
    "diff",
    "intersect",
    "and",
    "shell",
    "hollow",
    "simplify",
    "decimate",
    "deform",
    "bisect",
    "units",
    "range",
    "move",
    "translate",
    "at",
    "rotate",
    "rot",
    "scale",
    "mirror",
    "on",
    "align",
    "ground",
    "pattern_linear",
    "pattern_grid",
    "pattern_radial",
    "mat",
    "material",
    "section",
    "clearance",
    "grounded",
    "watertight",
    "intersects",
    "vol",
    "vol_cm3",
    "area",
    "tris",
    "genus",
    "size_x",
    "size_y",
    "size_z",
    "min_x",
    "max_x",
    "min_y",
    "max_y",
    "min_z",
    "max_z",
    "grid_points",
    "min",
    "max",
    "abs",
    "sqrt",
    "sin",
    "cos",
    "tan",
    "atan2",
    "deg",
    "rad",
    "floor",
    "ceil",
    "round",
    "clamp",
];

fn levenshtein(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, &ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, &cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

fn did_you_mean<'a>(name: &str, macros: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    KNOWN_FUNCS
        .iter()
        .copied()
        .chain(macros)
        .filter_map(|cand| {
            let d = levenshtein(name, cand);
            (d <= 2).then_some((d, cand))
        })
        .min_by_key(|(d, _)| *d)
        .map(|(_, cand)| cand)
}

fn vals_eq(a: &Val, b: &Val) -> bool {
    match (a, b) {
        (Val::Number(x), Val::Number(y)) => (x - y).abs() < 1e-9,
        (Val::Str(x), Val::Str(y)) => x == y,
        (Val::Bool(x), Val::Bool(y)) => x == y,
        _ => false,
    }
}

fn req_solid<'a>(pos: &'a [Val], idx: usize, ctx: &str) -> Result<&'a Solid, String> {
    pos.get(idx)
        .ok_or_else(|| format!("{}: missing solid argument #{}", ctx, idx + 1))?
        .as_solid(ctx)
}

fn get_num(
    pos: &[Val],
    kw: &HashMap<String, Val>,
    idx: usize,
    names: &[&str],
    ctx: &str,
) -> Result<f64, String> {
    for &n in names {
        if let Some(v) = kw.get(n) {
            return v.as_f64(ctx);
        }
    }
    if let Some(v) = pos.get(idx) {
        return v.as_f64(ctx);
    }
    Err(format!("{}: missing numeric argument #{}", ctx, idx + 1))
}

fn get_opt_num(pos: &[Val], kw: &HashMap<String, Val>, idx: usize, names: &[&str]) -> Option<f64> {
    for &n in names {
        if let Some(Val::Number(v)) = kw.get(n) {
            return Some(*v);
        }
    }
    if let Some(Val::Number(v)) = pos.get(idx) {
        return Some(*v);
    }
    None
}

fn extract_at_points(val: &Val, ctx: &str) -> Result<Vec<[f64; 3]>, String> {
    match val {
        Val::List(items) if !items.is_empty() => {
            if matches!(items[0], Val::Number(_)) {
                Ok(vec![val.as_vec3(ctx)?])
            } else {
                items.iter().map(|it| it.as_vec3(ctx)).collect()
            }
        }
        Val::List(_) => Ok(Vec::new()),
        _ => Err(format!("{}: `at=` must be a point or list of points", ctx)),
    }
}
