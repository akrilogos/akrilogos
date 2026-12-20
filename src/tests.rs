use crate::{check_source, check_source_with_options, format_source, CheckOptions, UsizeWidth};

fn accept(source: &str) {
    let diagnostics = check_source_with_options(source, &options());
    assert!(diagnostics.is_empty(), "{source}\n{:#?}", diagnostics.items);
}

fn reject(source: &str, code: &str, primary: &str) {
    let diagnostics = check_source_with_options(source, &options());
    assert!(
        diagnostics.items.iter().any(|diagnostic| {
            diagnostic.code == code
                && &source[diagnostic.span.start..diagnostic.span.end] == primary
        }),
        "{source}\nexpected {code} at {primary:?}, found {:#?}",
        diagnostics.items
    );
}

fn options() -> CheckOptions {
    CheckOptions {
        usize_bits: UsizeWidth::Bits32,
        resource_types: ["Item".into()].into(),
    }
}

#[test]
fn checks_user_structs_fixed_arrays_and_place_projections() {
    accept(
        "struct Point { x: u32, y: u32 }\
         struct Mesh { origin: Point, points: Point[3] }\
         fn duplicate[T: Copy](value: T) -> T { return value; }\
         fn replace(point: Point) -> Point { var result = point; result.x = 7; return result; }\
         fn read(mesh: Mesh, index: u32) -> u32 { return mesh.points[index].y; }\
         fn identity(point: Point) -> Point { return duplicate(point); }",
    );
    accept("struct Empty {} fn make() -> Empty { return Empty {}; } fn f() -> u32 { let values: u32[0] = []; return 0u32; }");
    reject(
        "struct Point { x: u32, x: u64 } fn f() -> unit { return unit; }",
        "N001",
        "x: u64",
    );
    reject(
        "struct Node { next: Node } fn f(node: Node) -> unit { return unit; }",
        "T001",
        "next: Node",
    );
    reject(
        "struct Point { x: u32 } fn f() -> u32 { let point = Point { x: 1 }; return point.z; }",
        "T001",
        "point.z",
    );
    reject(
        "fn f() -> u32 { let values: u32[2] = [1, 2]; return values[2]; }",
        "T001",
        "2",
    );
    reject(
        "fn f() -> u32 { let values: u32[2] = [1, 2, 3]; return 0u32; }",
        "T001",
        "[1, 2, 3]",
    );
}

#[test]
fn tracks_struct_fields_and_fixed_array_element_ownership() {
    accept(
        "struct Pair { left: own Item, right: own Item }\
         fn consume(item: own Item) -> unit { return consume(move(item)); }\
         fn take(pair: Pair) -> unit { consume(move(pair.left)); consume(move(pair.right)); return unit; }\
         fn array(items: own Item[2]) -> unit { consume(move(items[0])); consume(move(items[1])); return unit; }",
    );
    reject(
        "struct Pair { left: own Item, right: own Item }\
         fn consume(item: own Item) -> unit { return consume(move(item)); }\
         fn f(pair: Pair) -> unit { consume(move(pair.left)); consume(move(pair.left)); consume(move(pair.right)); return unit; }",
        "O001",
        "move(pair.left)",
    );
    reject(
        "fn consume(item: own Item) -> unit { return consume(move(item)); }\
         fn f(items: own Item[2], index: u32) -> unit { consume(move(items[index])); return unit; }",
        "O001",
        "move(items[index])",
    );
    reject(
        "struct Pair { left: own Item, right: own Item }\
         fn consume(item: own Item) -> unit { return consume(move(item)); }\
         fn f(pair: Pair, flag: bool) -> unit { if flag { consume(move(pair.left)); } consume(move(pair.right)); return unit; }",
        "O004",
        "}",
    );
    accept(
        "struct Pair { left: own Item, right: own Item }\
         fn consume(item: own Item) -> unit { return consume(move(item)); }\
         fn replace(pair: Pair, fresh: own Item) -> unit {\
             var current: Pair = move(pair);\
             consume(move(current.left));\
             current.left = move(fresh);\
             consume(move(current.left));\
             consume(move(current.right));\
             return unit;\
         }",
    );
}

#[test]
fn field_borrows_conflict_only_on_overlapping_places() {
    accept(
        "struct Pair { left: u32, right: u32 }\
         fn f() -> u32 {\
             var pair = Pair { left: 1, right: 2 };\
             region 'r {\
                 let left: &'r u32 = borrow['r](pair.left);\
                 pair.right = 3;\
                 return *left;\
             }\
         }",
    );
    reject(
        "struct Pair { left: u32, right: u32 }\
         fn f() -> u32 {\
             var pair = Pair { left: 1, right: 2 };\
             region 'r {\
                 let left: &'r u32 = borrow['r](pair.left);\
                 pair.left = 3;\
                 return *left;\
             }\
         }",
        "B002",
        "pair.left",
    );
    accept(
        "fn f() -> u32 {\
             var values: u32[2] = [1, 2];\
             region 'r {\
                 let first: &'r u32 = borrow['r](values[0]);\
                 values[1] = 3;\
                 return *first;\
             }\
         }",
    );
    reject(
        "fn f(index: u32) -> u32 {\
             var values: u32[2] = [1, 2];\
             region 'r {\
                 let first: &'r u32 = borrow['r](values[0]);\
                 values[index] = 3;\
                 return *first;\
             }\
         }",
        "B002",
        "values[index]",
    );
}

#[test]
fn lowers_user_structs_and_fixed_arrays_to_llvm_aggregates() {
    use crate::{compile_source, CompileMode};
    let ir = compile_source(
        "enum State { Ready, Count(u32) }\
         struct Point { x: u32, y: u32 }\
         struct Nested { states: State[2], points: Point[2][2] }\
         fn main() -> u32 {\
             let point = Point { x: 9, y: 2 };\
             let points: Point[2] = [point, Point { x: 4, y: 1 }];\
             let nested = Nested { states: [State::Ready, State::Count(7)], points: [points, points] };\
             let row = point.y - 1; return nested.points[row][0].x;\
         }",
        CompileMode::Executable,
    ).unwrap();
    assert!(ir.contains("%ak.struct."));
    assert!(ir.contains("[2 x %ak.struct."));
    assert!(ir.contains("[2 x { i32, i64 }]"));
    assert!(ir.contains("llvm.trap"));
}

#[test]
fn bounds_checks_arithmetic_indices_after_specialization() {
    use crate::{compile_source, CompileMode};
    for target in ["items", "[10u32, 20u32]"] {
        let source = format!(
            "fn get(comptime n: u32) -> u32 {{
                 let items = [10u32, 20u32];
                 return {target}[n + 1];
             }}
             fn main() -> u32 {{ return get(0); }}"
        );
        let ir = compile_source(&source, CompileMode::Executable).unwrap();
        assert!(!ir.contains("call void @llvm.trap()"), "{ir}");
        let invalid = source.replace("get(0)", "get(1)");
        reject(&invalid, "T001", "n + 1");
        let errors = compile_source(&invalid, CompileMode::Executable).unwrap_err();
        let error = &errors.items[0];
        assert_eq!(error.code, "T001");
        assert_eq!(&invalid[error.span.start..error.span.end], "n + 1");
    }
}

#[test]
fn lowers_generic_structs_with_inferred_and_explicit_arguments() {
    use crate::{compile_source, CompileMode};
    let ir = compile_source(
        "struct Box[T: Copy] { value: T }\
         fn read(boxed: Box[u32]) -> u32 { return boxed.value; }\
         fn main() -> u32 {\
             let small: Box[u32] = Box { value: 7 };\
             let large: Box[f64] = Box[f64] { value: 2.0f64 };\
             let items: Box[u32][2] = [Box { value: 1 }, Box[u32] { value: 2 }];\
             return read(small) + items[1].value;\
         }",
        CompileMode::Executable,
    )
    .unwrap();
    assert!(ir.contains("{ i32 }"), "{ir}");
    assert!(ir.contains("{ double }"), "{ir}");
    assert!(ir.contains("[2 x { i32 }]"), "{ir}");
}

