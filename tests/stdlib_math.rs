#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::{fmt::Write, fs, process::Command};

#[test]
fn documented_math_example_builds_and_runs() {
    let source = include_str!("../examples/math.ak").replace("\r\n", "\n");
    let guide = include_str!("../docs/guide-zh.md").replace("\r\n", "\n");
    assert!(guide.contains(&source));
    assert_eq!(akrilogos::format_source(&source).unwrap(), source);
    if Command::new("clang").arg("--version").output().is_ok() {
        run_math_program("guide", &source);
    }
}

#[test]
fn rejects_float_literals_that_overflow_their_type() {
    let diagnostics = akrilogos::check_source("fn value() -> f32 { return 1e40f32; }");
    assert_eq!(diagnostics.items.len(), 1);
    assert_eq!(diagnostics.items[0].code, "T001");
}

#[test]
fn arithmetic_operators_execute_for_scalars_vectors_and_matrices() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let source = r#"
struct Vec2 { x: f32, y: f32 }
struct Matrix2 { m00: f32, m01: f32, m10: f32, m11: f32 }

fn dot2(a: Vec2, b: Vec2) -> f32 { return a.x * b.x + a.y * b.y; }

fn main() -> u32 {
    let a = Vec2 { x: 2.0f32, y: 3.0f32 };
    let b = Vec2 { x: 5.0f32, y: 7.0f32 };
    let vector = -a + b * 2.0f32 + 1.0f32;
    if vector.x == 9.0f32 and vector.y == 12.0f32 {} else { return 1u32; }
    let reverse = 10.0f32 - vector;
    if reverse.x == 1.0f32 and reverse.y == -2.0f32 {} else { return 2u32; }
    if dot2(a, b) == 31.0f32 {} else { return 3u32; }

    let left = Matrix2 { m00: 1.0f32, m01: 2.0f32, m10: 3.0f32, m11: 4.0f32 };
    let right = Matrix2 { m00: 5.0f32, m01: 6.0f32, m10: 7.0f32, m11: 8.0f32 };
    let product = left @ right;
    if product.m00 == 19.0f32 and product.m01 == 22.0f32 and product.m10 == 43.0f32 and product.m11 == 50.0f32 {} else { return 4u32; }
    if 2u8 + 3u8 * 4u8 == 14u8 and -1u8 == 255u8 {} else { return 5u32; }
    if (2 * a - 1).y != 5 or (12 / a).x != 6 { return 6; }
    let half: f64 = 1 / 2;
    if half != 0.5f64 or -2 * half != -1 { return 7; }
    if a != -(-a) or a == b or product != left @ right { return 8; }
    if (a + b) == Vec2 { x: 7, y: 11 } { return 9; }
    let unusual = Vec2 { x: 1, y: 0f32 / 0f32 };
    if unusual == unusual or !(unusual != unusual) { return 10; }
    return 0u32;
}
"#;
    run_math_program("operators", source);
}

#[test]
fn generic_math_preserves_operand_order_width_and_matrix_coordinates() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let source = r#"
struct Vec[T: Numeric] { y: T, x: T }
struct Matrix[T: Numeric] { m11: T, m01: T, m00: T, m10: T }

