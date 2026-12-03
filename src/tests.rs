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
fn checks_syntax_names_and_literal_ranges() {
    accept("fn f() -> u8 { let a: u8 = 255u8; return copy(a); }");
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
    reject("fn f(a: u8) -> u8 { return a; }", "S001", ";");
    reject(
        "fn f() -> u8 { if true { let a: u8 = 1u8; } else {} return copy(a); }",
        "N001",
        "a",
    );
    reject("fn f() -> u8 { return absent(); }", "N001", "absent()");
    reject("fn f() -> u8 { return 1u32; }", "T001", "1u32");
    reject(
        "fn f() -> unit { let a: u8 = 1u8; a = 2u8; return unit; }",
        "T001",
        "a",
    );
}

#[test]
fn checks_enum_construction_and_match_flow() {
    let declaration = "enum Status { Value(u32), Empty }";
    reject(
        &format!("{declaration} fn f() -> Status {{ return Status::Value(true); }}"),
        "T001",
        "true",
    );
    let missing = "match copy(status) { Status::Value(value) { return copy(value); } }";
    reject(
        &format!("{declaration} fn f(status: Status) -> u32 {{ {missing} }}"),
        "T004",
        missing,
    );
    let duplicate = "Status::Empty {}";
    reject(
        &format!("{declaration} fn f(status: Status) -> unit {{ match copy(status) {{ Status::Value(value) {{}} Status::Empty {{}} {duplicate} }} return unit; }}"),
        "T004",
        duplicate,
    );
    let wrong_payload = "Status::Value {}";
    reject(
        &format!("{declaration} fn f(status: Status) -> unit {{ match copy(status) {{ {wrong_payload} Status::Empty {{}} }} return unit; }}"),
        "T004",
        wrong_payload,
    );
    reject(
        &format!("{declaration} fn f(status: Status) -> unit {{ match copy(status) {{ Status::Value(value) {{}} Status::Empty {{}} }} let escaped: u32 = copy(value); return unit; }}"),
        "N001",
        "value",
    );
    reject(
        &format!("{declaration} fn f(item: own Item, status: Status) -> own Item {{ match copy(status) {{ Status::Value(value) {{ let other: own Item = move(item); }} Status::Empty {{}} }} return move(item); }}"),
        "O003",
        "}",
    );
    reject("enum Status { Value, Value }", "N001", "Value");
    reject(
        "enum Status { Recursive(Status) }",
        "T001",
        "Recursive(Status)",
    );
}

#[test]
fn checks_compile_time_arguments_and_effect_bounds() {
    accept("fn f(comptime a: u8) -> u8 { return copy(a); } fn g(comptime b: u8) -> u8 { return f(comptime copy(b)); }");
    reject("fn f(comptime a: u8) -> u8 { return copy(a); } fn g(b: u8) -> u8 { return f(comptime copy(b)); }", "T002", "copy(b)");
    reject(
        "fn f(comptime a: u8) -> u8 { return copy(a); } fn g() -> u8 { return f(1u8); }",
        "T002",
        "1u8",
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
    let caller = "fn f() -> u32 effects(foreign) { let byte: u8 = 42u8; region 'read { return read_byte['read](borrow['read](byte)); } }";
    accept(&format!("{declaration}\n{caller}"));
    assert_eq!(
        format_source(declaration).unwrap(),
        format!("{declaration}\n")
    );
    reject(
        &format!("{declaration}\n{}", caller.replace(" effects(foreign)", "")),
        "E001",
        "read_byte['read](borrow['read](byte))",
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
        "fn f(item: own Item) -> own Item { return copy(item); }",
        "O001",
        "copy(item)",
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
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r mut u8 = borrow_mut['r](x); let next: &'r mut u8 = move(view); *next = 2u8; } return copy(x); }");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r mut u8 = borrow_mut['r](x); let next: &'r mut u8 = move(view); return copy(*view); } }", "B002", "*view");
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { if true { let view: &'r u8 = borrow['r](x); } else {} x = 2u8; } return copy(x); }");
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { loop { x = 2u8; let view: &'r u8 = borrow['r](x); continue; } } }");
    accept("fn f() -> u8 { var x: u8 = 1u8; loop { region 'r { let view: &'r u8 = borrow['r](x); break; } } x = 2u8; return copy(x); }");
    accept("fn f() -> u8 { var x: u8 = 1u8; loop { region 'r { let view: &'r u8 = borrow['r](x); continue; } } }");
    reject("fn f() -> unit { region 'r { let x: u8 = 1u8; let view: &'r u8 = borrow['r](x); } return unit; }", "B001", "borrow['r](x)");
}