#[test]
fn checks_and_lowers_generic_structs_through_specialized_functions() {
    let source = r#"
        struct Box[T: Copy] { value: T }
        struct Pair[T: Copy, U: Copy] { first: T, second: U }
        fn box_value[T: Copy](value: T) -> Box[T] {
            return Box[T] { value: value };
        }
        fn unbox[T: Copy](box: Box[T]) -> T { return box.value; }
        fn nested(value: u32) -> u32 {
            let pair: Pair[Box[u32], u32] = Pair[Box[u32], u32] {
                first: box_value(value),
                second: 7,
            };
            return unbox(pair.first) + pair.second;
        }
    "#;
    assert!(
        check_source(source).is_empty(),
        "{:#?}",
        check_source(source).items
    );
    let ir = crate::compile_source(source, crate::CompileMode::Module).unwrap();
    assert!(ir.contains("define internal { i32 } @ak."), "{ir}");
    assert!(ir.contains("getelementptr inbounds { i32 }"), "{ir}");
    for invalid in [
        "struct Box[T: Copy] { value: T } fn bad(value: Box) -> unit { return unit; }",
        "struct Box[T: Copy] { value: T } fn bad(value: Box[own Item]) -> unit { return unit; }",
    ] {
        assert!(
            crate::compile_source(invalid, crate::CompileMode::Module).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn checks_numeric_bounds_and_specializes_scalar_operations() {
    accept(
        "fn add[T: Numeric](left: T, right: T) -> T { return left + right; }\
         fn increment[T: Integer](value: T) -> T { return value + 1; }\
         fn scale[T: Float](value: T, amount: T) -> T { return value * amount; }\
         fn values() -> f32 { return add(1.5f32, 2.0f32) + scale(3.0f32, 2.0f32); }",
    );
    let source = "fn add[T: Numeric](left: T, right: T) -> T { return left + right; } fn main() -> u32 { return add(20u32, 22u32); }";
    let ir = crate::compile_source(source, crate::CompileMode::Executable).unwrap();
    assert!(ir.contains("add i32"), "{ir}");
    for (source, primary) in [
        ("fn add[T: Numeric](a: T, b: T) -> T { return a + b; } fn f() -> bool { return add(true, false); }", "true"),
        ("fn scale[T: Float](a: T, b: T) -> T { return a * b; } fn f() -> u32 { return scale(1u32, 2u32); }", "1u32"),
    ] {
        reject(source, "T001", primary);
    }
}

#[test]
fn statically_dispatches_trait_calls_in_generic_functions() {
    use crate::{compile_source, CompileMode};

    let source = "trait Identity { fn id(value: Self) -> Self; }
                  impl Identity for u32 { fn id(value: u32) -> u32 { return value; } }
                  fn forward[T: Identity](value: T) -> T { return Identity::id(move(value)); }
                  fn main() -> u32 { return forward(9u32); }";
    let ir = compile_source(source, CompileMode::Executable).unwrap();
    assert!(ir.contains("call i32 @ak."), "{ir}");
    assert!(!ir.contains("vtable"));
    assert!(!ir.contains("__ak_trait"));
}

#[test]
fn checks_examples_directly_from_the_spec() {
    let spec = include_str!("../docs/syntax.md").replace("\r\n", "\n");
    let examples: Vec<_> = spec
        .split("```ak\n")
        .skip(1)
        .map(|example| example.split_once("```").unwrap().0)
        .collect();
    assert_eq!(examples.len(), 9);
    for (index, example) in examples.into_iter().enumerate() {
        if index == 1 {
            reject(example, "B002", "n");
        } else {
            accept(example);
        }
        assert_eq!(format_source(example).unwrap(), example);
    }
}

#[test]
fn checks_conditional_sugar_and_reachable_control_flow() {
    accept("fn f() -> u32 { if false { return 1u32; } else if true { return 2u32; } else { return 3u32; } }");
    accept("fn f() -> unit { if true { return unit; } }");
    accept("fn f() -> unit { while true { return unit; } }");
    reject(
        "fn f() -> unit { while false { return unit; } }",
        "T003",
        "}",
    );
    reject(
        "fn f() -> unit { while 1u32 { break; } return unit; }",
        "T001",
        "1u32",
    );
    reject(
        "fn consume(item: own Item) -> unit { return consume(move(item)); } fn f(flag: bool, item: own Item) -> unit { if flag { consume(move(item)); } consume(move(item)); return unit; }",
        "O004",
        "}",
    );
}

#[test]
fn checks_syntax_names_and_literal_ranges() {
    accept("fn f() -> u8 { let a: u8 = 255u8; return a; }");
    reject("fn f() -> u8 { return 256u8; }", "T001", "256u8");
    reject(
        "fn f() -> usize { return 4294967296usize; }",
        "T001",
        "4294967296usize",
    );
    let wide = CheckOptions {
        usize_bits: UsizeWidth::Bits64,
        ..options()
    };
    assert!(
        check_source_with_options("fn f() -> usize { return 4294967296usize; }", &wide).is_empty()
    );
    reject("fn f() -> u8 { return 01u8; }", "S001", "01u8");
    reject("fn f() -> u8 { return 1u8x; }", "S001", "1u8x");
    reject("fn f() -> u8 { return 零; }", "S001", "零");
    accept("fn f(a: u8) -> u8 { return a; }");
    reject("fn f() -> u8 { return a; }", "N001", "a");
    reject(
        "fn f() -> u8 { if true { let a: u8 = 1u8; } else {} return a; }",
        "N001",
        "a",
    );
    reject("fn f() -> u8 { return absent(); }", "N001", "absent()");
    reject("fn f(x: u8) -> u8 { return copy(x); }", "N001", "copy(x)");
    accept("fn copy(x: u8) -> u8 { return x; } fn f() -> u8 { return copy(1u8); }");
    reject("fn f() -> u8 { return 1u32; }", "T001", "1u32");
    reject(
        "fn f() -> unit { let a: u8 = 1u8; a = 2u8; return unit; }",
        "T001",
        "a",
    );
}

#[test]
fn checks_shared_task_step_type_arguments_and_owned_types() {
    let trailing_type_args =
        "fn format_type(value: CoroutineState[u32, bool,]) -> unit { return unit; }";
    let formatted = format_source(trailing_type_args).unwrap();
    assert!(formatted.contains("CoroutineState[\n"), "{formatted}");
    assert_eq!(format_source(&formatted).unwrap(), formatted);

    accept(
        "fn poll_types(one: Poll[u32], two: Poll[u32,]) -> unit { return unit; }
         fn timeout_types(one: Timeout[u32], two: Timeout[u32,]) -> unit { return unit; }
         fn coroutine_types(one: CoroutineState[u32, bool], two: CoroutineState[u32, bool,]) -> unit { return unit; }",
    );

    for (source, code) in [
        ("fn bad(value: Poll[]) -> unit { return unit; }", "S001"),
        (
            "fn bad(value: Poll[u32, bool]) -> unit { return unit; }",
            "S001",
        ),
        (
            "fn bad(value: Timeout[u32, bool]) -> unit { return unit; }",
            "S001",
        ),
        (
            "fn bad(value: CoroutineState[u32]) -> unit { return unit; }",
            "S001",
        ),
        (
            "fn bad(value: CoroutineState[u32, bool, u8]) -> unit { return unit; }",
            "S001",
        ),
        (
            "fn bad(value: Poll[u32[2]]) -> unit { return unit; }",
            "S001",
        ),
        (
            "fn bad(value: Unknown[u32]) -> unit { return unit; }",
            "N001",
        ),
    ] {
        assert!(
            check_source(source)
                .items
                .iter()
                .any(|diagnostic| diagnostic.code == code),
            "{source}"
        );
    }

    let mut resource_types = options().resource_types;
    resource_types.insert("ArrayList".into());
    let generic_owned = CheckOptions {
        resource_types,
        ..options()
    };
    let source = "enum Items { Values(own ArrayList[u32]) }
        fn pass[T: Copy](items: own ArrayList[T]) -> own ArrayList[T] { return move(items); }";
    assert!(
        check_source_with_options(source, &generic_owned).is_empty(),
        "{:#?}",
        check_source_with_options(source, &generic_owned).items
    );
    reject(
        "enum Invalid { Reference(&'r u8) } fn f() -> unit { return unit; }",
        "T001",
        "Reference(&'r u8)",
    );
    reject(
        "enum Invalid { Step(Poll[u32]) } fn f() -> unit { return unit; }",
        "T001",
        "Step(Poll[u32])",
    );
}

#[test]
fn shared_clause_lists_keep_their_semantic_constraints() {
    accept(
        "fn choose['r](a: &'r u8, b: &'r u8, flag: bool) -> &'r u8 from(a, b,) {
             var view: &'r u8 = a;
             if flag { view = b; } else {}
             return view;
         }
         fn effectful() -> unit effects(io,) { return unit; }",
    );
    for (source, code) in [
        (
            "fn choose['r](a: &'r u8, b: &'r u8) -> &'r u8 from(b, a) { return a; }",
            "B001",
        ),
        (
            "fn effectful() -> unit effects(io, io) { return unit; }",
            "E001",
        ),
        (
            "fn effectful() -> unit effects(io, foreign) { return unit; }",
            "E001",
        ),
    ] {
        assert!(
            check_source(source)
                .items
                .iter()
                .any(|diagnostic| diagnostic.code == code),
            "{source}"
        );
    }
}

#[test]
fn contextual_words_keep_their_parser_positions() {
    accept(
        "fn words(struct: u32, trait: u32, impl: u32, for: u32, in: u32,
                  async: u32, coroutine: u32, yields: u32, resumes: u32,
                  await: u32, is: bool, and: bool, or: bool) -> bool {
             return is and and or or;
         }
         async fn task(value: u32) -> u32 { return value; }
         coroutine fn coroutine_task() -> u32 yields u32 resumes u32 {
             return add(yield -> { 1u32 }, 1u32);
         }
         fn add(a: u32, b: u32) -> u32 { return a; }",
    );
    reject("fn yield() -> unit { return unit; }", "S001", "yield");
    reject(
        "fn f(yield: unit) -> unit { return unit; }",
        "S001",
        "yield",
    );
    reject(
        "fn f(value: u32) -> u32 { return value.await.await; }",
        "S001",
        ".",
    );
    reject(
        "fn f() -> u32 { return yield -> { 1u32 }; }",
        "S001",
        "yield",
    );
    reject(
        "fn f(value: u32) -> u32 { return value.await; }",
        "T005",
        "value.await",
    );
}

#[test]
fn infers_suffixless_integers_from_concrete_contexts() {
    accept(
        "enum Result { Byte(u8) }
         fn id[T: Copy](a: T) -> T { return a; }
         fn known(comptime a: u64) -> u64 { return a; }
         fn update['r](p: &'r mut u16) -> unit { *p = 65_535; return unit; }
         fn f(flag: bool) -> u8 {
             let default = 42;
             let result = Result::Byte(0xFF);
             var byte: u8 = 0b1;
             byte = id[u8](0o377);
             let wide = known(4_294_967_296);
             return if less_u32(default, 43) and flag { byte } else { (255) };
         }",
    );
    for (source, literal) in [
        ("fn f() -> u8 { return 0x100; }", "0x100"),
        ("fn f() -> usize { return 4_294_967_296; }", "4_294_967_296"),
        (
            "fn f() -> unit { let big = 4_294_967_296; return unit; }",
            "4_294_967_296",
        ),
        ("fn f() -> u8 { return 255u32; }", "255u32"),
        (
            "fn g(x: u8) -> u8 { return x; } fn f() -> u8 { return g(256); }",
            "256",
        ),
    ] {
        reject(source, "T001", literal);
    }
}

#[test]
fn checks_typed_integer_bases_and_digit_separators() {
    accept("fn f() -> u8 { return 0b1111_1111u8; }");
    accept("fn f() -> u16 { return 0o17_7777u16; }");
    accept("fn f() -> u64 { return 0xFFFF_FFFF_FFFF_FFFFu64; }");
    accept("fn f() -> usize { return 4_294_967_295usize; }");
    for literal in [
        "0x100u8",
        "0x1_0000_0000usize",
        "0x1_0000_0000_0000_0000u64",
    ] {
        reject(
            &format!("fn f() -> unit {{ let x = {literal}; return unit; }}"),
            "T001",
            literal,
        );
    }
    for literal in [
        "0b102u8", "0o8u8", "0x_u8", "0xff_u8", "0_1u8", "1__0u8", "1_0f32",
    ] {
        reject(
            &format!("fn f() -> unit {{ let x = {literal}; return unit; }}"),
            "S001",
            literal,
        );
    }
}

#[test]
fn checks_unit_returns_dereferences_and_trailing_commas() {
    accept(
        "enum Status { Byte(u8), End, }
         fn read['r,](reference: &'r mut u8,) -> u8 {
             *reference = 1u8;
             return *reference;
         }
         fn use_status(status: Status,) -> unit {
             match status { .Byte(byte,) { return unit; } .End { return unit; } }
         }",
    );
    reject("fn f() -> u8 { return unit; }", "T001", "unit");
    reject("fn f() -> unit { return; }", "S001", ";");
    reject("fn f(x: u8) -> u8 { return *x; }", "T001", "*x");
    reject(
        "fn f() -> u8 { var x = 1u8; region 'r { let r = borrow['r](x); x = 2u8; return *r; } }",
        "B002",
        "x",
    );
    reject("fn f(,) -> unit { return unit; }", "S001", ",");
    reject("fn f(x: u8,,) -> unit { return unit; }", "S001", ",");
}

#[test]
fn strings_use_quoted_literals_with_escapes() {
    let source = r#"fn f()->Str{return "你好 // text\n\"\\\t";}"#;
    let canonical = format_source(source).unwrap();
    assert_eq!(
        canonical,
        "fn f() -> Str {\n    return \"你好 // text\\n\\\"\\\\\\t\";\n}\n"
    );
    accept(&canonical);
    reject("fn f() -> Str { return \\\\旧写法\n; }", "S001", "\\");
}

#[test]
fn checks_local_inference_and_bare_reads() {
    accept("fn f(x: own Item) -> own Item { let local = move(x); return move(local); }");
    reject("fn f(x: own Item) -> own Item { return x; }", "O001", "x");
    reject(
        "fn f['r](x: &'r mut u8) -> u8 { let y = x; return 0u8; }",
        "B002",
        "x",
    );
    reject(
        "fn f() -> u8 { let x = 1u8; x = 2u8; return x; }",
        "T001",
        "x",
    );
    reject(
        "fn f() -> u8 { var x = 1u8; x = 2u32; return x; }",
        "T001",
        "2u32",
    );
    reject(
        "fn f(x: own Item) -> unit { let local = move(x); return unit; }",
        "O003",
        "return",
    );
    reject(
        "fn f() -> u8 { var x = 1u8; region 'r { let loan = borrow_mut['r](x); let y = x; *loan = 3u8; return y; } }",
        "B002",
        "x",
    );
}

#[test]
fn checks_value_branches_and_short_circuit_paths() {
    accept("fn f(a: bool, b: bool) -> u8 { return if !(a and b) or b { 1u8 } else { 2u8 }; }");
    accept("fn and(or: bool) -> bool { return or; }");
    reject("fn f() -> bool { return true and 1u8; }", "T001", "1u8");
    reject("fn f() -> bool { return !1u8; }", "T001", "1u8");
    reject(
        "fn f() -> u32 { return if true { 1u32 } else { false }; }",
        "T001",
        "false",
    );
    reject(
        r#"fn f() -> Str { return if true { "a" } else { "b" }; }"#,
        "T001",
        r#""a""#,
    );
    reject(
        "fn side() -> bool effects(io) { return true; } fn f() -> bool { return false and side(); }",
        "E001",
        "side()",
    );
    reject(
        "fn take(x: own Item) -> bool { return take(move(x)); } fn f(flag: bool, x: own Item) -> bool { return flag or take(move(x)); }",
        "O004",
        "flag or take(move(x))",
    );
    accept(
        "fn take(x: own Item) -> bool { return take(move(x)); } fn f(flag: bool, x: own Item) -> bool { return if flag { take(move(x)) } else { take(move(x)) }; }",
    );
    accept(
        "fn read['r](r: &'r u8) -> bool { return true; } fn f(flag: bool) -> bool { var x = 1u8; region 'r { let r = borrow['r](x); return if flag { read['r](r) } else { false }; } }",
    );
    reject(
        "fn read['r](r: &'r u8) -> bool { return true; } fn f(flag: bool) -> bool { var x = 1u8; region 'r { let r = borrow['r](x); x = 2u8; return flag and read['r](r); } }",
        "B002",
        "x",
    );
}

#[test]
fn rejects_comma_separated_match_patterns() {
    reject(
        "enum Status { Eof, Error } fn f(s: Status) -> u8 { match s { .Eof, .Error { return 0u8; } } }",
        "S001",
        ",",
    );
}

#[test]
fn formats_only_lists_with_trailing_commas_as_multiline() {
    let original = "enum K{A,B,} fn f[T:Copy,](x:T,)->bool{\nreturn if !(true and false) {g(\n// keep\nh(x,x), true,)}else{false};}";
    let canonical = concat!(
        "enum K {\n    A,\n    B,\n}\n\n",
        "fn f[\n    T: Copy,\n](\n    x: T,\n) -> bool {\n",
        "    return if !(true and false) { g(\n",
        "            // keep\n            h(x, x),\n            true,\n",
        "        ) } else { false };\n}\n",
    );
    assert_eq!(format_source(original).unwrap(), canonical);
    assert_eq!(format_source(canonical).unwrap(), canonical);
}

#[test]
fn checks_enum_construction_and_match_flow() {
    let declaration = "enum Status { Value(u32), Empty }";
    reject(
        &format!("{declaration} fn f(status: Status) -> unit {{ match status {{ Status::Empty {{}} }} return unit; }}"),
        "S001",
        "Status",
    );
    reject(
        &format!("{declaration} fn f(status: Status) -> unit {{ match status {{}} return unit; }}"),
        "T004",
        "match status {}",
    );
    reject(
        &format!("{declaration} fn f() -> Status {{ return Status::Value(true); }}"),
        "T001",
        "true",
    );
    let missing = "match status { .Value(value) { return value; } }";
    reject(
        &format!("{declaration} fn f(status: Status) -> u32 {{ {missing} }}"),
        "T004",
        missing,
    );
    let duplicate = ".Empty {}";
    reject(
        &format!("{declaration} fn f(status: Status) -> unit {{ match status {{ .Value(value) {{}} .Empty {{}} {duplicate} }} return unit; }}"),
        "T004",
        duplicate,
    );
    let wrong_payload = ".Value {}";
    reject(
        &format!("{declaration} fn f(status: Status) -> unit {{ match status {{ {wrong_payload} .Empty {{}} }} return unit; }}"),
        "T004",
        wrong_payload,
    );
    reject(
        &format!("{declaration} fn f(status: Status) -> unit {{ match status {{ .Value(value) {{}} .Empty {{}} }} let escaped: u32 = value; return unit; }}"),
        "N001",
        "value",
    );
    reject(
        &format!("{declaration} fn f(item: own Item, status: Status) -> own Item {{ match status {{ .Value(value) {{ let other: own Item = move(item); }} .Empty {{}} }} return move(item); }}"),
        "O003",
        "}",
    );
    reject(
        &format!("{declaration} fn f(status: Status) -> unit {{ match status {{ .Missing {{}} .Value(value) {{}} .Empty {{}} }} return unit; }}"),
        "T004",
        ".Missing {}",
    );
    reject("enum Status { Value, Value }", "N001", "Value");
    reject(
        "enum Status { Recursive(Status) }",
        "T001",
        "Recursive(Status)",
    );
}

#[test]
fn checks_multiple_enum_payload_fields() {
    let declaration = "enum Result { Pair(u8, bool), Empty }";
    reject(
        "enum Result { Pair(u8, Result) }",
        "T001",
        "Pair(u8, Result)",
    );
    accept(&format!(
        "{declaration} fn f() -> Result {{ return Result::Pair(255, true); }}"
    ));
    for (constructor, primary) in [
        ("Result::Pair(256, true)", "256"),
        ("Result::Pair(1, 2)", "2"),
        ("Result::Pair(1)", "Result::Pair(1)"),
        ("Result::Empty(1, true)", "Result::Empty(1, true)"),
    ] {
        reject(
            &format!("{declaration} fn f() -> Result {{ return {constructor}; }}"),
            "T001",
            primary,
        );
    }
    for (pattern, code) in [
        (".Pair(byte) {}", "T004"),
        (".Pair(byte, flag, extra) {}", "T004"),
        (".Pair(byte, byte) {}", "N001"),
    ] {
        reject(
            &format!("{declaration} fn f(result: Result) -> unit {{ match result {{ {pattern} .Empty {{}} }} return unit; }}"),
            code,
            pattern,
        );
    }
}

#[test]
fn checks_enum_variant_tests_and_formats_them() {
    let enums = "enum Status { Empty, Value(u32) }";
    accept(&format!(
        "{enums} fn f(is: Status) -> bool {{ return !(is is .Empty) and is is .Value; }}"
    ));
    reject(
        &format!("{enums} fn f(status: Status) -> bool {{ return status is .Missing; }}"),
        "T004",
        ".Missing",
    );
    reject("fn f() -> bool { return 1u32 is .Empty; }", "T004", "1u32");
    let source = "fn f(x:Status)->bool{return !(x is.Value) or x is.Empty;}";
    assert_eq!(
        format_source(source).unwrap(),
        "fn f(x: Status) -> bool {\n    return !(x is .Value) or x is .Empty;\n}\n",
    );
}

#[test]
fn infers_call_arguments_and_checks_conflicts() {
    accept(
        "fn id['r, T: Copy](value: &'r T) -> &'r T from(value) { return value; }
         fn forward['s, U: Copy](value: &'s U) -> &'s U from(value) { return id(value); }",
    );
    reject(
        "fn first[T: Copy](a: T, b: T) -> T { return a; }
         fn f() -> u8 { return first(1u8, 2u16); }",
        "T001",
        "2u16",
    );
    reject(
        "fn use_both['r](a: &'r u8, b: &'r u8) -> u8 { return *a; }
         fn f['x, 'y](a: &'x u8, b: &'y u8) -> u8 { return use_both(a, b); }",
        "B001",
        "b",
    );
    reject(
        "fn f[T: Copy]() -> unit { return unit; }
         fn g() -> unit { return f(); }",
        "T001",
        "f()",
    );
}

#[test]
fn infers_generic_types_from_context_before_defaulting_integers() {
    let declarations = "
        fn id[T: Copy](value: T) -> T { return value; }
        fn first[T: Copy](a: T, b: T) -> T { return a; }
        fn byte(value: u8) -> u8 { return value; }
        fn with_ref['r, T: Copy](value: T, reference: &'r T) -> T { return value; }
    ";
    accept(&format!(
        "{declarations}
         fn from_return() -> u64 {{ return id(4_294_967_296); }}
         fn from_parameter() -> u8 {{ return byte(id(255)); }}
         fn from_other_argument() -> u8 {{
             let left = first(1u8, id(2));
             let right = first(id(3), 4u8);
             let borrowed = with_ref(5, borrow(right));
             return first(left, borrowed);
         }}
         fn from_branches(flag: bool) -> u8 {{
             let left = if flag {{ 1u8 }} else {{ 2 }};
             let right = if flag {{ id(3) }} else {{ left }};
             return first(left, right);
         }}
         fn default() -> u32 {{
             let value = first(1, 2);
             return value;
         }}"
    ));
    for (body, primary) in [
        ("return id(256);", "256"),
        ("return id[u16](1);", "id[u16](1)"),
        (
            "let value = if flag { 1u8 } else { 2u16 }; return value;",
            "2u16",
        ),
    ] {
        reject(
            &format!("{declarations} fn invalid(flag: bool) -> u8 {{ {body} }}"),
            "T001",
            primary,
        );
    }
    let conflict = format!("{declarations} fn invalid() -> u8 {{ return first(1u8, 2u16); }}");
    let diagnostics = check_source_with_options(&conflict, &options());
    let [diagnostic] = diagnostics.items.as_slice() else {
        panic!("{:?}", diagnostics.items);
    };
    assert_eq!(diagnostic.code, "T001");
    assert_eq!(
        &conflict[diagnostic.span.start..diagnostic.span.end],
        "2u16"
    );
    assert_eq!(
        &conflict[diagnostic.related[0].span.start..diagnostic.related[0].span.end],
        "1u8"
    );
}

#[test]
fn checks_compile_time_arguments_and_effect_bounds() {
    accept("fn f(comptime a: u8) -> u8 { return a; } fn g(comptime b: u8) -> u8 { return f(b); }");
    reject(
        "fn f(comptime a: u8) -> u8 { return a; } fn g(b: u8) -> u8 { return f(b); }",
        "T002",
        "b",
    );
    accept("fn f(comptime a: u8) -> u8 { return a; } fn g() -> u8 { return f(1u8); }");
    reject(
        "fn f(comptime a: u8) -> u8 { return a; } fn g() -> u8 { return f(comptime 1u8); }",
        "S001",
        "comptime",
    );
    accept("fn f() -> unit effects(io) { return unit; } fn g() -> unit effects(foreign, io) { return f(); }");
    reject(
        "fn f() -> unit effects(io) { return unit; } fn g() -> unit { return f(); }",
        "E001",
        "f()",
    );
    let signature = "fn f() -> unit effects(io, foreign) { return unit; }";
    reject(signature, "E001", signature);
}

#[test]
fn infers_local_types_and_purity_within_declared_boundaries() {
    accept(
        "fn marked_io() -> unit effects(io) { return unit; }\
         fn increment(value: u32) -> u32 { let next = value + 1; return next; }\
         fn pure_chain(value: u32) -> u32 { return increment(value); }\
         fn read(value: &u32) -> u32 { let inferred_view = value; return *inferred_view; }\
         fn allowed_io() -> unit effects(io) { marked_io(); return unit; }",
    );
    reject(
        "fn marked_io() -> unit effects(io) { return unit; }\
         fn inferred_pure() -> unit { marked_io(); return unit; }",
        "E001",
        "marked_io()",
    );
    let source = "fn marked_io() -> unit effects(io) { return unit; }\
                  fn inferred_pure() -> unit { marked_io(); return unit; }";
    let diagnostics = check_source_with_options(source, &options());
    assert!(diagnostics.items.iter().any(|diagnostic| {
        diagnostic.code == "E001"
            && diagnostic.message
                == "call to `marked_io` requires effects(io) beyond the caller's declared effects"
    }));
}

#[test]
fn keeps_function_dependencies_and_permissions_explicit() {
    let missing_parameter_type =
        check_source_with_options("fn incomplete(value) -> u32 { return 0u32; }", &options());
    assert!(missing_parameter_type
        .items
        .iter()
        .any(|diagnostic| diagnostic.code == "S001"));
    let missing_result_type =
        check_source_with_options("fn incomplete() { return unit; }", &options());
    assert!(missing_result_type
        .items
        .iter()
        .any(|diagnostic| diagnostic.code == "S001"));

    reject(
        "fn call_missing() -> u32 { return unimported_dependency(); }",
        "N001",
        "unimported_dependency()",
    );
    reject(
        "fn write(value: &mut u32) -> unit { *value = 1u32; return unit; }\
         fn caller(value: &u32) -> unit { write(value); return unit; }",
        "T001",
        "value",
    );
}

#[test]
fn checks_c_import_contracts() {
    let declaration = r#"extern "c" fn read_byte['r](byte: &'r u8) -> u32 effects(foreign);"#;
    let call = "read_byte['read](borrow['read](byte))";
    let source = |result: &str, effects: &str| {
        format!("{declaration}\nfn f() -> u32 {effects} {{ let byte: u8 = 42u8; region 'read {{ return {result}; }} }}")
    };
    let guarded = format!("unsafe {{ unsafe {{ {call} }} }}");
    let accepted = source(&guarded, "effects(foreign)");
    accept(&accepted);
    let formatted = format_source(&accepted).unwrap();
    assert!(formatted.contains(&format!("return {guarded};")));
    assert_eq!(format_source(&formatted).unwrap(), formatted);
    reject(&source(call, "effects(foreign)"), "C003", call);
    reject(&source(&guarded, ""), "E001", call);
    reject(
        &format!("{declaration}\nfn f() -> u32 effects(foreign) {{ let byte: u8 = 42u8; region 'read {{ let first: u32 = {guarded}; return {call}; }} }}"),
        "C003",
        call,
    );
    reject(
        &format!("{declaration}\nfn f() -> u32 effects(foreign) {{ var byte: u8 = 42u8; region 'read {{ let view: &'read u8 = borrow['read](byte); byte = 1u8; return unsafe {{ read_byte['read](view) }}; }} }}"),
        "B002",
        "byte",
    );
    let missing_effect = r#"extern "c" fn missing() -> unit;"#;
    reject(missing_effect, "E001", missing_effect);
    reject(
        r#"extern "c" fn take['r](byte: &'r mut u8) -> unit effects(foreign);"#,
        "C002",
        "byte: &'r mut u8",
    );
    reject(
        r#"extern "c" fn narrow(byte: u8) -> unit effects(foreign);"#,
        "C002",
        "byte: u8",
    );
}

#[test]
fn checks_explicit_exits_and_resource_transfers() {
    accept("fn f() -> unit { loop { continue; } }");
    reject("fn f() -> unit {}", "T003", "}");
    reject("fn f() -> unit { break; return unit; }", "T003", "break");
    accept("fn f(item: own Item, replacement: own Item) -> own Item { var current: own Item = move(item); current = f(move(current), move(replacement)); return move(current); }");
    reject(
        "fn f(item: own Item) -> own Item { let next: own Item = move(item); return move(item); }",
        "O001",
        "move(item)",
    );
    reject(
        "fn f(item: own Item) -> own Item { return item; }",
        "O001",
        "item",
    );
    reject("fn f(item: own Item, other: own Item) -> own Item { var next: own Item = move(item); next = move(other); return move(next); }", "O002", "next");
    reject(
        "fn f(item: own Item) -> unit { return unit; }",
        "O003",
        "return",
    );
    reject("fn f(item: own Item) -> own Item { loop { let next: own Item = move(item); break; } return move(item); }", "O003", "break");
    reject(
        "fn f(item: own Item) -> own Item { loop { let next: own Item = move(item); continue; } }",
        "O003",
        "continue",
    );
    reject(
        "fn f(item: own Item) -> unit { loop { let next: own Item = move(item); } }",
        "O003",
        "}",
    );
    accept("fn f(item: own Item) -> own Item { if true { return move(item); } else { return move(item); } }");
    accept(
        "fn f(item: own Item) -> own Item { return move(item); let dead: own Item = move(item); }",
    );
    accept("fn consume(item: own Item) -> unit { return consume(move(item)); } fn f(item: own Item) -> unit { if true { consume(move(item)); } else {} return unit; }");
    reject("fn consume(item: own Item) -> unit { return consume(move(item)); } fn f(item: own Item) -> unit { loop { consume(move(item)); } }", "O004", "}");
}

#[test]
fn checks_borrow_permissions_and_region_bounds() {
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r mut u8 = borrow_mut['r](x); let next: &'r mut u8 = move(view); *next = 2u8; } return x; }");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r mut u8 = borrow_mut['r](x); let next: &'r mut u8 = move(view); return *view; } }", "B002", "*view");
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { if true { let view: &'r u8 = borrow['r](x); } else {} x = 2u8; } return x; }");
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { loop { x = 2u8; let view: &'r u8 = borrow['r](x); continue; } } }");
    accept("fn f() -> u8 { var x: u8 = 1u8; loop { region 'r { let view: &'r u8 = borrow['r](x); break; } } x = 2u8; return x; }");
    accept("fn f() -> u8 { var x: u8 = 1u8; loop { region 'r { let view: &'r u8 = borrow['r](x); continue; } } }");
    reject("fn f() -> unit { region 'r { let x: u8 = 1u8; let view: &'r u8 = borrow['r](x); } return unit; }", "B001", "borrow['r](x)");
}