fn inc[T: Integer](x: T) -> T { return x + 1; }
fn twice[T: Float](x: T) -> T { return 2 * x; }
fn combine[T: Numeric](a: Vec[T], b: Vec[T], scale: T) -> Vec[T] {
    return scale * a + b;
}
fn product[T: Numeric](a: Matrix[T], b: Matrix[T]) -> Matrix[T] {
    return a @ b;
}
fn apply[T: Numeric](m: Matrix[T], v: Vec[T]) -> Vec[T] {
    return m @ v + v;
}
fn same[T: Numeric](a: Vec[T], b: Vec[T]) -> bool { return a == b; }
fn scaled_literal() -> Vec[f32] { return 2 * Vec { x: 1, y: 3 }; }
fn main() -> u32 {
    let a = Vec[u8] { x: 2, y: 4 };
    let b = Vec[u8] { x: 3, y: 5 };
    let c = combine(a, b, 4u8);
    if c.x != 11 or c.y != 21 { return 1; }
    if (4u8 * a + b).x != c.x or (24 / a - b).y != 1 { return 2; }
    if (2 - a).y != 254 or (-a * b).x != 250 { return 3; }
    if inc(255u8) != 0 or inc(65535u16) != 0 { return 4; }
    let left = Matrix[u16] { m00: 1, m01: 2, m10: 3, m11: 4 };
    let right = Matrix[u16] { m00: 5, m01: 6, m10: 7, m11: 8 };
    let m = product(left, right);
    if m.m00 != 19 or m.m01 != 22 or m.m10 != 43 or m.m11 != 50 { return 5; }
    if (left * right).m10 != 21 or (right @ left).m10 != 31 { return 6; }
    let values = [m.m00, m.m11];
    let i = 1u32;
    if m.m00 < values[i] {} else { return 7; }
    if 24u16 / 4 / 2 != 3 or 24u16 - 4 - 2 != 18 { return 8; }
    if twice(0.5f32) != 1 or twice(1.5f64) != 3 { return 9; }
    if !same(a, b - 1) or same(a, b) { return 10; }
    if a + Vec { x: 1, y: 1 } != b or Vec { x: 1, y: 1 } + a != b { return 11; }
    if scaled_literal() != Vec { x: 2, y: 6 } { return 12; }
    if 0.5f32 * Vec { x: 4, y: 12 } != scaled_literal() { return 13; }
    let v = Vec[u16] { x: 2, y: 3 };
    if apply(left, v) != Vec { x: 10, y: 21 } { return 14; }
    if v @ left != Vec { x: 11, y: 16 } { return 15; }
    if (left @ right) @ v != left @ (right @ v) { return 16; }
    let base = Vec[f32] { x: 2, y: 4 };
    if base + 2 * Vec { x: 1, y: 2 } != 2 * base { return 17; }
    if (Vec { x: 1, y: 2 } * 2) + base != 2 * base { return 18; }
    if -Vec { x: 1, y: 2 } + base != base / 2 { return 19; }
    return 0;
}
"#;
    run_math_program("generic-operators", source);
}

#[test]
fn matrix_products_use_every_coordinate_at_supported_sizes() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let mut declarations = String::new();
    let mut main = String::from("fn main() -> u32 {\n");
    for n in [1, 3, 10] {
        // Reverse field order and multiply by a column-reversing permutation.
        let mut fields = String::new();
        let mut input = String::new();
        let mut reverse = String::new();
        let mut expected = String::new();
        for row in (0..n).rev() {
            for col in (0..n).rev() {
                let name = format!("m{row}{col}");
                write!(fields, "{name}: u16, ").unwrap();
                write!(input, "{name}: {}, ", row * n + col).unwrap();
                write!(reverse, "{name}: {}, ", u8::from(row + col == n - 1)).unwrap();
                write!(expected, "{name}: {}, ", row * n + n - 1 - col).unwrap();
            }
        }
        writeln!(declarations, "struct M{n} {{ {fields} }}").unwrap();
        writeln!(
            main,
            "let product{n} = M{n} {{ {input} }} @ M{n} {{ {reverse} }};
             if product{n} != M{n} {{ {expected} }} {{ return {n}; }}"
        )
        .unwrap();
    }
    main.push_str("return 0;\n}");
    run_math_program("matrix-dimensions", &(declarations + &main));
}

#[test]
fn binary_operands_are_evaluated_once_in_order_and_survive_await() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let source = r#"
struct M { m00: u32, m01: u32, m10: u32, m11: u32 }
fn next['r](count: &'r mut u32) -> M {
    *count = *count + 1;
    return M { m00: *count, m01: 1, m10: 0, m11: 1 };
}
async fn pause(n: u32) -> u32 {
    yield;
    return n;
}
async fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    var count = 0;
    let product = next(borrow_mut(count)) @ next(borrow_mut(count));
    if count != 2 or product.m01 != 2 { return 1; }
    let scaled = product * start_task(allocator, pause(3), return 99).await;
    if scaled.m00 != 6 or scaled.m11 != 3 { return 2; }
    let difference = start_task(allocator, pause(10), return 99).await - start_task(allocator, pause(3), return 99).await;
    if difference != 7 { return 3; }
    return 0;
}
"#;
    run_math_program("operator-evaluation", source);
}

#[test]
fn arithmetic_operators_are_evaluated_in_comptime_arguments() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let source = r#"
fn const_u8(comptime value: u8) -> u8 { return value; }
fn const_u64(comptime value: u64) -> u64 { return value; }
fn const_f32(comptime value: f32) -> f32 { return value; }
fn const_bool(comptime value: bool) -> bool { return value; }

