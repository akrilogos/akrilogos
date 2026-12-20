use std::{env, fs, path::PathBuf};

use akrilogos::{CompileMode, IncrementalCache, IncrementalStats, Project};

struct Workspace(PathBuf);

impl Workspace {
    fn new(name: &str) -> Self {
        let path = env::temp_dir().join(format!("ak-incremental-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, source: &str) {
        fs::write(self.0.join(name), source).unwrap();
    }

    fn load(&self) -> (Project, IncrementalCache) {
        let root = self.0.join("main.ak");
        let mut cache = IncrementalCache::open(Some(&self.0.join("cache")), &root);
        let project = Project::load_incremental(&root, &mut cache).unwrap();
        (project, cache)
    }

    fn compile(&self, mode: CompileMode) -> (String, IncrementalCache) {
        let (project, mut cache) = self.load();
        let ir = project.compile_incremental(mode, &mut cache).unwrap();
        assert_eq!(
            ir,
            Project::load(&self.0.join("main.ak"))
                .unwrap()
                .compile(mode)
                .unwrap()
        );
        (ir, cache)
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stats(
    parsed_files: usize,
    checked_functions: usize,
    generated_instances: usize,
) -> IncrementalStats {
    IncrementalStats {
        parsed_files,
        checked_functions,
        generated_instances,
    }
}

fn heavy_body() -> String {
    padding(20)
}

fn padding(statements: usize) -> String {
    (0..statements)
        .map(|index| format!("let pad{index}: u32 = {index}u32;\n"))
        .collect()
}

#[test]
fn local_edits_recheck_only_the_body_and_regenerate_requested_instances() {
    let project = Workspace::new("instances");
    project.write(
        "main.ak",
        r#"
mod helper;
use helper::choose;
fn main() -> u32 {
    let first: u32 = choose(1u32, 3u16);
    return choose(2u32, 4u32);
}
fn unused() -> Str { return "other"; }
"#,
    );
    let helper = r#"
pub fn choose[T: Copy](comptime value: u32, arg: T) -> u32 {
    $padding
    return primitive();
}
fn primitive() -> u32 { return 1u32; }
"#
    .replace("$padding", &heavy_body());
    project.write("helper.ak", &helper);

    let (cold, cache) = project.compile(CompileMode::Executable);
    assert_eq!(cache.stats(), &stats(2, 4, 4));
    cache.save();

    let (warm, cache) = project.compile(CompileMode::Executable);
    assert_eq!(cache.stats(), &stats(2, 3, 2));
    assert_eq!(cold, warm);
    cache.save();

    project.write("helper.ak", &format!("// moved source locations\n{helper}"));
    let (moved, cache) = project.compile(CompileMode::Executable);
    assert_eq!(cache.stats(), &stats(2, 3, 2));
    assert_eq!(cold, moved);
    cache.save();

    project.write(
        "helper.ak",
        &helper.replace("return primitive();", "return value;"),
    );
    let (edited, cache) = project.compile(CompileMode::Executable);
    assert_eq!(cache.stats(), &stats(2, 4, 3));
    assert_ne!(cold, edited);
    assert_eq!(edited.matches("define internal").count(), 3);
    cache.save();

    let (_, cache) = project.compile(CompileMode::Module);
    assert_eq!(cache.stats(), &stats(2, 3, 3));
}

#[test]
fn reused_checks_supply_inferred_types_for_new_ir_after_source_moves() {
    let project = Workspace::new("inferred-types");
    let source = r#"
fn main() -> u32 { return 0u32; }
fn identity[T: Copy](value: T) -> T { return value; }
fn unused() -> u16 {
    $padding
    return identity(42);
}
"#
    .replace("$padding", &heavy_body());
    project.write("main.ak", &source);
    let (_, cache) = project.compile(CompileMode::Executable);
    cache.save();

    project.write(
        "main.ak",
        &source.replace(
            "return identity",
            "// shift the literal and call\n    return identity",
        ),
    );
    let (ir, cache) = project.compile(CompileMode::Module);
    assert_eq!(cache.stats(), &stats(1, 2, 3));
    assert!(ir.contains("call i16 @ak."));
    assert!(ir.contains("(i16 42)"));
}

#[test]
fn reused_math_types_follow_tokens_when_comments_move_expressions() {
    let project = Workspace::new("moved-math");
    let source = r#"
struct Matrix { m00: u16, m01: u16, m10: u16, m11: u16 }
fn main() -> u32 { return 0; }
fn transform(a: Matrix, b: Matrix) -> u16 {
    $padding
    let product = a @ b;
    return (-product + 2 * a).m10;
}
"#
    .replace("$padding", &heavy_body());
    project.write("main.ak", &source);
    let (_, cache) = project.compile(CompileMode::Executable);
    cache.save();

    let moved = source
        .replace("let product", "// matrix product\n    let product")
        .replace("2 * a", "2 * // scale\n        a");
    project.write("main.ak", &moved);
    let (ir, cache) = project.compile(CompileMode::Module);
    assert_eq!(cache.stats(), &stats(1, 1, 2));
    assert!(ir.contains("mul i16"));
}

#[test]
fn failed_comptime_arithmetic_does_not_cache_an_ir_fragment() {
    let project = Workspace::new("comptime-division");
    let source = r#"
fn constant(comptime n: u32) -> u32 { return n; }
fn divide(comptime divisor: u32) -> u32 {
    $padding
    return constant(12 / divisor);
}
fn main() -> u32 { return divide(0); }
"#
    .replace("$padding", &heavy_body());
    for prefix in ["", "// shifted diagnostic\n"] {
        let shifted = format!("{prefix}{source}");
        project.write("main.ak", &shifted);
        let (loaded, mut cache) = project.load();
        let errors = loaded
            .compile_incremental(CompileMode::Executable, &mut cache)
            .unwrap_err();
        assert_eq!(errors.items.len(), 1);
        let error = &errors.items[0];
        assert_eq!(error.code, "T002");
        assert_eq!(&shifted[error.span.start..error.span.end], "divisor");
        assert!(error.message.contains("division by zero"));
        cache.save();
    }
    project.write("main.ak", &source.replace("divide(0)", "divide(3)"));
    let (ir, _) = project.compile(CompileMode::Executable);
    assert!(ir.contains("ret i32 4"), "{ir}");
}

#[test]
fn layout_and_signature_changes_invalidate_readers() {
    let project = Workspace::new("interfaces");
    project.write(
        "main.ak",
        r#"
mod helper;
use helper::get;
use helper::Result;
fn main() -> u32 {
    $padding
    let result: Result = get();
    match result {
        .A(value) { return value; }
        .B { return 0u32; }
    }
}
fn unrelated() -> u32 { return 3u32; }
"#
        .replace("$padding", &heavy_body())
        .as_str(),
    );
    let helper = format!(
        "pub enum Result {{ A(u32), B }}\npub fn get() -> Result {{ {} return Result::A(2u32); }}",
        heavy_body()
    );
    project.write("helper.ak", &helper);
    let (initial, cache) = project.compile(CompileMode::Module);
    cache.save();

    let reordered = helper.replace("A(u32), B", "B, A(u32)");
    project.write("helper.ak", &reordered);
    let (changed, cache) = project.compile(CompileMode::Module);
    assert_ne!(initial, changed);
    assert_eq!(cache.stats(), &stats(2, 3, 3));
    cache.save();

    project.write(
        "helper.ak",
        &reordered.replace("get() ->", "get(arg: u32) ->"),
    );
    let (invalid, mut cache) = project.load();
    let incremental = invalid.check_incremental(&mut cache);
    let cold = invalid.check();
    assert!(!cold.is_empty());
    assert_eq!(incremental, cold);
    assert_eq!(cache.stats(), &stats(2, 3, 0));
    assert_eq!(
        invalid.path_for(cold.items[0].span),
        project.0.join("main.ak")
    );
}

#[test]
fn missing_modules_and_corrupt_entries_cannot_reuse_a_successful_build() {
    let project = Workspace::new("recovery");
    project.write(
        "main.ak",
        &format!(
            "mod helper;\nfn main() -> u32 {{ {} return 0u32; }}",
            heavy_body()
        ),
    );
    project.write("helper.ak", "fn foo() -> u32 { return 1u32; }");
    let (_, cache) = project.compile(CompileMode::Executable);
    cache.save();

    fs::remove_file(project.0.join("helper.ak")).unwrap();
    let (missing, mut cache) = project.load();
    assert_eq!(missing.check_incremental(&mut cache), missing.check());
    assert!(!missing.check().is_empty());

    project.write("helper.ak", "fn foo() -> u32 { return 1u32; }");
    let mut damaged = 0;
    for entry in fs::read_dir(project.0.join("cache")).unwrap() {
        let path = entry.unwrap().path();
        if path
            .extension()
            .is_some_and(|extension| extension == "cache")
        {
            fs::write(path, b"truncated").unwrap();
            damaged += 1;
        }
    }
    assert_eq!(damaged, 2);
    let (_, cache) = project.compile(CompileMode::Executable);
    assert_eq!(cache.stats(), &stats(2, 2, 1));
}

#[test]
fn cheap_builds_leave_no_persistent_entries() {
    let project = Workspace::new("cheap");
    project.write("main.ak", "fn main() -> u32 { return 42u32; }");
    let (_, cache) = project.compile(CompileMode::Executable);
    cache.save();
    assert!(!project.0.join("cache").exists());
}

#[test]
fn cached_ir_checks_sources_and_rejects_source_output_paths() {
    let project = Workspace::new("cached-ir-snapshot");
    let root = project.0.join("main.ak");
    let output = project.0.join("program.ll");
    project.write(
        "main.ak",
        &format!(
            "mod helper;\nuse helper::helper;\nfn main() -> u32 {{ {} return helper(); }}",
            padding(300)
        ),
    );
    project.write("helper.ak", "pub fn helper() -> u32 { return 1u32; }");

    let (compiled, cache) = project.compile(CompileMode::Module);
    cache.save();
    let cache = IncrementalCache::open(Some(&project.0.join("cache")), &root);
    assert_eq!(
        Project::cached_ir(&root, &output, CompileMode::Module, &cache).as_deref(),
        Some(compiled.as_str())
    );
    assert!(Project::cached_check(&root, &cache));
    assert_eq!(
        Project::cached_ir(&root, &root, CompileMode::Module, &cache),
        None
    );

    project.write("helper.ak", "pub fn helper() -> u32 { return 2u32; }");
    assert_eq!(
        Project::cached_ir(&root, &output, CompileMode::Module, &cache),
        None
    );
    assert!(!Project::cached_check(&root, &cache));
}

#[test]
fn shifted_module_function_and_enum_indices_keep_cached_tasks() {
    let project = Workspace::new("shifted-indices");
    let main = "mod helper;\nuse helper::answer;\nfn main() -> u32 { return answer(); }";
    let helper = format!(
        "pub fn answer() -> u32 {{ {} let choice: Choice = Choice::Yes(12u32); \
         match choice {{ .Yes(value) {{ return primitive(value); }} }} }}\n\
         enum Choice {{ Yes(u32) }}\n\
         fn primitive(value: u32) -> u32 {{ return value; }}",
        heavy_body()
    );
    project.write("main.ak", main);
    project.write("helper.ak", &helper);
    let (initial, cache) = project.compile(CompileMode::Executable);
    cache.save();

    project.write("main.ak", &format!("mod before;\n{main}"));
    project.write(
        "before.ak",
        "enum Unrelated { A }\nfn unused() -> u32 { return 123u32; }",
    );
    let (shifted, cache) = project.compile(CompileMode::Executable);
    assert_eq!(shifted, initial);
    assert_eq!(cache.stats(), &stats(3, 3, 2));
    cache.save();

    project.write(
        "helper.ak",
        &format!("fn inserted() -> u32 {{ return 3u32; }}\n{helper}"),
    );
    let (shifted, cache) = project.compile(CompileMode::Executable);
    assert_eq!(shifted, initial);
    assert_eq!(cache.stats(), &stats(3, 4, 2));
}

#[test]
fn enum_payload_growth_invalidates_cached_callers() {
    let project = Workspace::new("enum-payload-growth");
    project.write(
        "main.ak",
        &format!(
            "mod helper; use helper::read; fn main() -> u32 {{ {}
             if read() is .End {{ return 0u32; }} return 1u32; }}",
            heavy_body()
        ),
    );
    let helper = "pub enum Reading { Value(u32), End }
                  pub fn read() -> Reading { return Reading::End; }";
    project.write("helper.ak", helper);
    let (initial, cache) = project.compile(CompileMode::Executable);
    cache.save();

    project.write(
        "helper.ak",
        &helper.replace("Value(u32)", "Value(u32, bool)"),
    );
    let (expanded, cache) = project.compile(CompileMode::Executable);
    assert_ne!(expanded, initial);
    assert_eq!(cache.stats(), &stats(2, 2, 2));
    cache.save();

    project.write(
        "helper.ak",
        &helper.replace("Value(u32)", "Value(own ByteBuffer)"),
    );
    let (edited, mut cache) = project.load();
    let expected = edited.check();
    assert!(
        expected
            .items
            .iter()
            .any(|diagnostic| diagnostic.code == "O003"),
        "{expected:?}"
    );
    assert_eq!(edited.check_incremental(&mut cache), expected);
    assert_eq!(
        edited
            .compile_incremental(CompileMode::Executable, &mut cache)
            .unwrap_err(),
        expected
    );
}

#[test]
fn warm_snapshots_skip_frontend_work_and_keep_current_diagnostic_locations() {
    let project = Workspace::new("snapshots");
    let main = "mod helper;\nuse helper::answer;\nfn main() -> u32 { return answer(); }";
    let helper = format!(
        "pub fn answer() -> u32 {{ let literal: f32 = 1.5f32; {} return 12u32; }}",
        padding(200)
    );
    project.write("main.ak", main);
    project.write("helper.ak", &helper);
    let (cold, cache) = project.compile(CompileMode::Executable);
    assert_eq!(cache.stats(), &stats(2, 2, 2));
    cache.save();

    let (warm, cache) = project.compile(CompileMode::Executable);
    assert_eq!(warm, cold);
    assert_eq!(cache.stats(), &stats(1, 0, 0));

    let (warm, mut cache) = project.load();
    assert!(warm.check_incremental(&mut cache).is_empty());
    assert_eq!(cache.stats(), &stats(1, 0, 0));

    project.write(
        "main.ak",
        &format!("// moved\n{}", main.replace("answer();", "answer(1u32);")),
    );
    let (invalid, mut cache) = project.load();
    let diagnostics = invalid.check_incremental(&mut cache);
    assert!(!diagnostics.is_empty());
    assert_eq!(diagnostics, invalid.check());
    assert_eq!(cache.stats(), &stats(1, 1, 0));

    project.write("main.ak", main);
    fs::remove_file(project.0.join("helper.ak")).unwrap();
    let (missing, mut cache) = project.load();
    assert!(missing
        .compile_incremental(CompileMode::Executable, &mut cache)
        .is_err());
}

#[test]
fn changing_a_returned_borrow_origin_rechecks_the_cached_caller() {
    let project = Workspace::new("borrow-origin");
    project.write(
        "main.ak",
        &format!(
            r#"
mod helper;
use helper::select;
fn main() -> u32 {{
    {}
    let left = 7;
    var right = 9;
    region 'r {{
        let chosen = select['r](borrow['r](left), borrow['r](right));
        right = 11;
        return *chosen;
    }}
}}
"#,
            padding(200)
        ),
    );
    let signature = "pub fn select['r](left: &'r u32, right: &'r u32) -> &'r u32";
    project.write(
        "helper.ak",
        &format!("{signature} from(left) {{ return left; }}"),
    );
    let (original, cache) = project.compile(CompileMode::Executable);
    cache.save();
    let (warm, cache) = project.compile(CompileMode::Executable);
    assert_eq!(warm, original);
    assert_eq!(cache.stats().checked_functions, 0);

    project.write(
        "helper.ak",
        &format!("{signature} from(right) {{ return right; }}"),
    );
    let (edited, mut cache) = project.load();
    let expected = edited.check();
    assert_eq!(expected.items.len(), 1, "{expected:?}");
    assert_eq!(expected.items[0].code, "B002");
    assert_eq!(edited.check_incremental(&mut cache), expected);
    cache.save();

    let (edited, mut cache) = project.load();
    assert_eq!(
        edited
            .compile_incremental(CompileMode::Executable, &mut cache)
            .unwrap_err(),
        expected
    );

    project.write(
        "helper.ak",
        &format!("{signature} from(left) {{ return left; }}"),
    );
    let (restored, _) = project.compile(CompileMode::Executable);
    assert_eq!(restored, original);
}

#[test]
fn task_frames_remap_symbols_when_fragments_are_reused() {
    let project = Workspace::new("task-frames");
    project.write(
        "main.ak",
        r#"
mod worker;
use worker::parent;
async fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) { return start_task(allocator, parent(allocator), return 99).await; }
"#,
    );
    let worker = r#"
pub async fn parent(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    $padding
    return start_task(allocator, child(), return 99).await;
}
async fn child() -> u32 {
    $padding
    yield;
    return 42;
}
"#
    .replace("$padding", &heavy_body());
    project.write("worker.ak", &worker);
    let (cold, cache) = project.compile(CompileMode::Executable);
    assert_eq!(cache.stats(), &stats(2, 3, 3));
    cache.save();