#[test]
fn checks_borrows_through_last_use() {
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); let previous: u8 = *view; x = 2u8; } return x; }");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); x = 2u8; return *view; } }", "B002", "x");
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r mut u8 = borrow_mut['r](x); let next: &'r mut u8 = move(view); *next = 2u8; x = 3u8; } return x; }");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r mut u8 = borrow_mut['r](x); let next: &'r mut u8 = move(view); x = 3u8; return *next; } }", "B002", "x");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); let alias: &'r u8 = view; x = 2u8; return *alias; } }", "B002", "x");
    accept("fn f() -> u8 { var x: u8 = 1u8; let y: u8 = 3u8; region 'r { var view: &'r u8 = borrow['r](x); x = 2u8; view = borrow['r](y); return *view; } }");
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); x = *view; } return x; }");
    reject("fn f(x: own Item) -> own Item { region 'r { let view: &'r Item = borrow['r](x); let moved: own Item = move(x); let alias: &'r Item = view; return move(moved); } }", "B002", "move(x)");
}

#[test]
fn checks_comptime_divisors_only_on_evaluated_paths() {
    reject(
        "fn known(comptime n: u32) -> u32 { return n; }
         fn invalid() -> u32 { return known(1 / (3 - 3)); }",
        "T002",
        "3 - 3",
    );
    accept(
        "fn known(comptime x: bool) -> bool { return x; }
         fn valid() -> bool { return known(false and 1 / 0 == 1); }",
    );
    accept("fn runtime() -> u32 { return 1 / 0; }");
}

