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