    let (warm, cache) = project.compile(CompileMode::Executable);
    assert_eq!(cache.stats(), &stats(2, 1, 1));
    assert_eq!(cold, warm);
    cache.save();

    project.write("worker.ak", &worker.replace("yield;", "yield; yield;"));
    let (edited, cache) = project.compile(CompileMode::Executable);
    assert_eq!(cache.stats(), &stats(2, 2, 2));
    assert_ne!(cold, edited);
}

#[test]
fn cached_recursive_tasks_remap_frame_constructors_and_cleanup() {
    let workspace = Workspace::new("recursive-task-symbols");
    workspace.write(
        "main.ak",
        &format!(
            "async fn a(allocator: TaskAllocator) -> unit effects(allocate, release) {{ {} return start_task(allocator, b(allocator), return unit).await; }}
             async fn b(allocator: TaskAllocator) -> unit effects(allocate, release) {{ {} return start_task(allocator, a(allocator), return unit).await; }}
             async fn main(allocator: TaskAllocator) -> unit effects(allocate, release) {{ return start_task(allocator, a(allocator), return unit).await; }}",
            heavy_body(),
            heavy_body()
        ),
    );
    let (cold, cache) = workspace.compile(CompileMode::Executable);
    cache.save();
    let (warm, cache) = workspace.compile(CompileMode::Executable);
    assert_eq!(cold, warm);
    assert_eq!(cache.stats(), &stats(1, 1, 1));
}