#[test]
fn constant_math_uses_the_same_width_for_liveness_and_type_checking() {
    for expression in ["255 + 1u8", "200u8 * 2u8", "1u8 - 2u8"] {
        let source = format!("fn f() -> u8 {{ return {expression}; }}");
        reject(&source, "T001", expression);
    }
    accept("fn f() -> u32 { return add_wrapping_u32(4294967295, 1); }");
}

#[test]
fn checks_borrow_liveness_on_control_flow_edges() {
    accept("fn f(flag: bool) -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); if flag { return *view; } else { x = 2u8; } } return x; }");
    reject("fn f(flag: bool) -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); x = 2u8; if flag { return *view; } else { return 0u8; } } }", "B002", "x");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); loop { let previous: u8 = *view; x = 2u8; continue; } } }", "B002", "x");
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); loop { let previous: u8 = *view; x = 2u8; break; } } return x; }");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); loop { x = 2u8; break; } return *view; } }", "B002", "x");
    accept("fn f(flag: bool) -> u8 { var x: u8 = 1u8; region 'r { loop { let view: &'r u8 = borrow['r](x); let previous: u8 = *view; x = 2u8; if flag { break; } else {} } } return x; }");
}

#[test]
fn checks_borrow_liveness_across_calls() {
    let helpers = "
fn id['r](value: &'r u8) -> &'r u8 from(value) { return value; }
fn pair['r](a: &'r u8, b: &'r mut u8) -> u8 { *b = 2u8; return *a; }
fn read['r](value: &'r u8) -> u8 { return *value; }
fn write['r](value: &'r mut u8) -> u8 { *value = 2u8; return *value; }
fn first(a: u8, b: u8) -> u8 { return a; }
";
    reject(&format!("{helpers} fn f() -> u8 {{ var x: u8 = 1u8; region 'r {{ let alias: &'r u8 = id['r](borrow['r](x)); x = 2u8; return *alias; }} }}"), "B002", "x");
    reject(&format!("{helpers} fn f() -> u8 {{ var x: u8 = 1u8; region 'r {{ return pair['r](id['r](borrow['r](x)), borrow_mut['r](x)); }} }}"), "B002", "borrow_mut['r](x)");
    accept(&format!("{helpers} fn f() -> u8 {{ var x: u8 = 1u8; region 'r {{ return first(read['r](borrow['r](x)), write['r](borrow_mut['r](x))); }} }}"));
}

#[test]
fn bounds_temporary_borrows_to_the_receiving_call() {
    let helpers = "
fn read['r, T: Copy](value: &'r T) -> T { return *value; }
fn write['r](value: &'r mut u8) -> u8 { *value = 2u8; return *value; }
fn pair['r](a: &'r u8, b: &'r mut u8) -> u8 { *b = 2u8; return *a; }
fn first(a: u8, b: u8) -> u8 { return a; }
fn with_value['r](a: &'r u8, b: u8) -> u8 { return *a; }
fn retain['r](value: &'r u8) -> &'r u8 from(value) { return value; }
";
    accept(&format!(
        "{helpers} fn f() -> u8 {{
            let a = 1u8;
            var b = 0u8;
            let n = pair(borrow(a), borrow_mut(b));
            return first(read(borrow(b)), write(borrow_mut(b)));
        }}"
    ));
    reject(
        &format!(
            "{helpers} fn f() -> u8 {{ var x = 1u8; return pair(borrow(x), borrow_mut(x)); }}"
        ),
        "B002",
        "borrow_mut(x)",
    );
    reject(
        &format!("{helpers} fn f() -> u8 {{ var x = 1u8; return with_value(borrow(x), write(borrow_mut(x))); }}"),
        "B002",
        "borrow_mut(x)",
    );
    reject(
        &format!("{helpers} fn f() -> u8 {{ let x = 1u8; let invalid = borrow(x); return x; }}"),
        "B001",
        "borrow(x)",
    );
    reject(
        &format!(
            "{helpers} fn f() -> u8 {{ let x = 1u8; let invalid = retain(borrow(x)); return x; }}"
        ),
        "B001",
        "retain(borrow(x))",
    );
    reject(
        &format!(
            "{helpers} fn f['a](a: &'a u8) -> u8 {{ var b = 1u8; return pair(a, borrow_mut(b)); }}"
        ),
        "B001",
        "a",
    );
}