fn main() -> u32 {
    if const_u8(240u8 + 10u8) == 250u8 {} else { return 1u32; }
    if const_u64(4_294_967_296 + 5) == 4_294_967_301u64 {} else { return 2u32; }
    if const_f32(1.5f32 * 2.0f32) == 3.0f32 {} else { return 3u32; }
    if const_bool(0.0f32 / 0.0f32 != 0.0f32) {} else { return 4u32; }
    if const_bool(254 + 1u8 == 255) and const_bool(-1 == 255u8) {} else { return 5u32; }
    if const_bool(1 < 2 and 2 <= 2 and 3 > 2 and 3 >= 3) {} else { return 6u32; }
    if const_bool(true != false) and const_bool(false == !true) {} else { return 7u32; }
    if const_f32(1 / 2) != 0.5f32 or const_f32(-2) != -2f32 { return 8; }
    return 0u32;
}
"#;
    run_math_program("comptime-operators", source);

    let invalid = akrilogos::compile_source(
        "fn const_u32(comptime value: u32) -> u32 { return value; }\n\
         fn main() -> u32 { return const_u32(1u32 / 0u32); }",
        akrilogos::CompileMode::Executable,
    )
    .unwrap_err();
    assert_eq!(invalid.items.len(), 1);
    assert_eq!(invalid.items[0].code, "T002");
    let delayed = akrilogos::compile_source(
        "fn value(comptime n: u32) -> u32 { return n; }
         fn divide(comptime n: u32) -> u32 { return value(1 / n); }
         fn main() -> u32 { return divide(0); }",
        akrilogos::CompileMode::Executable,
    )
    .unwrap_err();
    assert_eq!(delayed.items[0].code, "T002");

    let directory = std::env::temp_dir().join(format!(
        "akrilogos-math-comptime-zero-{}",
        std::process::id()
    ));
    fs::create_dir(&directory).unwrap();
    fs::write(
        directory.join("main.ak"),
        "fn const_u32(comptime value: u32) -> u32 { return value; }\n\
         fn main() -> u32 { return const_u32(1u32 / 0u32); }",
    )
    .unwrap();
    for _ in 0..2 {
        let built = Command::new(env!("CARGO_BIN_EXE_ak"))
            .current_dir(&directory)
            .args(["build", "main.ak", "-o", "program"])
            .output()
            .unwrap();
        assert!(!built.status.success());
        let stderr = String::from_utf8_lossy(&built.stderr);
        assert!(stderr.contains("T002"), "{stderr}");
        assert!(!stderr.contains("panicked"), "{stderr}");
    }
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn standard_vector_and_matrix_modules_use_compact_expressions() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let source = r#"
use std::vec::Vec3f32;
use std::vec::vec2;
use std::vec::vec3;
use std::vec::vec4;
use std::vec::dot2;
use std::vec::dot3;
use std::vec::dot4;
use std::vec::cross3;
use std::vec::lerp3;
use std::vec::normalize3;
use std::matrix::Matrix2f32;
use std::matrix::matrix2;
use std::matrix::matrix2_mul;

fn main() -> u32 effects(foreign) {
    let a: Vec3f32 = vec3(1.0f32, 2.0f32, 3.0f32);
    let b: Vec3f32 = vec3(4.0f32, 5.0f32, 6.0f32);
    let middle = lerp3(a, b, 0.5f32);
    if middle.x == 2.5f32 and middle.y == 3.5f32 and middle.z == 4.5f32 {} else { return 1u32; }
    if dot3(a, b) == 32.0f32 {} else { return 2u32; }
    let perpendicular = cross3(a, b);
    if perpendicular.x == -3.0f32 and perpendicular.y == 6.0f32 and perpendicular.z == -3.0f32 {} else { return 3u32; }
    let zero = normalize3(vec3(0.0f32, 0.0f32, 0.0f32));
    if zero.x == 0.0f32 and zero.y == 0.0f32 and zero.z == 0.0f32 {} else { return 4u32; }

    let left: Matrix2f32 = matrix2(1.0f32, 2.0f32, 3.0f32, 4.0f32);
    let right = matrix2(5.0f32, 6.0f32, 7.0f32, 8.0f32);
    let product = matrix2_mul(left, right);
    if product.m00 == 19.0f32 and product.m01 == 22.0f32 and product.m10 == 43.0f32 and product.m11 == 50.0f32 {} else { return 5u32; }
    let unit_x = normalize3(vec3(5.0f32, 0.0f32, 0.0f32));
    if unit_x.x != 1.0f32 or unit_x.y != 0.0f32 or unit_x.z != 0.0f32 { return 6; }
    let v2 = vec2(3.0f32, 4.0f32);
    let v4 = vec4(1.0f32, 2.0f32, 3.0f32, 4.0f32);
    if dot2(v2, v2) != 25.0f32 or dot4(v4, v4) != 30.0f32 { return 7; }
    if left @ v2 != vec2(11, 25) or v2 @ left != vec2(15, 22) { return 8; }
    return 0u32;
}
"#;
    run_math_program("stdlib-operators", source);
    let math = source
        .replace("std::vec::", "std::math::")
        .replace("std::matrix::", "std::math::");
    run_math_program("stdlib-math-operators", &math);
}