#[test]
fn exclusive_return_lifetime_and_origin_edits_agree_with_full_builds() {
    let workspace = Workspace::new("exclusive-return");
    let main = format!(
        "mod helper; use helper::select;
         fn main() -> u32 {{
             {}
             var left = 11u32;
             var right = 22u32;
             region 'r {{
                 let result = select['r, 'r](borrow_mut['r](left), borrow_mut['r](right));
                 right = 33u32;
                 return *result;
             }}
         }}",
        padding(200)
    );
    workspace.write("main.ak", &main);
    let helper = "pub fn select['a, 'b](left: &'a mut u32, right: &'b mut u32)
                  -> &'a mut u32 from(left) { return move(left); }";
    let run = |expected| {
        if std::process::Command::new("clang")
            .arg("--version")
            .output()
            .is_err()
        {
            return;
        }
        for profile in [&[][..], &["--release"][..]] {
            for incremental in [&[][..], &["--no-incremental"][..]] {
                let output = std::process::Command::new(env!("CARGO_BIN_EXE_ak"))
                    .current_dir(&workspace.0)
                    .env("XDG_CACHE_HOME", workspace.0.join("cli-cache"))
                    .arg("run")
                    .args(profile)
                    .args(incremental)
                    .arg("main.ak")
                    .output()
                    .unwrap();
                assert_eq!(
                    output.status.code(),
                    Some(expected),
                    "{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }
    };
    workspace.write("helper.ak", helper);
    let (initial, cache) = workspace.compile(CompileMode::Executable);
    cache.save();
    run(11);

    workspace.write(
        "helper.ak",
        &helper.replace(
            "-> &'a mut u32 from(left) { return move(left); }",
            "-> &'b mut u32 from(right) { return move(right); }",
        ),
    );
    let (edited, mut cache) = workspace.load();
    let expected = edited.check();
    assert_eq!(expected.items.len(), 1, "{expected:?}");
    assert_eq!(expected.items[0].code, "B002");
    assert_eq!(edited.check_incremental(&mut cache), expected);
    cache.save();
    let (edited, mut cache) = workspace.load();
    assert_eq!(
        edited
            .compile_incremental(CompileMode::Executable, &mut cache)
            .unwrap_err(),
        expected
    );
    workspace.write("main.ak", &main.replace("right = 33u32;", "left = 33u32;"));
    let (changed, cache) = workspace.compile(CompileMode::Executable);
    assert_ne!(initial, changed);
    cache.save();
    run(22);
}

#[test]
fn thread_bounds_follow_imported_enum_payload_changes() {
    let project = Workspace::new("thread-bounds");
    project.write(
        "main.ak",
        r#"
mod worker;
use worker::Message;
use worker::verify;
use std::collections::empty_array_list;
use std::collections::release_array_list;
use std::process::empty_command;

fn main() -> u32 effects(foreign, release) {
    verify[Message]();
    let queue: own ArrayList[u8] = empty_array_list();
    let answer = inspect(borrow(queue), 41u32);
    release_array_list(move(queue));
    return answer;
}

fn inspect['a, T: Sync, N: Copy](queue: &'a T, number: N) -> N {
    return number;
}
"#,
    );
    let worker = "pub enum Message { Value(own ByteBuffer), Empty }
                  pub fn verify[T: Send]() -> unit { return unit; }";
    project.write("worker.ak", worker);
    let (initial, cache) = project.compile(CompileMode::Executable);
    cache.save();
    let (warm, cache) = project.compile(CompileMode::Executable);
    assert_eq!(initial, warm);
    assert_eq!(cache.stats().checked_functions, 0);

    project.write(
        "worker.ak",
        &worker.replace(
            "Value(own ByteBuffer)",
            "Value(own ByteBuffer, own Command)",
        ),
    );
    let (edited, mut cache) = project.load();
    let diagnostics = edited.check_incremental(&mut cache);
    assert_eq!(diagnostics, edited.check());
    assert!(
        diagnostics.items.iter().any(|diagnostic| {
            diagnostic.code == "T001"
                && diagnostic.message.contains("Message::Value` payload 2")
                && diagnostic.message.contains("Command")
        }),
        "{diagnostics:?}"
    );
}

#[test]
fn imported_struct_field_changes_invalidate_cached_checks() {
    let project = Workspace::new("struct-field-change");
    let main = format!(
        r#"
mod model;
use model::Point;
use model::make;
fn main() -> u32 {{ {} let point: Point = make(); return point.x; }}
"#,
        padding(150)
    );
    project.write("main.ak", &main);
    let definition = format!(
        "pub struct Point {{ x: u32 }} pub fn make() -> Point {{ {} return Point {{ x: 17 }}; }}",
        padding(150)
    );
    project.write("model.ak", &definition);
    let (initial, cache) = project.compile(CompileMode::Executable);
    cache.save();
    let (warm, cache) = project.compile(CompileMode::Executable);
    assert_eq!(initial, warm);
    assert_eq!(cache.stats().checked_functions, 0);

    project.write(
        "model.ak",
        &definition
            .replace("x: u32", "y: u32")
            .replace("x: 17", "y: 17"),
    );
    let (changed, mut cache) = project.load();
    let diagnostics = changed.check_incremental(&mut cache);
    assert_eq!(diagnostics, changed.check());
    assert!(
        diagnostics.items.iter().any(|diagnostic| {
            diagnostic.code == "T001" && diagnostic.message.contains("unknown field `x`")
        }),
        "{diagnostics:?}"
    );
    assert!(cache.stats().checked_functions > 0);
}

#[test]
fn cached_thread_bound_reference_returns_preserve_target_types() {
    let project = Workspace::new("thread-bound-reference");
    let source = format!(
        "fn shared['a, T: Sync](value: &'a T) -> &'a T from(value) {{
             {} return value;
         }}
         fn read['a, T: Copy](value: &'a T) -> T {{
             {} let reference = shared(value); return *reference;
         }}
         fn main() -> u32 {{
             {} let value = 42u32;
             return read(borrow(value));
         }}",
        padding(200),
        padding(200),
        padding(200),
    );
    project.write("main.ak", &source);
    let (initial, cache) = project.compile(CompileMode::Executable);
    assert!(initial.contains("load i32, ptr"));
    cache.save();

    project.write("main.ak", &format!("// shifted source\n{source}"));
    let (warm, cache) = project.compile(CompileMode::Executable);
    assert_eq!(warm, initial);
    assert_eq!(cache.stats().checked_functions, 0);
    assert_eq!(cache.stats().generated_instances, 0);
    cache.save();

    project.write(
        "main.ak",
        &source.replace("let value = 42u32;", "let value = 42u8;"),
    );
    let (invalid, mut cache) = project.load();
    let expected = invalid.check();
    assert!(!expected.is_empty());
    assert_eq!(invalid.check_incremental(&mut cache), expected);
    project.write(
        "main.ak",
        &source
            .replace("let value = 42u32;", "let value = 42u8;")
            .replace("fn main() -> u32", "fn main() -> unit")
            .replace(
                "return read(borrow(value));",
                "let result = read(borrow(value)); return unit;",
            ),
    );
    let (changed, _) = project.compile(CompileMode::Executable);
    assert!(changed.contains("load i8, ptr"));
}