#[test]
fn reports_distinct_borrows_at_a_control_flow_join() {
    let source = "
fn f(flag: bool) -> u8 {
    var x: u8 = 1u8;
    region 'r {
        var view: &'r u8 = borrow['r](x);
        if flag { view = borrow['r](x); } else {}
        x = 2u8;
        return *view;
    }
}";
    reject(source, "B002", "x");
    let diagnostics = check_source(source);
    assert_eq!(diagnostics.items.len(), 1);
    let diagnostic = &diagnostics.items[0];
    let expected = source
        .match_indices("borrow['r](x)")
        .map(|(start, text)| (start, start + text.len(), "shared borrow starts here"))
        .chain(source.match_indices("*view").map(|(start, text)| {
            (
                start,
                start + text.len(),
                "this use keeps the borrow active",
            )
        }))
        .collect::<Vec<_>>();
    let actual = diagnostic
        .related
        .iter()
        .map(|related| (related.span.start, related.span.end, related.message))
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);

    let report = diagnostics.report("src/main.ak", source);
    assert_eq!(
        report["diagnostics"][0]["related"],
        serde_json::json!(expected
            .into_iter()
            .map(|(start, end, message)| serde_json::json!({
                "path": "src/main.ak",
                "start": start,
                "end": end,
                "message": message,
            }))
            .collect::<Vec<_>>())
    );
}