#[test]
fn comparisons_follow_ieee_nan_rules_and_integer_division_traps() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let source = r#"
fn main() -> u32 {
    let nan: f32 = 0.0f32 / 0.0f32;
    if nan != nan {} else { return 1u32; }
    if nan == nan { return 2u32; } else {}
    if nan < 0.0f32 { return 3u32; } else {}
    let infinity = 1.0f32 / 0.0f32;
    if infinity > 0.0f32 {} else { return 4u32; }
    return 0u32;
}
"#;
    run_math_program("operator-nan", source);

    let directory =
        std::env::temp_dir().join(format!("akrilogos-math-div-zero-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(
        directory.join("main.ak"),
        "fn main() -> u32 { return 1u32 / 0u32; }",
    )
    .unwrap();
    let built = Command::new(env!("CARGO_BIN_EXE_ak"))
        .current_dir(&directory)
        .args(["build", "main.ak", "-o", "program"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    assert!(!Command::new(directory.join("program"))
        .status()
        .unwrap()
        .success());
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn float_math_uses_typed_literals_and_links_libm() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }

    let cases = [
        ("abs", "-2.5", "2.5"),
        ("clamp", "3.5, -1.0, 2.5", "2.5"),
        ("clamp", "-3.5, -1.0, 2.5", "-1.0"),
        ("clamp", "1.5, 2.5, -1.0", "2.5"),
        ("round", "2.5", "3.0"),
        ("round", "-2.5", "-3.0"),
        ("ceil", "-2.9", "-2.0"),
        ("floor", "-2.1", "-3.0"),
        ("trunc", "-2.9", "-2.0"),
        ("sqrt", "9.0", "3.0"),
        ("sin", "0.5235987755982988", "0.5"),
        ("cos", "1.0471975511965976", "0.5"),
        ("tan", "0.7853981633974483", "1.0"),
        ("asin", "0.5", "0.5235987755982988"),
        ("acos", "0.5", "1.0471975511965976"),
        ("atan", "1.0", "0.7853981633974483"),
        ("atan2", "1.0, -1.0", "2.356194490192345"),
        ("sinh", "-0.0", "0.0"),
        ("cosh", "0.0", "1.0"),
        ("tanh", "0.0", "0.0"),
        ("exp", "1.0", "2.718281828459045"),
        ("exp2", "3.0", "8.0"),
        ("expm1", "0.0", "0.0"),
        ("pow", "2.0, -2.0", "0.25"),
        ("ln", "2.718281828459045", "1.0"),
        ("log2", "8.0", "3.0"),
        ("log10", "1e3", "3.0"),
        ("log1p", "0.0", "0.0"),
        ("log", "3.0, 81.0", "4.0"),
    ];
    let mut imports = std::collections::BTreeSet::new();
    let mut functions = String::new();
    let mut main = String::from("fn main() -> u32 effects(foreign) {\n");
    let mut case_number = 0;
    for (ty, tolerance) in [("f32", 1e-6), ("f64", 1e-13)] {
        for name in ["eq", "lt", "is_nan", "is_inf", "signbit"] {
            imports.insert(format!("use std::math::{name}_{ty};"));
        }
        writeln!(main, "    if check_{ty}() {{}} else {{ return 100u32; }}").unwrap();
        writeln!(
            functions,
            "fn check_{ty}() -> bool effects(foreign) {{
    let zero: {ty} = -0.0{ty};
    if signbit_{ty}(zero) {{}} else {{ return false; }}
    if signbit_{ty}(abs_{ty}(zero)) {{ return false; }} else {{}}
    if signbit_{ty}(trunc_{ty}(-0.8{ty})) {{}} else {{ return false; }}
    if eq_{ty}(zero, 0.0{ty}) {{}} else {{ return false; }}
    if is_inf_{ty}(ln_{ty}(0.0{ty})) {{}} else {{ return false; }}
    if is_nan_{ty}(ln_{ty}(-1.0{ty})) {{}} else {{ return false; }}
    if is_nan_{ty}(log_{ty}(1.0{ty}, 2.0{ty})) {{}} else {{ return false; }}
    return is_nan_{ty}(clamp_{ty}(sqrt_{ty}(-1.0{ty}), 0.0{ty}, 1.0{ty}));
}}"
        )
        .unwrap();
        for (operation, arguments, result) in cases {
            imports.insert(format!("use std::math::{operation}_{ty};"));
            case_number += 1;
            let arguments = arguments
                .split(", ")
                .map(|number| format!("{number}{ty}"))
                .collect::<Vec<_>>()
                .join(", ");
            let expected: f64 = result.parse().unwrap();
            let (lower, upper) = (expected - tolerance, expected + tolerance);
            writeln!(
                main,
                "    let case_{case_number}: {ty} = {operation}_{ty}({arguments});\n    if lt_{ty}({lower:e}{ty}, case_{case_number}) {{}} else {{ return {case_number}u32; }}\n    if lt_{ty}(case_{case_number}, {upper:e}{ty}) {{}} else {{ return {case_number}u32; }}"
            )
            .unwrap();
        }
    }
    functions.push_str(
        "enum Number { Value(f32) }
fn constant(comptime value: f32) -> f32 { return value; }
fn identity[T: Copy](value: T) -> T { return value; }
fn float_payload() -> bool effects(foreign) {
    match Number::Value(identity(constant(-0.0f32))) {
        .Value(value) { return signbit_f32(value); }
    }
}\n",
    );
    main.push_str("    if float_payload() { return 0u32; } else { return 101u32; }\n}\n");
    let source = imports.into_iter().collect::<Vec<_>>().join("\n") + "\n" + &functions + &main;
    run_math_program("float", &source);
}

