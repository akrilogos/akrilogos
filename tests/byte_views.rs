#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::{fs, path::PathBuf, process::Command};

use akrilogos::Project;

#[path = "support/allocator.rs"]
mod allocator;

#[path = "support/sanitizers.rs"]
mod sanitizers;

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("ak-byte-views-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn byte_view_loans_follow_evaluation_and_control_flow() {
    let dir = TestDir::new("loans");
    let root = dir.0.join("main.ak");
    let cases = [
        ("left;", "B002", "left"),
        ("let n: u32 = view_len(view);", "B002", "view"),
        ("let n: u32 = view_len(move(left));", "T001", "move(left)"),
        ("let value = load_byte(left);", "T001", "load_byte(left)"),
        ("let ok = store_byte(left, 0u32);", "T001", "store_byte(left, 0u32)"),
        ("let ok: bool = both['r](move(left), move(left));", "B002", "move(left)"),
        ("let n: u32 = view_len(left); left = move(right);", "T001", "left"),
        ("let n: u32 = view_len(right); let ok: bool = store_byte(left, index['r](move(left)), 0u8);", "B002", "move(left)"),
        ("let ok: bool = store_byte(left, 0u32, byte['r](move(left)));", "B002", "move(left)"),
        ("let n: u32 = view_len(right); let ok: bool = store_byte(left, index_buffer['r](borrow_mut['r](buffer)), 0u8);", "B002", "borrow_mut['r](buffer)"),
        ("let ok: bool = both_index['r](move(left), index_buffer['r](borrow_mut['r](buffer)));", "B002", "borrow_mut['r](buffer)"),
        ("let descended: &'r mut [u8] = move(right); clear_bytes['r](borrow_mut['r](buffer)); let n: u32 = view_len(descended);", "B002", "borrow_mut['r](buffer)"),
        ("release_byte_buffer(move(buffer)); let n: u32 = view_len(right);", "B002", "move(buffer)"),
        ("region 's { let bytes: &'s mut [u8] = move(right); }", "B001", "move(right)"),
        ("clear_bytes['r](borrow_mut['r](buffer)); if flag { let n: u32 = view_len(left); } else {}", "B002", "borrow_mut['r](buffer)"),
        ("match split_bytes_mut(move(left), 4294967295u32) { .Split(a, b) {} .OutOfBounds { clear_bytes['r](borrow_mut['r](buffer)); let n: u32 = view_len(right); } }", "B002", "borrow_mut['r](buffer)"),
        ("match split_bytes_mut(move(left), 0u32) { .Split(a, b) {} }", "T004", "match split_bytes_mut(move(left), 0u32) { .Split(a, b) {} }"),
        ("match split_bytes_mut(move(left), 0u32) { .Split(a, a) {} .OutOfBounds {} }", "T004", ".Split(a, a) {}"),
        ("match split_bytes_mut(move(left), 0u32) { .Split(a, b) {} .OutOfBounds {} .OutOfBounds {} }", "T004", ".OutOfBounds {}"),
        ("match split_bytes_mut(move(left), 0u32) {}", "T004", "match split_bytes_mut(move(left), 0u32) {}"),
        ("match split_bytes_mut(move(left), 0u32) { Split(a, b) {} .OutOfBounds {} }", "S001", "Split"),
        ("loop { let n: u32 = view_len(left); clear_bytes['r](borrow_mut['r](buffer)); continue; }", "B002", "borrow_mut['r](buffer)"),
        ("return move(left);", "B001", "move(left)"),
        ("let ok: bool = both['r](move(left), move(right));", "", ""),
        ("loop { let n: u32 = view_len(left); clear_bytes['r](borrow_mut['r](buffer)); break; }", "", ""),
        ("match split_bytes_mut(move(left), 4294967295u32) { .Split(a, b) {} .OutOfBounds { let n: u32 = view_len(right); clear_bytes['r](borrow_mut['r](buffer)); } }", "", ""),
    ];
    let helpers = "
use std::bytes::clear_bytes;
use std::bytes::release_byte_buffer;
fn index['r](v: &'r mut [u8]) -> u32 { return view_len(v); }
fn byte['r](v: &'r mut [u8]) -> u8 { return 0u8; }
fn index_buffer['r](v: &'r mut ByteBuffer) -> u32 { return 0u32; }
fn both['r](a: &'r mut [u8], b: &'r mut [u8]) -> bool { return true; }
fn both_index['r](a: &'r mut [u8], at: u32) -> bool { return true; }
";
    let check = |source: &str, rule: &str, snippet: &str| {
        fs::write(&root, source).unwrap();
        let diagnostics = Project::load(&root).unwrap().check();
        if rule.is_empty() {
            assert!(diagnostics.is_empty(), "{source}\n{:?}", diagnostics.items);
        } else {
            assert!(
                diagnostics.items.iter().any(|diagnostic| {
                    diagnostic.code == rule
                        && &source[diagnostic.span.start..diagnostic.span.end] == snippet
                }),
                "{source}\n{:?}",
                diagnostics.items
            );
        }
        diagnostics
    };
    for (body, rule, snippet) in cases {
        let source = format!(
            "{helpers}
fn exercise(input: own ByteBuffer, flag: bool) -> unit effects(foreign, release) {{
    var buffer: own ByteBuffer = move(input);
    region 'r {{
        let view: &'r mut [u8] = view_bytes_mut['r](borrow_mut['r](buffer));
        match split_bytes_mut(move(view), 0u32) {{
            .Split(left, right) {{ {body} }}
            .OutOfBounds {{}}
        }}
        release_byte_buffer(move(buffer));
    }}
    return unit;
}}"
        );
        check(&source, rule, snippet);
    }
    let prefix = format!(
        "{helpers}
fn exercise(input: own ByteBuffer) -> unit effects(foreign, release) {{
    var buffer: own ByteBuffer = move(input);
    region 'r {{"
    );
    let split_during_operand_evaluation = format!(
        "{prefix}
        let view: &'r mut [u8] = view_bytes_mut['r](borrow_mut['r](buffer));
        match split_bytes_mut(move(view), index_buffer['r](borrow_mut['r](buffer))) {{
            .Split(left, right) {{}}
            .OutOfBounds {{}}
        }}
        release_byte_buffer(move(buffer));
    }}
    return unit;
}}"
    );
    let diagnostics = check(
        &split_during_operand_evaluation,
        "B002",
        "borrow_mut['r](buffer)",
    );
    let conflict = diagnostics.items.iter().find(|d| d.code == "B002").unwrap();
    assert_eq!(
        conflict
            .related
            .iter()
            .map(|related| (
                &split_during_operand_evaluation[related.span.start..related.span.end],
                related.message
            ))
            .collect::<Vec<_>>(),
        [
            ("borrow_mut['r](buffer)", "exclusive borrow starts here"),
            ("move(view)", "this use keeps the borrow active"),
        ]
    );
    check(
        &format!(
            "{prefix}
        loop {{
            let view: &'r mut [u8] = view_bytes_mut['r](borrow_mut['r](buffer));
            match split_bytes_mut(move(view), 0u32) {{
                .Split(left, right) {{ let ok: bool = both['r](move(left), move(right)); continue; }}
                .OutOfBounds {{ break; }}
            }}
        }}
        release_byte_buffer(move(buffer));
    }}
    return unit;
}}"
        ),
        "",
        "",
    );
    check(
        "fn f['r](v: &'r mut [u8]) -> &'r mut [u8] { return move(v); }",
        "B001",
        "fn f['r](v: &'r mut [u8]) -> &'r mut [u8] { return move(v); }",
    );
    check(
        "extern \"c\" fn f['r](v: &'r mut [u8]) -> unit effects(foreign);",
        "",
        "",
    );
}