#[test]
fn reused_slice_types_follow_tokens_after_comment_edits() {
    let project = Workspace::new("moved-slices");
    let source = r#"
fn main() -> u32 { return 0; }
fn copy_halves(view: &mut [u32], middle: u32) -> bool {
    $padding
    match split_slice_at(move(view), middle) {
        .Split(left, right) { return slice_copy(left, right); }
        .OutOfBounds { return false; }
    }
}
"#
    .replace("$padding", &heavy_body());
    project.write("main.ak", &source);
    let (_, cache) = project.compile(CompileMode::Executable);
    cache.save();
    project.write(
        "main.ak",
        &source
            .replace("match split_slice_at", "// split\n    match split_slice_at")
            .replace(
                "slice_copy(left",
                "slice_copy( // destination\n        left",
            ),
    );
    let (ir, cache) = project.compile(CompileMode::Module);
    assert_eq!(cache.stats(), &stats(1, 1, 2));
    assert!(ir.contains("call void @llvm.memcpy.p0.p0.i64"));
}

#[test]
fn trait_selection_survives_edits_and_rejects_removed_or_incompatible_impls() {
    let project = Workspace::new("trait-selection");
    project.write(
        "main.ak",
        &format!(
            r#"
        mod api;
        mod instances;
        use api::dispatch;
        fn main() -> u32 {{ {} return dispatch(8u32); }}
    "#,
            padding(170)
        ),
    );
    let api = format!(
        r#"
        pub trait Measure {{ fn measure(value: Self) -> u32; }}
        pub fn dispatch[T: Measure + Copy](value: T) -> u32 {{
            {} return Measure::measure(value);
        }}
    "#,
        padding(150)
    );
    project.write("api.ak", &api);
    let integers = "impl Measure for u32 { fn measure(n: Self) -> u32 { return n + 3; } }";
    let booleans =
        "impl Measure for bool { fn measure(b: Self) -> u32 { return if b { 2 } else { 0 }; } }";
    let write =
        |items: &str| project.write("instances.ak", &format!("use crate::api::Measure; {items}"));
    write(&format!("{integers} {booleans}"));
    let (initial, cache) = project.compile(CompileMode::Executable);
    cache.save();
    let (warm, cache) = project.compile(CompileMode::Executable);
    assert_eq!(initial, warm);
    assert_eq!(cache.stats().generated_instances, 0);
    cache.save();

    // Both the selected symbol and the source order change.
    write(&format!("{booleans} {integers}"));
    let (reordered, cache) = project.compile(CompileMode::Executable);
    assert_eq!(initial, reordered);
    cache.save();
    write(&integers.replace("+ 3", "+ 17"));
    let (edited, cache) = project.compile(CompileMode::Executable);
    assert_ne!(edited, initial);
    cache.save();
    write(&integers.replace("+ 3", "+ 21"));
    let (body_only, cache) = project.compile(CompileMode::Executable);
    assert_ne!(edited, body_only);
    cache.save();

    let check_invalid = |reason: &str| {
        let (project, mut cache) = project.load();
        let diagnostics = project.check_incremental(&mut cache);
        assert_eq!(diagnostics, project.check());
        assert!(
            diagnostics.items.iter().any(|d| d.message.contains(reason)),
            "{diagnostics:?}"
        );
        assert!(project
            .compile_incremental(CompileMode::Executable, &mut cache)
            .is_err());
    };
    write(booleans);
    check_invalid("requires Measure");
    write(integers);
    project.write(
        "api.ak",
        &api.replace("measure(value: Self) -> u32", "measure(value: Self) -> u64"),
    );
    check_invalid("does not match the trait");
}

