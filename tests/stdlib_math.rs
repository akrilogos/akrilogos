#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::{fmt::Write, fs, process::Command};

#[test]
fn rejects_float_literals_that_overflow_their_type() {
    let diagnostics = akrilogos::check_source("fn value() -> f32 { return 1e40f32; }");
    assert_eq!(diagnostics.items.len(), 1);
    assert_eq!(diagnostics.items[0].code, "T001");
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
    if signbit_{ty}(copy(zero)) {{}} else {{ return false; }}
    if signbit_{ty}(abs_{ty}(copy(zero))) {{ return false; }} else {{}}
    if signbit_{ty}(trunc_{ty}(-0.8{ty})) {{}} else {{ return false; }}
    if eq_{ty}(copy(zero), 0.0{ty}) {{}} else {{ return false; }}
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
                "    let case_{case_number}: {ty} = {operation}_{ty}({arguments});\n    if lt_{ty}({lower:e}{ty}, copy(case_{case_number})) {{}} else {{ return {case_number}u32; }}\n    if lt_{ty}(copy(case_{case_number}), {upper:e}{ty}) {{}} else {{ return {case_number}u32; }}"
            )
            .unwrap();
        }
    }
    functions.push_str(
        "enum Number { Value(f32) }
fn constant(comptime value: f32) -> f32 { return copy(value); }
fn identity[T: Copy](value: T) -> T { return copy(value); }
fn float_payload() -> bool effects(foreign) {
    match Number::Value(identity[f32](constant(comptime -0.0f32))) {
        Number::Value(value) { return signbit_f32(copy(value)); }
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
    for (ty, suffix, maximum) in [
        ("u8", "U8", u8::MAX as u64),
        ("u16", "U16", u16::MAX as u64),
        ("u32", "U32", u32::MAX as u64),
        ("u64", "U64", u64::MAX),
        ("usize", "Usize", usize::MAX as u64),
    ] {
        let checked = format!("Checked{suffix}");
        let division = format!("Division{suffix}");
        let highest_power = maximum / 2 + 1;
        let max_root = maximum.isqrt();
        writeln!(imports, "use std::math::{checked};").unwrap();
        writeln!(imports, "use std::math::{division};").unwrap();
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
                        format!("if eq_{ty}(copy(value), {expected}{ty}) {{}} else {{ return {failure}u32; }}"),
                        format!("return {failure}u32;"),
                    ),
                    None => (format!("return {failure}u32;"), String::new()),
                };
                writeln!(body, "    match {operation}_{ty}({arguments}) {{\n        {checked}::Value(value) {{ {value} }}\n        {checked}::Overflow {{ {overflow} }}\n    }}").unwrap();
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
                    |v| format!("if eq_{ty}(copy(value), {v}{ty}) {{}} else {{ {fail} }}"),
                );
                let zero = if b == 0 { "" } else { &fail };
                writeln!(body, "    match {operation}_{ty}({a}{ty}, {b}{ty}) {{\n        {division}::Value(value) {{ {value} }}\n        {division}::DivisionByZero {{ {zero} }}\n        {division}::UnexpectedRemainder {{ {fail} }}\n    }}").unwrap();
            }
        }
        failure += 1;
        writeln!(body, "    match div_exact_{ty}(5{ty}, 2{ty}) {{\n        {division}::Value(value) {{ return {failure}u32; }}\n        {division}::DivisionByZero {{ return {failure}u32; }}\n        {division}::UnexpectedRemainder {{}}\n    }}").unwrap();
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
        let built = Command::new(env!("CARGO_BIN_EXE_akrilogos"))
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