#[test]
fn reports_the_use_that_holds_an_exclusive_borrow() {
    for (body, conflict, use_site) in [
        ("loop { *view = 2u8; x = 3u8; continue; }", "x", "*view"),
        (
            "return pair['r](move(view), borrow['r](x));",
            "borrow['r](x)",
            "move(view)",
        ),
    ] {
        let source = format!(
            "fn pair['r](a: &'r mut u8, b: &'r u8) -> u8 {{ return *b; }}
             fn f() -> u8 {{
                 var x: u8 = 1u8;
                 region 'r {{ let view: &'r mut u8 = borrow_mut['r](x); {body} }}
             }}"
        );
        reject(&source, "B002", conflict);
        let diagnostics = check_source(&source);
        assert_eq!(diagnostics.items.len(), 1);
        let related = diagnostics.items[0]
            .related
            .iter()
            .map(|related| {
                (
                    &source[related.span.start..related.span.end],
                    related.message,
                )
            })
            .collect::<Vec<_>>();
        assert_eq!(
            related,
            [
                ("borrow_mut['r](x)", "exclusive borrow starts here"),
                (use_site, "this use keeps the borrow active"),
            ]
        );
    }
}

#[test]
fn identifies_the_exit_and_declaration_of_a_live_resource() {
    let source = "fn f(item: own Item, flag: bool) -> unit { if flag { let next = move(item); return unit; } else { loop {} } }";
    let diagnostics = check_source_with_options(source, &options());
    let diagnostic = diagnostics.items.iter().find(|d| d.code == "O003").unwrap();
    assert_eq!(diagnostic.span.start, source.find("return").unwrap());
    assert_eq!(
        &source[diagnostic.span.start..diagnostic.span.end],
        "return"
    );
    let [related] = diagnostic.related.as_slice() else {
        panic!("{diagnostic:?}");
    };
    assert_eq!(related.span.start, source.find("let next").unwrap());
    assert!(diagnostic.fix.is_none());
}

#[test]
fn checks_return_reference_provenance() {
    accept("fn f['r](left: &'r u8, right: &'r u8) -> &'r u8 from(left, right) { var view: &'r u8 = left; if true { view = right; } else {} return view; }");
    reject("fn f['r](left: &'r u8, right: &'r u8) -> &'r u8 from(left) { var view: &'r u8 = left; if true { view = right; } else {} return view; }", "B001", "view");
    reject("fn id['r](value: &'r u8) -> &'r u8 from(value) { return value; } fn f['r](left: &'r u8, right: &'r u8) -> &'r u8 from(left) { return id['r](right); }", "B001", "id['r](right)");
    reject("fn f['r](left: &'r u8) -> &'r u8 from(left) { let local: u8 = 1u8; region 'local { return borrow['local](local); } }", "B001", "borrow['local](local)");
}

#[test]
fn rejects_compile_fail_fixtures() {
    reject(
        include_str!("../tests/compile_fail/missing_semicolon.ak"),
        "S001",
        "}",
    );
    reject(
        include_str!("../tests/compile_fail/wrong_generic_argument_type.ak"),
        "T001",
        "true",
    );
    reject(
        include_str!("../tests/compile_fail/missing_branch_return.ak"),
        "T003",
        "}",
    );
    reject(
        include_str!("../tests/compile_fail/conflicting_borrows.ak"),
        "B002",
        "borrow_mut['r](value)",
    );
    reject(
        include_str!("../tests/compile_fail/missing_caller_effect.ak"),
        "E001",
        "forward()",
    );
}

#[test]
fn formats_local_inference_and_short_enum_patterns() {
    let spaced = "fn f(x: Status)->u8{let y=x;match y{. Byte(n){return n;} . End{return 0u8;}}}";
    let canonical = "fn f(x: Status) -> u8 {\n    let y = x;\n    match y {\n        .Byte(n) {\n            return n;\n        }\n        .End {\n            return 0u8;\n        }\n    }\n}\n";
    assert_eq!(format_source(spaced).unwrap(), canonical);
    assert_eq!(format_source(canonical).unwrap(), canonical);
}

#[test]
fn preserves_comments_and_formats_idempotently() {
    let original =
        "// 文件\r\nfn  f ( )->unit{if true{// yes\nreturn // value\nunit;}else{return unit;}}";
    let canonical = "// 文件\nfn f() -> unit {\n    if true { // yes\n        return // value\n        unit;\n    } else {\n        return unit;\n    }\n}\n";
    assert_eq!(format_source(original).unwrap(), canonical);
    assert_eq!(format_source(canonical).unwrap(), canonical);
    assert!(format_source("fn f() {}").is_err());
    assert!(check_source(canonical).is_empty());
}

#[test]
fn reports_version_digest_and_utf8_byte_spans() {
    let report = check_source("").report("empty.ak", "");
    assert_eq!(report["schema_version"], 1);
    assert_eq!(
        report["source_digest"],
        "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let source = "// 注释\nfn f() -> unit { return 坏; }";
    let report = check_source(source).report("src/main.ak", source);
    let diagnostic = &report["diagnostics"][0];
    assert_eq!(diagnostic["rule_id"], "S001");
    assert_eq!(diagnostic["primary"]["path"], "src/main.ak");
    assert_eq!(diagnostic["primary"]["start"], source.find('坏').unwrap());
    assert_eq!(
        diagnostic["primary"]["end"],
        source.find('坏').unwrap() + '坏'.len_utf8()
    );
}

#[test]
fn checks_comptime_range_bounds_and_flow() {
    accept(
        "fn f() -> u32 {
             comptime for i in 4..5 { return i; }
         }",
    );
    accept(
        "fn send(item: own Item) -> unit { return send(move(item)); }
         fn f(item: own Item) -> unit {
             comptime for i in 0..1 { send(move(item)); }
             return unit;
         }",
    );
    reject(
        "fn f() -> u32 { comptime for i in 4..4 { return i; } }",
        "T003",
        "}",
    );
    reject(
        "fn f() -> unit { comptime for i in 0..257 {} return unit; }",
        "T002",
        "0..257",
    );
    reject(
        "fn f() -> unit { comptime for i in 2..1 {} return unit; }",
        "T002",
        "2..1",
    );
    reject(
        "fn f() -> unit { comptime for i in 0..256 { comptime for j in 0..17 {} } return unit; }",
        "T002",
        "0..17",
    );
    reject(
        "fn f(n: u32) -> unit { comptime for i in 0..n {} return unit; }",
        "S001",
        "n",
    );
    reject(
        "fn send(item: own Item) -> unit { return send(move(item)); }
         fn f(item: own Item) -> unit {
             comptime for i in 0..2 { send(move(item)); }
             return unit;
         }",
        "O001",
        "move(item)",
    );
}

#[test]
fn bounds_comptime_specialization_and_prunes_unused_calls() {
    use crate::{compile_source, CompileMode};

    let source = "fn visit(comptime depth: u32, n: u32) -> u32 {
                      return if less_u32(depth, 6) {
                          visit(add_wrapping_u32(depth, 1), n)
                      } else { n };
                  }
                  fn main() -> u32 { return visit(0, 0); }";
    let ir = compile_source(source, CompileMode::Module).unwrap();
    assert_eq!(ir.matches("define internal i32 @ak.").count(), 8);
    assert_eq!(ir.matches("call i32 @ak.").count(), 8);
    assert!(!ir.contains("br i1"));
    let infinite = source.replace("less_u32(depth, 6)", "true");
    let diagnostics = compile_source(&infinite, CompileMode::Module).unwrap_err();
    let diagnostic = &diagnostics.items[0];
    assert_eq!(diagnostic.code, "T002");
    assert!(diagnostic.message.contains("1024"));
    assert!(infinite[diagnostic.span.start..diagnostic.span.end].starts_with("fn visit"));

    reject(
        "fn target(comptime n: u32) -> u32 { return n; }
         fn f(n: u32) -> u32 { return target(add_wrapping_u32(n, 1)); }",
        "T002",
        "add_wrapping_u32(n, 1)",
    );
}

#[test]
fn checks_task_effects_suspension_and_frame_layouts() {
    accept(
        "async fn work() -> unit effects(io) { yield; return unit; }
            fn lazy(allocator: TaskAllocator) -> unit effects(allocate, release) { let _ = start_task(allocator, work(), return unit); return unit; }",
    );
    reject(
        "async fn work() -> unit effects(io) { return unit; }
         fn drive(allocator: TaskAllocator) -> unit effects(allocate, release) { match poll(start_task(allocator, work(), return unit)) { .Pending {} .Ready {} } return unit; }",
        "E001",
        "poll(start_task(allocator, work(), return unit))",
    );
    let task_effect_error = check_source_with_options(
        "async fn work() -> unit effects(io) { return unit; }
         fn drive(allocator: TaskAllocator) -> unit effects(allocate, release) {
             match poll(start_task(allocator, work(), return unit)) { .Pending {} .Ready {} }
             return unit;
         }",
        &options(),
    );
    assert!(task_effect_error.items.iter().any(|diagnostic| {
        diagnostic.code == "E001"
            && diagnostic.message
                == "task operation requires effects(io) beyond the caller's declared effects"
    }));
    reject(
        "async fn work() -> unit effects(io) { return unit; }
         async fn parent(allocator: TaskAllocator) -> unit effects(allocate, release) { start_task(allocator, work(), return unit).await; return unit; }",
        "E001",
        "start_task(allocator, work(), return unit).await",
    );
    reject(
        "fn main() -> unit { let yield = unit; return unit; }",
        "S001",
        "yield",
    );
    accept("async fn work(value: u32) -> u32 { return value; }");
    accept("async fn work(value: bool) -> unit { if value { return unit; } return unit; }");
    accept(
        "fn emit(value: u32) -> u32 { return value; }
         async fn work() -> u32 { let _ = emit(1); return emit(42); }
         coroutine fn conversation() -> u32 yields u32 resumes u32 {
             return yield -> { emit(42) };
         }",
    );
    accept(
        "async fn work() -> u32 {
        var x = 1;
        region 'r { let r = borrow['r](x); let y = *r; yield; return y; }
    }",
    );
    reject(
        "fn own_item() -> own Item { return own_item(); }
         fn release_item(item: own Item) -> unit { return release_item(move(item)); }
         async fn work() -> unit { let item = own_item(); yield; return release_item(move(item)); }",
        "O003", "yield",
    );
    reject(
        "coroutine fn seq() -> unit yields u8 { yield true; return unit; }",
        "T001",
        "true",
    );
    reject(
        "async fn work() -> unit { return unit; }
         fn drive(allocator: TaskAllocator) -> unit effects(allocate, release) { match resume(start_task(allocator, work(), return unit)) { .Pending {} .Ready {} } return unit; }",
        "T005",
        "start_task(allocator, work(), return unit)",
    );
    let formatted = format_source("async fn main()->unit{yield;return work() . await;}").unwrap();
    assert!(formatted.contains("return work().await;"), "{formatted}");
}

#[test]
fn start_task_return_branch_is_a_dedicated_construct() {
    accept(
        "fn start_task(a: u32, b: u32, c: u32) -> u32 { return add_wrapping_u32(a, b); }
         fn ordinary_call() -> u32 { return start_task(1u32, 2u32, 3u32); }",
    );
    reject(
        "async fn work() -> u32 { return 1u32; }
         fn start_task(a: u32, b: u32, c: u32) -> u32 { return a; }
         fn drive(allocator: TaskAllocator) -> u32 effects(allocate, release) {
             return start_task(allocator, work(), return 0u32);
         }",
        "T005",
        "0u32",
    );
    reject(
        "fn view_len(value: u32) -> u32 { return value; }
         fn main() -> unit { return unit; }",
        "N001",
        "fn view_len(value: u32) -> u32 { return value; }",
    );
}

#[test]
fn recursive_task_layouts_compile() {
    use crate::{compile_source, CompileMode};

    let dead = "async fn work(allocator: TaskAllocator) -> unit effects(allocate, release) {
        comptime for i in 0..0 { let child = start_task(allocator, work(allocator), return unit); }
        if false { let child = start_task(allocator, work(allocator), return unit); }
        comptime for j in 2..4 { if less_u32(j, 2) { let child = start_task(allocator, work(allocator), return unit); } }
        return unit;
        let child = start_task(allocator, work(allocator), return unit);
    }";
    assert!(compile_source(dead, CompileMode::Module).is_ok());

    let source = "async fn root(allocator: TaskAllocator) -> unit effects(allocate, release) { return start_task(allocator, a(allocator), return unit).await; }
        async fn a(allocator: TaskAllocator) -> unit effects(allocate, release) { return start_task(allocator, b(allocator), return unit).await; }
        async fn b(allocator: TaskAllocator) -> unit effects(allocate, release) { return start_task(allocator, a(allocator), return unit).await; }
        async fn c(allocator: TaskAllocator) -> unit effects(allocate, release) { return start_task(allocator, c(allocator), return unit).await; }";
    assert!(compile_source(source, CompileMode::Module).is_ok());
}

