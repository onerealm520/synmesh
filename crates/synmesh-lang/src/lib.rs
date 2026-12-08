pub mod ast;
pub mod eval;
pub mod gbnf;
pub mod lexer;
pub mod parser;

pub use gbnf::{COMPACT_SPEC, GBNF_GRAMMAR};
use synmesh_core::Scene;
use serde_json::{Map as JsonMap, Value as JsonValue};

/// Parse and evaluate a SynMesh-Pipe DSL script with optional JSON parameter overrides.
pub fn eval_script(
    src: &str,
    overrides: Option<&JsonMap<String, JsonValue>>,
    strict: bool,
) -> Result<Scene, String> {
    let tokens = lexer::tokenize(src)?;
    let mut parser = parser::Parser::new(tokens);
    let program = parser.parse_program()?;
    let evaluator = eval::Evaluator::new(overrides, strict);
    evaluator.eval_program(&program)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_params_and_json_overrides() {
        let src = r#"
            param width = 100 [40..300 step 5] "Width" "mm"
            param finish = "clear_acrylic" ["clear_acrylic", "matte_black"] "Finish"
            part base = box(width, 60, 10) | ground() | mat("matte_black")
            part hood = box(width - 4, 56, 40) | shell(3, 3) | on(base) | mat(finish)
            metric est_usd = vol_cm3(hood) * 0.1 + 5.0
            section(base, 5.0)
            clearance(base, hood)
        "#;

        let ov = json!({"width": 160, "finish": "matte_black"})
            .as_object()
            .unwrap()
            .clone();
        let scene = eval_script(src, Some(&ov), true).expect("eval failed");
        assert_eq!(scene.parts.len(), 2);
        assert_eq!(scene.parts[0].name, "base");
        assert!((scene.parts[0].bbox().size()[0] - 160.0).abs() < 1e-3);
        assert!((scene.parts[1].bbox().min[2] - 10.0).abs() < 1e-3);
        assert_eq!(scene.parts[1].material.name, "matte_black");
        assert!(scene.metrics.contains_key("est_usd"));
        assert_eq!(scene.sections.len(), 1);
        assert_eq!(scene.clearances.len(), 1);

        let schema = scene.params_json_schema();
        assert_eq!(schema["properties"]["width"]["minimum"], 40.0);
        assert_eq!(schema["properties"]["finish"]["enum"][0], "clear_acrylic");
    }

    #[test]
    fn test_batch_cut_grid() {
        let src = r#"
            let holes = cyl(2.0, 20.0, segs=16) | pattern_grid(10, 10, 8.0, 8.0)
            part plate = box(100, 100, 6) | cut(holes) | ground()
        "#;
        let scene = eval_script(src, None, true).expect("grid cut failed");
        assert_eq!(scene.parts.len(), 1);
        assert!(scene.parts[0].is_watertight());
        assert_eq!(scene.parts[0].genus(), 100);
    }

    #[test]
    fn test_logical_ops_pipe_and_loft() {
        let src = r#"
            param w = 80 [40..120]
            param enabled = true
            let ok = w >= 60 and enabled and not false
            part handle = pipe([(0,0,0), (0,0,20), (15,0,20)], r=3.0, segs=16)
            part body = if ok then loft([(0, 16), (20, 12), (40, 20)], segs=24) | shell(2.0, 3.0) else cube(10)
            metric is_ok = if ok or false then 1.0 else 0.0
        "#;
        let scene = eval_script(src, None, true).expect("pipe/loft/logic failed");
        assert_eq!(scene.parts.len(), 2);
        assert!(scene.parts[0].is_watertight());
        assert!(scene.parts[1].is_watertight());
        assert_eq!(scene.metrics.get("is_ok"), Some(&1.0));
    }

    #[test]
    fn test_strict_out_of_range_param_fails() {
        let src = r#"param w = 100 [50..200]
part b = cube(w)"#;
        let ov = json!({"w": 999}).as_object().unwrap().clone();
        assert!(eval_script(src, Some(&ov), true).is_err());
    }

    #[test]
    fn test_def_macro_list_comp_gear_thread_bezier() {
        let src = r#"
            def ring(n, r, z=0) = [(r * cos(360.0 * i / n), r * sin(360.0 * i / n), z) for i in range(n)]
            part wheel = gear(16, module=2.0, h=8.0, bore=4.0)
              | cut(cyl(2.0, 12.0, segs=16), at=ring(4, 10.0, 0.0))
              | ground()
            part bolt = thread(4.0, 5.2, 2.0, 4.0, segs=24) | move(40, 0, 0) | ground()
            part curve_pipe = pipe(bezier([(0,0,0), (0,10,15), (15,10,20)], segs=12), r=2.0, segs=12)
        "#;
        let scene = eval_script(src, None, true).expect("macro/list-comp/gear/thread/bezier failed");
        assert_eq!(scene.parts.len(), 3);
        for p in &scene.parts {
            assert!(p.is_watertight(), "part '{}' not watertight", p.name);
        }
    }

    #[test]
    fn test_assert_spatial_contracts_and_typo_hints() {
        let ok_src = r#"
            part base = box(40, 40, 10) | ground()
            part cap = box(30, 30, 6) | move(0, 0, 14)
            assert clearance(base, cap) >= 0.5
            assert grounded(base)
            assert watertight(base)
            assert not intersects(base, cap)
        "#;
        let scene = eval_script(ok_src, None, true).expect("valid spatial contracts should pass");
        assert_eq!(scene.parts.len(), 2);

        let fail_gap = r#"
            part a = box(20, 20, 10) | ground()
            part b = box(20, 20, 10) | move(0, 0, 11)
            assert clearance(a, b) >= 5.0 "too tight"
        "#;
        let err_gap = eval_script(fail_gap, None, true).err().expect("must fail assert");
        assert!(err_gap.contains("assertion failed"), "got: {}", err_gap);
        assert!(err_gap.contains("too tight"), "got: {}", err_gap);
        assert!(err_gap.contains("delta"), "got: {}", err_gap);

        let fail_ground = r#"
            part floating = box(10, 10, 10) | move(0, 0, 20)
            assert grounded(floating)
        "#;
        let err_g = eval_script(fail_ground, None, true).err().expect("must fail grounded");
        assert!(err_g.contains("assertion failed"), "got: {}", err_g);

        let typo_src = r#"part b = rounded_bx(10, 10, 10)"#;
        let err_typo = eval_script(typo_src, None, true).err().expect("must fail typo");
        assert!(
            err_typo.contains("did you mean 'rounded_box'"),
            "got: {}",
            err_typo
        );
    }
}