#[test]
fn checks_borrows_through_last_use() {
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); let previous: u8 = copy(*view); x = 2u8; } return copy(x); }");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); x = 2u8; return copy(*view); } }", "B002", "x");
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r mut u8 = borrow_mut['r](x); let next: &'r mut u8 = move(view); *next = 2u8; x = 3u8; } return copy(x); }");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r mut u8 = borrow_mut['r](x); let next: &'r mut u8 = move(view); x = 3u8; return copy(*next); } }", "B002", "x");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); let alias: &'r u8 = copy(view); x = 2u8; return copy(*alias); } }", "B002", "x");
    accept("fn f() -> u8 { var x: u8 = 1u8; let y: u8 = 3u8; region 'r { var view: &'r u8 = borrow['r](x); x = 2u8; view = borrow['r](y); return copy(*view); } }");
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); x = copy(*view); } return copy(x); }");
    reject("fn f(x: own Item) -> own Item { region 'r { let view: &'r Item = borrow['r](x); let moved: own Item = move(x); let alias: &'r Item = copy(view); return move(moved); } }", "B002", "move(x)");
}

#[test]
fn checks_borrow_liveness_on_control_flow_edges() {
    accept("fn f(flag: bool) -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); if copy(flag) { return copy(*view); } else { x = 2u8; } } return copy(x); }");
    reject("fn f(flag: bool) -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); x = 2u8; if copy(flag) { return copy(*view); } else { return 0u8; } } }", "B002", "x");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); loop { let previous: u8 = copy(*view); x = 2u8; continue; } } }", "B002", "x");
    accept("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); loop { let previous: u8 = copy(*view); x = 2u8; break; } } return copy(x); }");
    reject("fn f() -> u8 { var x: u8 = 1u8; region 'r { let view: &'r u8 = borrow['r](x); loop { x = 2u8; break; } return copy(*view); } }", "B002", "x");
    accept("fn f(flag: bool) -> u8 { var x: u8 = 1u8; region 'r { loop { let view: &'r u8 = borrow['r](x); let previous: u8 = copy(*view); x = 2u8; if copy(flag) { break; } else {} } } return copy(x); }");
}

#[test]
fn checks_borrow_liveness_across_calls() {
    let helpers = "
fn id['r](value: &'r u8) -> &'r u8 from(value) { return copy(value); }
fn pair['r](a: &'r u8, b: &'r mut u8) -> u8 { *b = 2u8; return copy(*a); }
fn read['r](value: &'r u8) -> u8 { return copy(*value); }
fn write['r](value: &'r mut u8) -> u8 { *value = 2u8; return copy(*value); }
fn first(a: u8, b: u8) -> u8 { return copy(a); }
";
    reject(&format!("{helpers} fn f() -> u8 {{ var x: u8 = 1u8; region 'r {{ let alias: &'r u8 = id['r](borrow['r](x)); x = 2u8; return copy(*alias); }} }}"), "B002", "x");
    reject(&format!("{helpers} fn f() -> u8 {{ var x: u8 = 1u8; region 'r {{ return pair['r](id['r](borrow['r](x)), borrow_mut['r](x)); }} }}"), "B002", "borrow_mut['r](x)");
    accept(&format!("{helpers} fn f() -> u8 {{ var x: u8 = 1u8; region 'r {{ return first(read['r](borrow['r](x)), write['r](borrow_mut['r](x))); }} }}"));
}

#[test]
fn checks_return_reference_provenance() {
    accept("fn f['r](left: &'r u8, right: &'r u8) -> &'r u8 from(left, right) { var view: &'r u8 = copy(left); if true { view = copy(right); } else {} return copy(view); }");
    reject("fn f['r](left: &'r u8, right: &'r u8) -> &'r u8 from(left) { var view: &'r u8 = copy(left); if true { view = copy(right); } else {} return copy(view); }", "B001", "copy(view)");
    reject("fn id['r](value: &'r u8) -> &'r u8 from(value) { return copy(value); } fn f['r](left: &'r u8, right: &'r u8) -> &'r u8 from(left) { return id['r](copy(right)); }", "B001", "id['r](copy(right))");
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