#[test]
fn task_bindings_require_an_advance_or_discard_on_each_exit_path() {
    let source = "async fn work() -> unit { return unit; }
        async fn parent(allocator: TaskAllocator) -> unit effects(allocate, release) {
            let child = start_task(allocator, work(), return unit);
            if is_complete(child) {}
            return unit;
            child.await;
        }";
    reject(source, "T006", "start_task(allocator, work(), return unit)");
    reject(
        "async fn work() -> unit { return unit; }
        async fn parent(allocator: TaskAllocator) -> unit effects(allocate, release) {
            let child = start_task(allocator, work(), return unit);
            if false { child.await; }
            return unit;
        }",
        "T006",
        "start_task(allocator, work(), return unit)",
    );
    let conditional = "async fn work() -> unit { return unit; }
        async fn parent(allocator: TaskAllocator, enabled: bool) -> unit effects(allocate, release) {
            let child = start_task(allocator, work(), return unit);
            if enabled { let _ = poll(child); }
            return unit;
        }";
    reject(
        conditional,
        "T006",
        "start_task(allocator, work(), return unit)",
    );
    accept(&conditional.replace(
        "return unit;\n        }",
        "cancel(child); return unit;\n        }",
    ));
    reject(
        &conditional.replace("return unit;\n        }", "return child.await;\n        }"),
        "T005",
        "child",
    );
    let looped = "async fn work() -> unit { return unit; }
        async fn parent(allocator: TaskAllocator) -> unit effects(allocate, release) {
            let child = start_task(allocator, work(), return unit);
            loop { child.await; }
        }";
    reject(looped, "T005", "child");
    accept(&source.replace(
        "return unit;\n            child.await;",
        "return child.await;",
    ));
    accept(
        "async fn work() -> unit { return unit; }
        fn discard(allocator: TaskAllocator) -> unit effects(allocate, release) { let _ = start_task(allocator, work(), return unit); let _ = start_task(allocator, work(), return unit); return unit; }",
    );
}

#[test]
fn constant_branch_exit_makes_following_task_construction_unreachable() {
    use crate::{compile_source, CompileMode};

    let source = "async fn work() -> unit { return unit; }
        async fn parent(allocator: TaskAllocator) -> unit effects(allocate, release) {
            if true { return unit; }
            let recursive = start_task(allocator, parent(allocator), return unit);
            let unused = start_task(allocator, work(), return unit);
            start_task(allocator, work(), return unit);
        }";
    compile_source(source, CompileMode::Module).unwrap();

    reject(
        "async fn work() -> unit { return unit; }
         async fn parent(allocator: TaskAllocator) -> unit effects(allocate, release) {
             let task = start_task(allocator, work(), return unit);
             if true { return unit; }
             task.await;
         }",
        "T006",
        "start_task(allocator, work(), return unit)",
    );
}

#[test]
fn suspended_frame_borrows_follow_constant_branches() {
    let source = "async fn work(flag: bool) -> u32 {
        var x = 1;
        region 'r {
            let r = borrow['r](x);
            yield;
            x = 2;
            if false { return *r; }
        }
        return x;
    }";
    accept(source);
    reject(&source.replace("if false", "if flag"), "B002", "x");
    accept(&source.replace("if false", "if flag").replace("x = 2;", ""));

    let awaited = format!(
        "async fn pause() -> unit {{ yield; return unit; }} {}",
        source
            .replace(
                "flag: bool) -> u32",
                "allocator: TaskAllocator, flag: bool) -> u32 effects(allocate, release)"
            )
            .replace("yield;", "start_task(allocator, pause(), return 0).await;")
    );
    accept(&awaited);
    reject(&awaited.replace("if false", "if flag"), "B002", "x");
}

#[test]
fn task_frames_exclude_immutable_locals_dead_at_suspension() {
    use crate::{compile_source, CompileMode};

    let ir = compile_source(
        "async fn work(input: u32) -> u32 {
            let before = add_wrapping_u32(input, 1);
            let across = add_wrapping_u32(before, 2);
            yield;
            let after = add_wrapping_u32(across, 3);
            return after;
        }",
        CompileMode::Module,
    )
    .unwrap();
    assert!(
        ir.contains("%ak.0.frame = type { i32, ptr, i32, i32 }"),
        "{ir}"
    );
}

#[test]
fn synchronous_task_advances_use_one_wake_slot_for_polls_only() {
    use crate::{compile_source, CompileMode};

    let ir = compile_source(
        "async fn work() -> unit { yield; return unit; }
        coroutine fn sequence() -> unit yields unit { yield; return unit; }
        fn drive(allocator: TaskAllocator) -> unit effects(allocate, release) {
            let future = start_task(allocator, work(), return unit);
            let counter = start_task(allocator, sequence(), return unit);
            comptime for i in 0..4 {
                let polled = poll(future);
                let resumed = resume(counter);
            }
            return unit;
        }",
        CompileMode::Module,
    )
    .unwrap();
    assert_eq!(ir.matches("alloca i64").count(), 1, "{ir}");
    assert_eq!(ir.matches("ptr %wake_scratch, i8 0)").count(), 4, "{ir}");
    assert_eq!(ir.matches("ptr null, i8 0)").count(), 4, "{ir}");
}

#[test]
fn task_boundaries_require_capabilities_and_effects() {
    let source = "async fn work() -> unit { return unit; }
        fn drive(allocator: TaskAllocator) -> unit effects(allocate, release) {
            let _ = start_task(allocator, work(), return unit);
            return unit;
        }";
    accept(source);
    reject(
        &source.replace(" effects(allocate, release)", ""),
        "E001",
        "start_task(allocator, work(), return unit)",
    );
    reject(
        &source.replace("start_task(allocator, work(), return unit)", "work()"),
        "T005",
        "work()",
    );
    reject(
        &source.replace("start_task(allocator,", "start_task(0,"),
        "E002",
        "0",
    );
    reject(
        &source.replace("work(), return unit", "work(), unit"),
        "T005",
        "unit",
    );
    reject(
        &source.replace("work(), return unit", "work(), return true"),
        "T001",
        "true",
    );
    reject(
        "async fn timer() -> unit effects(nondeterministic) { return sleep_ms(0, 1).await; }",
        "E002",
        "0",
    );
    reject(
        "extern \"c\" fn ak_task_runtime_alloc(size: usize) -> usize effects(foreign);",
        "C002",
        "extern \"c\" fn ak_task_runtime_alloc(size: usize) -> usize effects(foreign);",
    );
}

#[test]
fn checks_resource_enum_transfers_and_exit_obligations() {
    let types = "enum Slot { Full(u32, own Item), Empty }";
    accept(&format!(
        "{types} fn f(item: own Item) -> Slot {{ return Slot::Full(42, move(item)); }}
        fn g(slot: Slot, fallback: own Item) -> own Item {{
            if slot is .Empty {{ }}
            match move(slot) {{
                .Full(n, item) {{ let other = Slot::Full(n, move(fallback)); return finish(move(other), move(item)); }}
                .Empty {{ return move(fallback); }}
            }}
        }}
        fn finish(slot: Slot, fallback: own Item) -> own Item {{ return g(move(slot), move(fallback)); }}"
    ));
    reject(
        &format!("{types} fn f(slot: Slot) -> Slot {{ return slot; }}"),
        "O001",
        "slot",
    );
    reject(
        &format!("{types} fn f(slot: Slot) -> unit {{ match move(slot) {{ .Full(n, item) {{ return unit; }} .Empty {{ return unit; }} }} }}"),
        "O003",
        "return",
    );
    reject(
        &format!("{types} fn f(slot: Slot) -> bool {{ return move(slot) is .Empty; }}"),
        "O003",
        "move(slot)",
    );
    reject(
        &format!("{types} fn f(slot: Slot) -> Slot {{ let moved = move(slot); if slot is .Empty {{ }} return move(moved); }}"),
        "O001",
        "slot",
    );
    let task = "async fn f(slot: Slot) -> Slot { return move(slot); }";
    reject(&format!("{types} {task}"), "T005", task);
    reject(
        "enum Slot { Full(own Item, u32), Empty }
         async fn value() -> u32 { return 1; }
         fn consume(slot: Slot) -> unit { return consume(move(slot)); }
         async fn make(allocator: TaskAllocator) -> unit effects(allocate, release) {
             consume(Slot::Full(item(), start_task(allocator, value(), return unit).await));
             return unit;
         }
         fn item() -> own Item { return item(); }",
        "O003",
        "unit",
    );
}

#[test]
fn checks_exclusive_returns_and_temporary_reborrows() {
    let helpers = "
        fn write['r](x: &'r mut u32) -> unit { *x = 42; return unit; }
        fn echo['r](x: &'r mut u32) -> &'r mut u32 from(x) { return move(x); }
        fn pair['r](x: &'r mut u32, y: &'r mut u32) -> unit { return unit; }
        fn mix['r](x: &'r u32, y: &'r mut u32) -> unit { return unit; }
        fn keep['r](x: &'r mut u32, other: u32) -> &'r mut u32 from(x) { return move(x); }
    ";
    accept(&format!(
        "{helpers} fn forward['r](x: &'r mut u32) -> &'r mut u32 from(x) {{
            write(borrow_mut(x)); *x = 43; return echo(move(x));
        }}"
    ));
    reject(
        &format!("{helpers} fn f['r](x: &'r mut u32) -> unit {{ return pair(borrow_mut(x), borrow_mut(x)); }}"),
        "B002",
        "borrow_mut(x)",
    );
    reject(
        &format!("{helpers} fn f['r](x: &'r mut u32) -> unit {{ return mix(borrow(x), borrow_mut(x)); }}"),
        "B002",
        "borrow_mut(x)",
    );
    reject(
        &format!("{helpers} fn f['r](x: &'r mut u32) -> u32 {{ let y = keep(borrow_mut(x), 0); return *y; }}"),
        "B001",
        "keep(borrow_mut(x), 0)",
    );
    reject(
        &format!("{helpers} fn f['r](x: &'r mut u32, y: &'r mut u32) -> &'r mut u32 from(x) {{ return echo(move(y)); }}"),
        "B001",
        "echo(move(y))",
    );
    let through_loop = format!(
        "{helpers} fn f(flag: bool) -> u32 {{
            var value = 1;
            region 'r {{
                let forwarded = echo(borrow_mut['r](value));
                loop {{
                    if flag {{ write(borrow_mut(forwarded)); }} else {{}}
                    break;
                }}
                value = 3;
                return value;
            }}
        }}"
    );
    accept(&through_loop);
    reject(
        &through_loop.replace("loop {", "value = 3; loop {"),
        "B002",
        "value",
    );
}