#[test]
fn cached_specializations_follow_nominal_ids_and_nested_layouts() {
    let project = Workspace::new("generic-layout");
    let root = format!(
        r#"
        mod model;
        use model::make;
        use model::identity;
        fn main() -> u32 {{ {} return identity(make()).item.value; }}
    "#,
        padding(170)
    );
    let model = format!(
        r#"
        struct Point {{ value: u32 }}
        struct Wrapper[T: Copy] {{ item: T }}
        pub fn make() -> Wrapper[Point] {{ return Wrapper {{ item: Point {{ value: 42 }} }}; }}
        pub fn identity[T: Copy](item: T) -> T {{ {} return item; }}
    "#,
        padding(180)
    );
    project.write("main.ak", &root);
    project.write("model.ak", &model);
    let (initial, cache) = project.compile(CompileMode::Executable);
    cache.save();
    project.write(
        "main.ak",
        &format!("struct Unrelated {{ value: bool }}\n{root}"),
    );
    let (shifted, cache) = project.compile(CompileMode::Executable);
    assert_ne!(initial, shifted);
    cache.save();
    project.write(
        "model.ak",
        &model
            .replace("value: u32", "flag: bool, value: u32")
            .replace("value: 42", "flag: true, value: 42"),
    );
    let (changed, cache) = project.compile(CompileMode::Executable);
    assert_ne!(changed, shifted);
    cache.save();
    project.write(
        "model.ak",
        &model
            .replace("value: u32", "value: bool")
            .replace("value: 42", "value: true"),
    );
    let (invalid, mut cache) = project.load();
    let result = invalid.check_incremental(&mut cache);
    assert_eq!(result, invalid.check());
    assert!(!result.is_empty());
}

