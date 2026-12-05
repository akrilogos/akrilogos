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
fn checks_examples_directly_from_the_spec() {
    let examples: Vec<_> = include_str!("../docs/syntax.md")
        .split("```ak\n")
        .skip(1)
        .map(|example| example.split_once("```").unwrap().0)
        .collect();
    assert_eq!(examples.len(), 5);
    accept(examples[0]);
    reject(examples[1], "B002", "n");
    accept(examples[2]);
    accept(examples[3]);
    accept(examples[4]);
    for example in examples {
        assert_eq!(format_source(example).unwrap(), example);
    }
}

#[test]
fn checks_conditional_sugar_with_the_existing_control_flow_rules() {
    accept("fn f() -> u32 { if false { return 1u32; } else if true { return 2u32; } else { return 3u32; } }");
    reject("fn f() -> unit { if true { return unit; } }", "T003", "}");
    reject(
        "fn f() -> unit { while true { return unit; } }",
        "T003",
        "}",
    );
    reject(
        "fn f() -> unit { while 1u32 { break; } return unit; }",
        "T001",
        "1u32",
    );
    reject(
        "fn consume(item: own Item) -> unit { return consume(move(item)); } fn f(item: own Item) -> unit { if true { consume(move(item)); } consume(move(item)); return unit; }",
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
    reject("fn consume(item: own Item) -> unit { return consume(move(item)); } fn f(item: own Item) -> unit { if true { consume(move(item)); } else {} return unit; }", "O004", "}");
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