#[test]
fn resource_moves_follow_argument_evaluation_and_task_failure_edges() {
    let source = "
fn inspect['r](item: &'r Item) -> u32 { return 1; }

fn consume(buffer: own Item) -> u32 effects(foreign, release) {
    return consume(move(buffer));
}
fn pair['r](buffer: &'r Item, n: u32) -> u32 { return n; }
fn first(a: u32, b: u32) -> u32 { return a; }
async fn work() -> unit { return unit; }
";
    accept(&format!(
        "{source} fn f(buffer: own Item) -> u32 effects(foreign, release) {{
            return first(inspect(borrow(buffer)), consume(move(buffer)));
        }}"
    ));
    reject(
        &format!(
            "{source} fn f(buffer: own Item) -> u32 effects(foreign, release) {{
                return pair(borrow(buffer), consume(move(buffer)));
            }}"
        ),
        "B002",
        "move(buffer)",
    );
    let task = format!(
        "{source}
fn f(buffer: own Item, allocator: TaskAllocator) -> u32
    effects(allocate, foreign, release) {{
    let _ = start_task(allocator, work(), return consume(move(buffer)));
    return consume(move(buffer));
}}
"
    );
    accept(&task);
    reject(
        &task.replace("return consume(move(buffer)));", "return 1);"),
        "O003",
        "1",
    );
}

#[test]
fn distinguishes_thread_bounds_and_preserves_borrow_origins() {
    accept(
        "fn shared['a, T: Sync](value: &'a T) -> &'a T from(value) { return value; }
         fn inspect['a, T: Sync](value: &'a T) -> &'a T from(value) {
             return shared(value);
         }
         fn local(value: u32) -> u32 {
             region 'r {
                 let view = inspect['r, u32](borrow['r](value));
                 return *view;
             }
         }",
    );
    reject(
        "fn shared['a, T: Sync](value: &'a T) -> unit { return unit; }
         fn inspect['a, T: Send](value: &'a T) -> unit { return shared(value); }",
        "T001",
        "value",
    );
    reject(
        "fn shared['a, T: Sync](value: &'a T) -> &'a T from(value) { return value; }
         fn invalid(value: u32) -> u32 { let view = shared(borrow(value)); return *view; }",
        "B001",
        "shared(borrow(value))",
    );
    reject(
        "fn local['a](value: &'a Item) -> unit { return unit; }
         fn invalid() -> unit { let entry = &local; return unit; }",
        "T001",
        "&local",
    );
}

#[test]
fn checks_native_ownership_and_callbacks() {
    reject(
        "fn leak(d: own Native[Reader]) -> unit { return unit; }",
        "O003",
        "return",
    );
    reject(
        r#"extern "c" fn close(d: own Native[Writer]) -> unit effects(foreign);
        fn f(d: own Native[Reader]) -> unit effects(foreign) {
            return unsafe { close(move(d)) };
        }"#,
        "T001",
        "move(d)",
    );
    reject(
        r#"extern "c" fn close(d: own Native[Writer]) -> unit effects(foreign);
        fn f(d: own Native[Writer]) -> unit effects(foreign) {
            unsafe { close(move(d)) };
            return unsafe { close(move(d)) };
        }"#,
        "O001",
        "move(d)",
    );
    for signature in [
        "records: u32, context: u64) -> u32 effects(block)",
        "records: u32, context: u64) -> u32 effects(foreign)",
        "records: u32, context: u64) -> u32 effects(allocate)",
        "records: u32, context: u32) -> u32",
    ] {
        reject(
            &format!(
                "fn process['r](data: &'r mut [u8], {signature} {{ return records; }}
            fn get() -> CBufferCallback {{ return &process; }}"
            ),
            "T001",
            "&process",
        );
    }
}

#[test]
fn parses_and_lowers_compact_scalar_math() {
    let source = "fn calc(a: f32, b: f32) -> bool { let x = -(a + 2.0f32) * b / 3.0f32; return x >= 0.0f32 and x != b; }";
    let ir = crate::compile_source(source, crate::CompileMode::Module).unwrap();
    assert!(ir.contains("fneg float"));
    assert!(ir.contains("fmul float"));
    assert!(ir.contains("fcmp oge float"));
    assert_eq!(
        crate::format_source("fn neg(x: f32) -> f32 { return -x; }").unwrap(),
        "fn neg(x: f32) -> f32 {\n    return -x;\n}\n"
    );
    assert!(crate::compile_source(
        "fn bad(a: bool) -> bool { return a + true; }",
        crate::CompileMode::Module
    )
    .is_err());
    for split_operator in ["< =", "! =", "= =", "> ="] {
        let source = format!("fn bad(a: u32, b: u32) -> bool {{ return a {split_operator} b; }}");
        assert!(
            crate::compile_source(&source, crate::CompileMode::Module).is_err(),
            "{source}"
        );
    }
    accept("fn compare_chain(a: u32, b: u32, flag: bool) -> bool { return a < b == flag; }");
    let errors =
        check_source("fn ordered_chain(a: u32, b: u32, c: u32) -> bool { return a < b < c; }");
    assert!(
        errors
            .items
            .iter()
            .any(|diagnostic| diagnostic.code == "T001"),
        "{errors:#?}"
    );
    accept("fn within(a: u32, b: u32, c: u32) -> bool { return a < b and b < c; }");
    accept("fn outside(a: u32, b: u32) -> bool { return (a < b) == false; }");
}

#[test]
fn formats_math_without_splitting_comparisons_or_merging_prefixes() {
    let source = "struct V{x:u32,y:u32}
        fn calc['r](a:V,b:V,p:&'r u32,i:u32)->bool{
            let v=V{x:-(a+b).x**p,y:a.y*-b.y};
            let values=[a.x,b.x];
            return v.x==v.y or a.x!=b.x and a.y<=b.y and a.x>=b.x and v.y>0 and v.x<values[i];
        }";
    let formatted = format_source(source).unwrap();
    assert!(
        formatted.contains("V { x: -(a + b).x * *p, y: a.y * -b.y };"),
        "{formatted}"
    );
    assert!(formatted.contains("v.x == v.y or a.x != b.x and a.y <= b.y and a.x >= b.x and v.y > 0 and v.x < values[i]"), "{formatted}");
    assert_eq!(format_source(&formatted).unwrap(), formatted);
    accept(&formatted);
}

#[test]
fn lowers_vector_component_math_and_explicit_matrix_products() {
    let source = r#"
        struct Vec3 { x: f32, y: f32, z: f32 }
        struct Matrix2 { m00: f32, m01: f32, m10: f32, m11: f32 }
        fn vector(a: Vec3, b: Vec3, scale: f32) -> Vec3 { return -a + b * scale; }
        fn scaled(value: Vec3, scale: f32) -> Vec3 { return scale * value; }
        fn shifted(value: Vec3, offset: f32) -> Vec3 { return value + offset; }
        fn matrix(a: Matrix2, b: Matrix2) -> Matrix2 { return a @ b; }
    "#;
    let ir = crate::compile_source(source, crate::CompileMode::Module).unwrap();
    assert!(ir.contains("fneg float"));
    assert!(ir.contains("fmul float"));
    assert!(ir.contains("fadd float"));
    assert!(ir.matches("insertvalue").count() >= 15, "{ir}");
    assert!(ir.matches("extractvalue %ak.struct.1").count() >= 8, "{ir}");

    for invalid in [
        "struct Empty {} fn bad(a: Empty) -> Empty { return a + a; }",
        "struct A { x: u32 } struct B { x: u32 } fn bad(a: A, b: B) -> A { return a * b; }",
        "struct Vec { x: u32 } fn bad(a: Vec) -> Vec { return a + 1u8; }",
        "struct Vec { x: u32 } fn bad(a: Vec) -> bool { return a == 1; }",
        "struct Vec[T: Numeric] { x: T } fn bad(a: Vec[u8], b: Vec[u16]) -> bool { return a != b; }",
        "struct Vec { x: u32 } fn bad(a: Vec) -> Vec { return 1u8 / a; }",
        "struct Vec { x: f32, y: u32 } fn bad(a: Vec) -> Vec { return -a; }",
        "struct Matrix { m00: f32, m01: f32, m10: f32 } fn bad(a: Matrix) -> Matrix { return a @ a; }",
        "struct Matrix { m00: u8, m01: u8, m10: u8, m22: u8 } fn bad(a: Matrix) -> Matrix { return a @ a; }",
        "struct Matrix { m00: f32 } fn bad(a: Matrix) -> Matrix { return a @ 2f32; }",
        "struct M { m00: u8 } struct V { x: u8, y: u8 } fn bad(a: M, v: V) -> V { return a @ v; }",
        "struct M { m00: u8 } struct V { x: u16 } fn bad(a: M, v: V) -> V { return v @ a; }",
        "struct V { x: u8, y: u8 } fn bad(v: V) -> V { return v @ v; }",
        "fn bad(a: u32) -> u32 { return a @ a; }",
        "fn bad(a: f32) -> f32 { return a + 2f64; }",
        "fn bad(a: f32) -> f32 { return 2u32 * a; }",
        "fn bad(a: bool) -> bool { return a < true; }",
        "fn bad(a: bool) -> bool { return -a; }",
        "struct Vec { x: f32, y: f32 } fn bad(a: Vec, b: Vec) -> Vec { return a < b; }",
    ] {
        let errors = crate::compile_source(invalid, crate::CompileMode::Module).unwrap_err();
        assert!(errors.items.iter().any(|d| d.code == "T001"), "{invalid}\n{errors:?}");
    }
}