#[test]
fn changed_projection_requirements_propagate_through_cached_generic_callers() {
    let project = Workspace::new("projection-erasure");
    let root = format!(
        r#"
        mod api;
        use api::Pair;
        use api::forward;
        fn main() -> u32 {{
            {}
            let left = Pair {{a:1u8, b:19}};
            let right = Pair {{a:1u64, b:23}};
            return forward(borrow(left)) + forward(borrow(right));
        }}
        "#,
        padding(170)
    );
    let api = format!(
        r#"
        pub struct Pair[T] {{ a:T, b:u32 }}
        pub fn forward[T](x:&Pair[T]) -> u32 {{
            {} return leaf(x);
        }}
        fn leaf[T](p:&Pair[T]) -> u32 {{
            {} return 21;
        }}
        "#,
        padding(140),
        padding(130)
    );
    project.write("main.ak", &root);
    project.write("api.ak", &api);
    let (erased, cache) = project.compile(CompileMode::Executable);
    assert_eq!(erased.matches("define internal ").count(), 3);
    cache.save();
    project.write("api.ak", &api.replace("return 21", "return *p.b"));
    let (projected, cache) = project.compile(CompileMode::Executable);
    assert_eq!(projected.matches("define internal ").count(), 5);
    assert!(projected.contains("getelementptr inbounds { i8, i32 }"));
    assert!(projected.contains("getelementptr inbounds { i64, i32 }"));
    cache.save();
    project.write("api.ak", &api);
    assert_eq!(project.compile(CompileMode::Executable).0, erased);
}