#[test]
fn math_handles_unsigned_boundaries_in_native_builds() {
    if let Err(error) = Command::new("clang").arg("--version").output() {
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
        return;
    }

    let mut imports = String::new();
    let mut body = String::from("fn main() -> u32 {\n");
    let mut failure = 0;
    for (ty, maximum) in [
        ("u8", u8::MAX as u64),
        ("u16", u16::MAX as u64),
        ("u32", u32::MAX as u64),
        ("u64", u64::MAX),
        ("usize", usize::MAX as u64),
    ] {
        let highest_power = maximum / 2 + 1;
        let max_root = maximum.isqrt();
        writeln!(imports, "use std::num::eq_{ty};").unwrap();

        for (operation, cases) in [
            (
                "clamp",
                vec![
                    (vec![1, 3, 5], 3),
                    (vec![7, 3, 5], 5),
                    (vec![4, 3, 5], 4),
                    (vec![4, 5, 3], 5),
                ],
            ),
            (
                "gcd",
                vec![
                    (vec![84, 120], 12),
                    (vec![0, 0], 0),
                    (vec![0, maximum], maximum),
                ],
            ),
            (
                "sqrt",
                vec![
                    (vec![maximum], max_root),
                    (vec![max_root * max_root - 1], max_root - 1),
                    (vec![0], 0),
                ],
            ),
            (
                "floor_power_of_two",
                vec![(vec![maximum], highest_power), (vec![0], 0)],
            ),
        ] {
            writeln!(imports, "use std::math::{operation}_{ty};").unwrap();
            for (values, expected) in cases {
                failure += 1;
                let arguments = values
                    .iter()
                    .map(|value| format!("{value}{ty}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                writeln!(
                    body,
                    "    if eq_{ty}({operation}_{ty}({arguments}), {expected}{ty}) {{}} else {{ return {failure}u32; }}"
                ).unwrap();
            }
        }

        writeln!(imports, "use std::math::is_power_of_two_{ty};").unwrap();
        for (input, expected) in [
            (0, false),
            (1, true),
            (highest_power, true),
            (maximum, false),
        ] {
            failure += 1;
            let fail = format!("return {failure}u32;");
            let (yes, no) = if expected {
                ("", fail.as_str())
            } else {
                (fail.as_str(), "")
            };
            writeln!(
                body,
                "    if is_power_of_two_{ty}({input}{ty}) {{ {yes} }} else {{ {no} }}"
            )
            .unwrap();
        }

        for (operation, cases) in [
            (
                "checked_add",
                vec![(maximum, 0, Some(maximum)), (maximum, 1, None)],
            ),
            (
                "checked_sub",
                vec![(maximum, maximum, Some(0)), (0, 1, None)],
            ),
            (
                "checked_mul",
                vec![(maximum, 1, Some(maximum)), (maximum, 2, None)],
            ),
            (
                "lcm",
                vec![
                    (maximum, maximum, Some(maximum)),
                    (maximum, maximum - 1, None),
                    (0, 0, Some(0)),
                    (0, maximum, Some(0)),
                ],
            ),
            (
                "powi",
                vec![
                    (0, 0, Some(1)),
                    (0, maximum, Some(0)),
                    (maximum, 1, Some(maximum)),
                    (2, maximum, None),
                    (3, 4, Some(81)),
                ],
            ),
            (
                "ceil_power_of_two",
                vec![
                    (0, 0, Some(1)),
                    (highest_power, 0, Some(highest_power)),
                    (highest_power + 1, 0, None),
                ],
            ),
        ] {
            writeln!(imports, "use std::math::{operation}_{ty};").unwrap();
            for (left, right, expected) in cases {
                failure += 1;
                let arguments = if operation == "ceil_power_of_two" {
                    format!("{left}{ty}")
                } else {
                    format!("{left}{ty}, {right}{ty}")
                };
                let (value, overflow) = match expected {
                    Some(expected) => (
                        format!("if eq_{ty}(value, {expected}{ty}) {{}} else {{ return {failure}u32; }}"),
                        format!("return {failure}u32;"),
                    ),
                    None => (format!("return {failure}u32;"), String::new()),
                };
                writeln!(body, "    match {operation}_{ty}({arguments}) {{\n        .Value(value) {{ {value} }}\n        .Overflow {{ {overflow} }}\n    }}").unwrap();
            }
        }

        for (operation, numerator, denominator, expected) in [
            ("div_trunc", maximum, 2, Some(maximum / 2)),
            ("div_ceil", maximum, 2, Some(highest_power)),
            ("div_exact", maximum, 1, Some(maximum)),
            ("rem", maximum, 2, Some(1)),
        ] {
            writeln!(imports, "use std::math::{operation}_{ty};").unwrap();
            for (a, b, result) in [(numerator, denominator, expected), (0, 0, None)] {
                failure += 1;
                let fail = format!("return {failure}u32;");
                let value = result.map_or_else(
                    || fail.clone(),
                    |v| format!("if eq_{ty}(value, {v}{ty}) {{}} else {{ {fail} }}"),
                );
                let zero = if b == 0 { "" } else { &fail };
                writeln!(body, "    match {operation}_{ty}({a}{ty}, {b}{ty}) {{\n        .Value(value) {{ {value} }}\n        .DivisionByZero {{ {zero} }}\n        .UnexpectedRemainder {{ {fail} }}\n    }}").unwrap();
            }
        }
        failure += 1;
        writeln!(body, "    match div_exact_{ty}(5{ty}, 2{ty}) {{\n        .Value(value) {{ return {failure}u32; }}\n        .DivisionByZero {{ return {failure}u32; }}\n        .UnexpectedRemainder {{}}\n    }}").unwrap();
    }
    assert!(failure < 256);
    body.push_str("    return 0u32;\n}\n");

    run_math_program("unsigned", &(imports + &body));
}

fn run_math_program(name: &str, source: &str) {
    let directory =
        std::env::temp_dir().join(format!("akrilogos-math-{name}-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("main.ak"), source).unwrap();

    for flags in [&[][..], &["--release"][..]] {
        let built = Command::new(env!("CARGO_BIN_EXE_ak"))
            .current_dir(&directory)
            .args(["build", "main.ak", "-o", "program"])
            .args(flags)
            .output()
            .unwrap();
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let result = Command::new(directory.join("program")).status().unwrap();
        assert!(
            result.success(),
            "math case failed with {result} in {flags:?}"
        );
    }
    fs::remove_dir_all(directory).unwrap();
}