#[test]
fn native_byte_views_use_initialized_ranges_across_modules() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("native");
    fs::write(dir.0.join("main.ak"), include_str!("byte_views/main.ak")).unwrap();
    fs::write(
        dir.0.join("kernel.ak"),
        include_str!("byte_views/kernel.ak"),
    )
    .unwrap();
    for flags in [&[][..], &["--release"][..]] {
        let output = Command::new(env!("CARGO_BIN_EXE_ak"))
            .current_dir(&dir.0)
            .arg("run")
            .args(flags)
            .arg("main.ak")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{:?}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let ir = Project::load(&dir.0.join("main.ak"))
        .unwrap()
        .compile(akrilogos::CompileMode::Executable)
        .unwrap();
    assert!(ir.contains("call { ptr, i32 } @__akrt.view(ptr"));
    assert!(ir.contains("icmp ule i32"));
    assert!(ir.contains("getelementptr inbounds i8"));
    assert!(ir.contains("load i8, ptr"));
    assert!(ir.contains("store i8 "));
    if std::env::var("AK_TEST_SANITIZERS").as_deref() == Ok("address,undefined") {
        fs::write(dir.0.join("main.ll"), ir).unwrap();
        sanitizers::run(&dir.0, "address,undefined", &[]);
    }
}

#[test]
fn native_byte_view_reads_preserved_bytes_after_failed_growth_and_retry() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("failed-growth");
    let root = dir.0.join("main.ak");
    fs::write(&root, include_str!("byte_views/failure.ak")).unwrap();
    fs::write(
        dir.0.join("failure.c"),
        include_str!("byte_views/failure.c"),
    )
    .unwrap();
    let project = Project::load(&root).unwrap();
    let ir = project.compile(akrilogos::CompileMode::Executable).unwrap();
    fs::write(dir.0.join("main.ll"), ir).unwrap();
    allocator::use_wrapped_allocator(&dir.0.join("main.ll"));
    let mode = std::env::var("AK_TEST_SANITIZERS").ok();
    sanitizers::run_with_link_flags(
        &dir.0,
        mode.as_deref(),
        &[std::path::Path::new("failure.c")],
        &["-Wl,--wrap=realloc", "-Wl,--wrap=free"],
    );
}

#[test]
fn native_buffer_callback_runs_on_a_joined_worker() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("callback");
    let root = dir.0.join("main.ak");
    fs::write(&root, include_str!("byte_views/callback.ak")).unwrap();
    fs::write(
        dir.0.join("callback.c"),
        include_str!("byte_views/callback.c"),
    )
    .unwrap();
    let ir = Project::load(&root)
        .unwrap()
        .compile(akrilogos::CompileMode::Executable)
        .unwrap();
    fs::write(dir.0.join("main.ll"), ir).unwrap();
    let mode = std::env::var("AK_TEST_SANITIZERS").ok();
    sanitizers::run_with_link_flags(
        &dir.0,
        mode.as_deref(),
        &[std::path::Path::new("callback.c")],
        &[],
    );
}