#[test]
fn concrete_literal_diagnostics_keep_current_spans_after_cached_token_reuse() {
    let workspace = Workspace::new("concrete-spans");
    let generic = format!(
        "pub fn narrow[T:Integer]() -> T {{ {} return 256; }}",
        padding(170)
    );
    workspace.write("model.ak", &generic);
    let root = format!(
        "mod model; use model::narrow; fn main()->u32 {{ {} let a = narrow[u16](); return 0; }}",
        padding(160)
    );
    workspace.write("main.ak", &root);
    workspace.compile(CompileMode::Executable).1.save();

    for offset in ["// moved once\n", "\n\n// shifted again\n"] {
        let model = format!("{offset}{generic}");
        workspace.write("model.ak", &model);
        let main = root.replace("u16", "u8");
        workspace.write("main.ak", &main);
        let (project, mut cache) = workspace.load();
        let errors = project.check_incremental(&mut cache);
        assert_eq!(errors, project.check());
        assert_eq!(errors.items.len(), 1);
        let error = &errors.items[0];
        assert_eq!(error.code, "T001");
        assert_eq!(&model[error.span.start..error.span.end], "256");
        let related = error.related[0].span;
        assert_eq!(&main[related.start..related.end], "narrow[u8]()");
        assert_eq!(
            project
                .compile_incremental(CompileMode::Executable, &mut cache)
                .unwrap_err(),
            errors
        );
        cache.save();
    }
    workspace.write("main.ak", &root);
    workspace.compile(CompileMode::Executable);
}
