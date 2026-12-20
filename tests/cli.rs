#[path = "support/sanitizers.rs"]
mod sanitizers;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = env::temp_dir().join(format!("ak-cli-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn ak(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ak"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn succeeded(output: Output) {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn new_packages_are_discovered_and_report_package_relative_paths() {
    let dir = TestDir::new("check");
    succeeded(ak(&dir.0, &["new", "demo"]));
    assert!(!ak(&dir.0, &["new", "demo"]).status.success());

    let package = dir.0.join("demo");
    let source = package.join("src");
    succeeded(ak(&source, &["c"]));
    succeeded(ak(&source, &["b", "--emit-llvm"]));
    assert!(package.join("target/debug/demo.ll").is_file());

    fs::write(
        source.join("main.ak"),
        "fn main() -> unit { return false; }",
    )
    .unwrap();
    let from_child = ak(&source, &["check", "--json"]);
    let by_manifest = ak(
        &dir.0,
        &["check", "--manifest-path", "demo/Ak.toml", "--json"],
    );
    assert_eq!(from_child.status.code(), Some(1));
    assert_eq!(by_manifest.status.code(), Some(1));
    assert_eq!(from_child.stdout, by_manifest.stdout);
    let report: serde_json::Value = serde_json::from_slice(&from_child.stdout).unwrap();
    assert_eq!(report["diagnostics"][0]["primary"]["path"], "src/main.ak");
}

#[test]
fn checks_compress_without_importing_other_standard_modules() {
    let dir = TestDir::new("compress-import");
    fs::write(
        dir.0.join("case.ak"),
        "use std::compress::compress; fn main() -> unit { return unit; }",
    )
    .unwrap();
    let output = ak(&dir.0, &["check", "--json", "--no-incremental", "case.ak"]);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["diagnostics"], serde_json::json!([]));
    succeeded(output);
}

#[test]
fn replays_borrow_diagnostics_with_and_without_related_spans() {
    let dir = TestDir::new("borrow-snapshot");
    fs::write(
        dir.0.join("case.ak"),
        "fn f() -> u8 { var x: u8 = 1u8; region 'r { let r: &'r u8 = borrow['r](x); x = 2u8; return *r; } }",
    )
    .unwrap();
    let check = ak(&dir.0, &["check", "case.ak"]);
    assert_eq!(check.status.code(), Some(1));
    let output = String::from_utf8(check.stdout).unwrap();
    assert!(output.contains("shared borrow starts here"));
    assert!(output.contains("this use keeps the borrow active"));

    let snapshot = ak(&dir.0, &["snapshot", "case.ak"]);
    assert!(snapshot.status.success());
    let mut value: serde_json::Value = serde_json::from_slice(&snapshot.stdout).unwrap();
    assert_eq!(value["snapshot_version"], 1);
    assert_eq!(value["expected"]["diagnostics"][0]["rule_id"], "B002");
    assert_eq!(
        value["expected"]["diagnostics"][0]["related"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    fs::write(dir.0.join("case.json"), snapshot.stdout).unwrap();
    succeeded(ak(&dir.0, &["replay", "case.json"]));

    value["expected"]["diagnostics"][0]["related"] = serde_json::json!([]);
    fs::write(dir.0.join("case.json"), value.to_string()).unwrap();
    assert_eq!(ak(&dir.0, &["replay", "case.json"]).status.code(), Some(1));

    value["snapshot_version"] = 2.into();
    fs::write(dir.0.join("case.json"), value.to_string()).unwrap();
    assert_eq!(ak(&dir.0, &["replay", "case.json"]).status.code(), Some(2));
}

#[test]
fn replays_cross_module_effect_diagnostics_without_the_package() {
    let dir = TestDir::new("package-snapshot");
    succeeded(ak(&dir.0, &["new", "demo"]));
    let src = dir.0.join("demo/src");
    let main = "mod helper; use helper::work; fn main() -> unit { return work(); }";
    fs::write(
        src.join("main.ak"),
        main.replace("-> unit", "-> unit effects(io)"),
    )
    .unwrap();
    fs::write(
        src.join("helper.ak"),
        "use std::num::min_u32; pub fn work() -> unit effects(io) { let n = min_u32(1u32, 2u32); return unit; }",
    )
    .unwrap();

    let passing = ak(&src, &["snapshot"]);
    assert!(passing.status.success(), "{:?}", passing.stderr);
    let passing_report: serde_json::Value = serde_json::from_slice(&passing.stdout).unwrap();
    assert_eq!(
        passing_report["expected"]["diagnostics"],
        serde_json::json!([])
    );
    fs::write(dir.0.join("passing.json"), passing.stdout).unwrap();

    fs::write(src.join("main.ak"), main).unwrap();
    let check = ak(&src, &["check", "--json", "--no-incremental"]);
    assert_eq!(check.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    let span = report["diagnostics"][0]["primary"].clone();
    let start = span["start"].as_u64().unwrap() as usize;
    let end = span["end"].as_u64().unwrap() as usize;
    assert_eq!(report["diagnostics"][0]["rule_id"], "E001");
    assert_eq!(span["path"], "src/main.ak");
    assert_eq!(&main[start..end], "work()");

    let discovered = ak(&src, &["snapshot"]);
    let explicit = ak(&dir.0, &["snapshot", "--manifest-path", "demo/Ak.toml"]);
    assert!(discovered.status.success(), "{:?}", discovered.stderr);
    assert!(explicit.status.success(), "{:?}", explicit.stderr);
    assert_eq!(discovered.stdout, explicit.stdout);
    let mut snapshot: serde_json::Value = serde_json::from_slice(&explicit.stdout).unwrap();
    assert_eq!(snapshot["snapshot_version"], 1);
    assert_eq!(snapshot["path"], "src/main.ak");
    assert_eq!(snapshot["sources"].as_object().unwrap().len(), 2);
    assert_eq!(snapshot["expected"], report);

    fs::remove_dir_all(dir.0.join("demo")).unwrap();
    succeeded(ak(&dir.0, &["replay", "passing.json"]));
    let case = dir.0.join("case.json");
    fs::write(&case, explicit.stdout).unwrap();
    succeeded(ak(&dir.0, &["replay", "case.json"]));

    snapshot["sources"]["src/helper.ak"] = "pub fn work() -> unit { return unit; }".into();
    fs::write(&case, snapshot.to_string()).unwrap();
    let changed = ak(&dir.0, &["replay", "case.json"]);
    assert_eq!(changed.status.code(), Some(1));
    let actual: serde_json::Value = serde_json::from_slice(&changed.stdout).unwrap();
    assert_eq!(actual["diagnostics"], serde_json::json!([]));

    let mut invalid = snapshot.clone();
    invalid["expected"] = serde_json::Value::Null;
    fs::write(&case, invalid.to_string()).unwrap();
    let invalid = ak(&dir.0, &["replay", "case.json"]);
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("invalid expected report"));

    snapshot["sources"]["../outside.ak"] = "".into();
    fs::write(&case, snapshot.to_string()).unwrap();
    assert_eq!(ak(&dir.0, &["replay", "case.json"]).status.code(), Some(2));
}

#[test]
fn replays_missing_modules_even_if_they_now_exist() {
    let dir = TestDir::new("missing-module-snapshot");
    succeeded(ak(&dir.0, &["new", "demo"]));
    let package = dir.0.join("demo");
    fs::write(
        package.join("src/main.ak"),
        "mod helper; fn main() -> unit { return unit; }",
    )
    .unwrap();
    let check = ak(&package, &["check", "--json", "--no-incremental"]);
    assert_eq!(check.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(report["diagnostics"][0]["rule_id"], "N001");
    let snapshot = ak(&package, &["snapshot"]);
    assert!(snapshot.status.success(), "{:?}", snapshot.stderr);
    let mut value: serde_json::Value = serde_json::from_slice(&snapshot.stdout).unwrap();
    assert_eq!(value["expected"], report);

    fs::write(package.join("src/helper.ak"), "").unwrap();
    succeeded(ak(&package, &["check", "--no-incremental"]));
    fs::write(package.join("case.json"), snapshot.stdout).unwrap();
    succeeded(ak(&package, &["replay", "case.json"]));

    value["module_load_errors"] = serde_json::json!({});
    fs::write(package.join("case.json"), value.to_string()).unwrap();
    let incomplete = ak(&package, &["replay", "case.json"]);
    assert_eq!(incomplete.status.code(), Some(2));
    assert!(incomplete.stdout.is_empty());
    let error = String::from_utf8(incomplete.stderr).unwrap();
    assert!(
        error.contains("snapshot is missing an input for module"),
        "{error}"
    );
    assert!(error.contains("helper.ak"), "{error}");
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn run_builds_the_release_artifact_and_propagates_the_program_status() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("run");
    succeeded(ak(&dir.0, &["new", "demo"]));
    let package = dir.0.join("demo");
    fs::write(
        package.join("src/main.ak"),
        "fn main() -> u32 { return 42u32; }",
    )
    .unwrap();
    // Clang links the adapter as a separate C translation unit. Its constructor
    // checks the arguments before Akrilogos's main returns the expected status.
    fs::write(
        package.join("args.c"),
        r#"
#include <stdlib.h>
#include <string.h>

__attribute__((constructor))
static void check_args(int argc, char **argv) {
    if (argc != 3 || strcmp(argv[1], "--flag") || strcmp(argv[2], "two words")) {
        _Exit(99);
    }
}
"#,
    )
    .unwrap();
    let output = ak(
        &package,
        &[
            "r",
            "--release",
            "--c-source",
            "args.c",
            "--",
            "--flag",
            "two words",
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(package.join("target/release/demo").is_file());
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn builds_inferred_locals_and_short_patterns_across_modules() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("syntax-sugar");
    fs::write(
        dir.0.join("main.ak"),
        r#"mod reading;
use reading::Reading;
use reading::read;
use std::math::eq_f64;
use std::num::eq_u64;

fn keep['r, T: Copy](value: &'r T) -> &'r T from(value) {
    return value;
}

fn decode(reading: Reading) -> u32 {
    var result = 0u32;
    match reading {
        .End { return 1u32; }
        .Value(value, ready, sample, count) {
            if !(ready and eq_f64(sample, -1.5f64) and eq_u64(count, 18446744073709551615)) {
                return 2u32;
            }
            region 'r {
                let source = borrow['r](value);
                let reference = keep['r, u32](source);
                result = *reference;
            }
        }
    }
    return result;
}

fn main() -> u32 {
    var reading = Reading::End;
    if reading is .End {
        reading = read();
    }
    return decode(reading);
}
"#,
    )
    .unwrap();
    fs::write(
        dir.0.join("reading.ak"),
        r#"pub enum Reading { Value(u32, bool, f64, u64), End }
pub fn read() -> Reading { return Reading::Value(42, true, -1.5f64, 18446744073709551615); }
"#,
    )
    .unwrap();
    succeeded(ak(&dir.0, &["check", "main.ak"]));
    succeeded(ak(&dir.0, &["build", "main.ak", "-o", "demo"]));
    let output = Command::new(dir.0.join("demo")).output().unwrap();
    assert_eq!(output.status.code(), Some(42));
}

#[test]
fn builds_and_bounds_checks_struct_and_array_values() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("aggregate-values");
    fs::write(
        dir.0.join("main.ak"),
        r#"
struct Point { x: u32, y: u32 }
fn make(x: u32, y: u32) -> Point { return Point { x: x, y: y }; }
fn identity(value: u32) -> u32 { return value; }
fn duplicate[T: Copy](value: T) -> T { return value; }
fn read(points: Point[2], index: u32) -> u32 { return duplicate(points[index]).y; }
fn main() -> u32 {
    let points: Point[2] = [make(3u32, 5u32), make(7u32, 31u32)];
    return read(points, identity(1u32));
}
"#,
    )
    .unwrap();
    succeeded(ak(&dir.0, &["build", "main.ak", "-o", "demo"]));
    assert_eq!(
        Command::new(dir.0.join("demo")).status().unwrap().code(),
        Some(31)
    );

    let source = fs::read_to_string(dir.0.join("main.ak")).unwrap();
    fs::write(
        &dir.0.join("main.ak"),
        source.replace("identity(1u32)", "identity(2u32)"),
    )
    .unwrap();
    succeeded(ak(&dir.0, &["build", "main.ak", "-o", "demo"]));
    assert!(!Command::new(dir.0.join("demo")).status().unwrap().success());
}

#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn incremental_native_builds_reuse_objects_and_relink_c_inputs() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }

    let dir = TestDir::new("incremental");
    succeeded(ak(&dir.0, &["new", "demo"]));
    let package = dir.0.join("demo");
    fs::write(
        package.join("src/main.ak"),
        r#"
extern "c" fn status() -> u32 effects(foreign);
fn main() -> u32 effects(foreign) { return unsafe { status() }; }
"#,
    )
    .unwrap();
    fs::write(
        package.join("status.c"),
        "#include \"status.h\"\nunsigned status(void) { return STATUS; }",
    )
    .unwrap();
    let header = package.join("status.h");
    fs::write(&header, "#define STATUS 41\n").unwrap();

    let args = ["build", "--c-source", "status.c"];
    succeeded(ak(&package, &args));
    let executable = package.join("target/debug/demo");
    let first = fs::read(&executable).unwrap();
    let cache = package.join("target/ak-incremental");
    use std::os::unix::fs::MetadataExt;
    let object = fs::read_dir(&cache)
        .into_iter()
        .flatten()
        .map(|entry| entry.unwrap().path())
        .find(|path| fs::read(path).is_ok_and(|bytes| bytes.get(32..36) == Some(b"\x7fELF")));
    let before = object
        .as_ref()
        .map(|path| fs::metadata(path).unwrap().ino());

    succeeded(ak(&package, &args));
    assert_eq!(fs::read(&executable).unwrap(), first);
    if let (Some(path), Some(before)) = (object, before) {
        assert_eq!(fs::metadata(path).unwrap().ino(), before);
    }

    fs::write(&header, "#define STATUS 42\n").unwrap();
    succeeded(ak(&package, &args));
    assert_eq!(Command::new(&executable).status().unwrap().code(), Some(42));
    let incremental = fs::read(&executable).unwrap();
    succeeded(ak(
        &package,
        &["build", "--no-incremental", "--c-source", "status.c"],
    ));
    assert_eq!(fs::read(&executable).unwrap(), incremental);
}

#[test]
#[cfg(all(target_os = "linux", target_env = "gnu", target_arch = "x86_64"))]
fn executable_cache_skips_compilation_and_tracks_module_sources() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let Ok(linker) = Command::new("clang").arg("-print-prog-name=ld").output() else {
        return;
    };
    let linker = String::from_utf8(linker.stdout).unwrap();
    if !Command::new(linker.trim())
        .arg("--version")
        .output()
        .is_ok_and(|output| output.stdout.starts_with(b"GNU ld "))
    {
        return;
    }

    let dir = TestDir::new("executable-cache");
    succeeded(ak(&dir.0, &["new", "demo"]));
    let package = dir.0.join("demo");
    let source = package.join("src");
    fs::write(
        source.join("main.ak"),
        "mod status; use status::value; fn main() -> u32 { return value(); }",
    )
    .unwrap();
    let module = source.join("status.ak");
    fs::write(&module, "pub fn value() -> u32 { return 41u32; }").unwrap();

    let build = |extra: &[&str]| {
        let mut args = vec!["build", "--timings"];
        args.extend(extra);
        let result = Command::new(env!("CARGO_BIN_EXE_ak"))
            .current_dir(&package)
            // Cargo injects its own dynamic library search path when running tests.
            .env_remove("LD_LIBRARY_PATH")
            .args(args)
            .output()
            .unwrap();
        let log = String::from_utf8(result.stderr.clone()).unwrap();
        succeeded(result);
        log
    };
    let executable = package.join("target/debug/demo");
    assert!(build(&[]).contains("source loading and parsing"));
    let inode = fs::metadata(&executable).unwrap().ino();
    let original = fs::read(&executable).unwrap();

    let warm = build(&[]);
    assert!(warm.contains("existing executable"), "{warm}");
    assert!(!warm.contains("source loading and parsing"), "{warm}");
    assert!(!warm.contains("Timing link"), "{warm}");
    assert_eq!(fs::metadata(&executable).unwrap().ino(), inode);

    fs::remove_file(&executable).unwrap();
    assert!(build(&[]).contains("restore executable"));
    assert_eq!(fs::read(&executable).unwrap(), original);
    assert_ne!(
        fs::metadata(&executable).unwrap().permissions().mode() & 0o111,
        0
    );

    fs::write(&module, "pub fn value() -> u32 { return 42u32; }").unwrap();
    assert!(build(&[]).contains("source loading and parsing"));
    assert_eq!(Command::new(&executable).status().unwrap().code(), Some(42));
    let edited = fs::read(&executable).unwrap();
    assert!(build(&["--no-incremental"]).contains("source loading and parsing"));
    assert_eq!(fs::read(&executable).unwrap(), edited);
}

#[test]
fn return_fix_checks_the_file_digest_and_replays() {
    use sha2::{Digest, Sha256};

    let dir = TestDir::new("return-fix");
    let path = dir.0.join("case.ak");
    let original = "// 注释\r\nfn main() -> u32 { return (42u32) // keep\r\n}\r\n";
    fs::write(&path, original).unwrap();
    let output = ak(&dir.0, &["check", "--json", "case.ak"]);
    assert_eq!(output.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let [diagnostic] = report["diagnostics"].as_array().unwrap().as_slice() else {
        panic!("{report}");
    };
    assert_eq!(diagnostic["rule_id"], "S001");
    let fix = &diagnostic["fix"];
    assert_eq!(fix["span"]["path"], "case.ak");
    assert_eq!(
        fix["file_digest"],
        format!("sha256:{:x}", Sha256::digest(original))
    );
    assert_ne!(
        fix["file_digest"],
        format!("sha256:{:x}", Sha256::digest(format!("{original}\n")))
    );
    let start = fix["span"]["start"].as_u64().unwrap() as usize;
    let end = fix["span"]["end"].as_u64().unwrap() as usize;
    assert_eq!(start, original.find(" // keep").unwrap());
    assert_eq!(start, end);
    assert_eq!(fix["replacement"], ";");

    let snapshot = ak(&dir.0, &["snapshot", "case.ak"]);
    assert!(snapshot.status.success());
    let mut value: serde_json::Value = serde_json::from_slice(&snapshot.stdout).unwrap();
    assert_eq!(value["expected"], report);
    let snapshot_path = dir.0.join("case.json");
    fs::write(&snapshot_path, snapshot.stdout).unwrap();

    let mut edited = fs::read_to_string(&path).unwrap();
    edited.replace_range(start..end, fix["replacement"].as_str().unwrap());
    fs::write(&path, edited).unwrap();
    let output = ak(&dir.0, &["check", "--json", "case.ak"]);
    assert!(output.status.success());
    let checked: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(checked["diagnostics"], serde_json::json!([]));
    succeeded(ak(&dir.0, &["replay", "case.json"]));

    value["expected"]["diagnostics"][0]["fix"]["replacement"] = ",".into();
    fs::write(&snapshot_path, value.to_string()).unwrap();
    assert_eq!(ak(&dir.0, &["replay", "case.json"]).status.code(), Some(1));

    value["snapshot_version"] = 2.into();
    value["expected"]["diagnostics"][0]
        .as_object_mut()
        .unwrap()
        .remove("fix");
    fs::write(snapshot_path, value.to_string()).unwrap();
    assert_eq!(ak(&dir.0, &["replay", "case.json"]).status.code(), Some(2));
}

#[test]
fn explains_rechecks_after_an_effect_bound_changes() {
    let dir = TestDir::new("effect-dependency");
    succeeded(ak(&dir.0, &["new", "demo"]));
    let package = dir.0.join("demo");
    let padding: String = (0..20)
        .map(|i| format!("let pad{i}: u32 = {i}u32;\n"))
        .collect();
    fs::write(
        package.join("src/main.ak"),
        format!("mod helper; use helper::work;\nfn main() -> unit {{ return unit; }}\nfn caller() -> unit {{ {padding} return work(); }}\nfn unrelated() -> unit {{ {padding} return unit; }}"),
    ).unwrap();
    let helper = package.join("src/helper.ak");
    fs::write(&helper, "pub fn work() -> unit { return unit; }").unwrap();
    succeeded(ak(&package, &["check"]));
    fs::write(
        &helper,
        "pub fn work() -> unit effects(io) { return unit; }",
    )
    .unwrap();

    let traced = ak(&package, &["check", "--json", "--explain-incremental"]);
    let full = ak(&package, &["check", "--json", "--no-incremental"]);
    assert_eq!(traced.status.code(), Some(1));
    assert_eq!(traced.stdout, full.stdout);
    let report: serde_json::Value = serde_json::from_slice(&traced.stdout).unwrap();
    assert_eq!(report["diagnostics"][0]["rule_id"], "E001");
    let trace = String::from_utf8(traced.stderr).unwrap();
    assert!(
        trace.contains("checked `caller`: function dependency `work` changed"),
        "{trace}"
    );
    assert!(
        trace.contains("reused `unrelated`: inputs and dependencies match"),
        "{trace}"
    );
}

#[test]
fn shared_scalar_borrow_lowers_to_a_load_without_runtime_checks() {
    let dir = TestDir::new("borrow-ir");
    fs::write(
        dir.0.join("main.ak"),
        "fn read['r](value: &'r u32) -> u32 { return *value; }\n\
         fn main() -> u32 { let value = 17u32; region 'r { return read['r](borrow['r](value)); } }",
    )
    .unwrap();
    succeeded(ak(
        &dir.0,
        &["build", "--emit-llvm", "main.ak", "-o", "main.ll"],
    ));
    let ir = fs::read_to_string(dir.0.join("main.ll")).unwrap();
    // The only internal function with a pointer parameter is read.
    let body = ir
        .split("define internal ")
        .filter_map(|definition| definition.split_once(" {\n"))
        .find_map(|(header, body)| header.contains("(ptr ").then_some(body))
        .unwrap()
        .split_once("\n}")
        .unwrap()
        .0;
    let mut instructions = body.lines().filter_map(|line| {
        let line = line.trim();
        if line.ends_with(':') {
            return None;
        }
        let instruction = line.split_once(" = ").map_or(line, |(_, rhs)| rhs);
        Some(instruction)
    });
    assert!(
        instructions.any(|line| line.starts_with("load i32, ptr ")),
        "{body}"
    );
    assert!(
        instructions.any(|line| line.starts_with("ret i32 ")),
        "{body}"
    );
    for forbidden in [
        "call ",
        "invoke ",
        "icmp ",
        "br i1 ",
        "switch ",
        "unreachable",
    ] {
        assert!(!body.contains(forbidden), "{body}");
    }
}

#[test]
fn runs_comptime_ranges_with_runtime_break_continue_and_early_return() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("comptime-range");
    fs::write(
        dir.0.join("main.ak"),
        r#"
fn value(comptime i: u32) -> u32 { return i; }
fn sum(skip: u32, stop: u32) -> u32 {
    var total = 0;
    comptime for i in 1..8 {
        if less_u32(i, skip) { continue; }
        if less_u32(stop, i) { break; }
        total = add_wrapping_u32(total, value(i));
    }
    return total;
}
fn first() -> u32 {
    comptime for i in 2..4 { return i; }
}
fn main() -> u32 {
    if less_u32(sum(3, 5), 12) or less_u32(12, sum(3, 5)) { return 1; }
    if less_u32(sum(9, 10), 0) or less_u32(0, sum(9, 10)) { return 2; }
    if less_u32(first(), 2) or less_u32(2, first()) { return 3; }
    return 0;
}
"#,
    )
    .unwrap();
    succeeded(ak(&dir.0, &["build", "main.ak", "-o", "test"]));
    succeeded(ak(&dir.0, &["build", "main.ak", "-o", "test"]));
    succeeded(Command::new(dir.0.join("test")).output().unwrap());
}

#[test]
fn task_frames_preserve_state_across_polls_and_resumes() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("task-frames");
    fs::write(
        dir.0.join("worker.ak"),
        r#"
pub async fn child(start: u32) -> u32 {
    var value = start;
    while less_u32(value, 40) {
        value = add_wrapping_u32(value, 1);
        yield;
    }
    return value;
}

pub coroutine fn values(start: u32) -> u32 yields u32 {
    var value = start;
    while less_u32(value, 3) {
        yield value;
        value = add_wrapping_u32(value, 1);
    }
    return value;
}
"#,
    )
    .unwrap();
    fs::write(
        dir.0.join("main.ak"),
        r#"
mod worker;
use worker::child;
use worker::values;

fn eq_u32(left: u32, right: u32) -> bool {
    return !(less_u32(left, right) or less_u32(right, left));
}

async fn parent(allocator: TaskAllocator, start: u32) -> u32 effects(allocate, release) {
    let child_task = start_task(allocator, child(start), return 99);
    var result = 0;
    yield;
    result = child_task.await;
    return add_wrapping_u32(result, 2);
}

fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    var start = 38;
    let task = start_task(allocator, parent(allocator, start), return 99);
    start = 40;
    var pending = 0;
    var result = 0;
    loop {
        match poll(task) {
            .Pending { pending = add_wrapping_u32(pending, 1); }
            .Ready(value) { result = value; break; }
            .Terminated { return 99; }
        }
    }
    if !eq_u32(pending, 3) or !eq_u32(result, 42) { return 1; }

    let first = start_task(allocator, values(1), return 99);
    let second = start_task(allocator, values(2), return 99);
    match resume(first) {
        .Yielded(value) { if !eq_u32(value, 1) { cancel(second); return 2; } }
        .Complete(_) { cancel(second); return 3; }
        .Terminated { cancel(second); return 10; }
    }
    match resume(second) {
        .Yielded(value) { if !eq_u32(value, 2) { return 4; } }
        .Complete(_) { return 5; }
        .Terminated { return 99; }
    }
    match resume(first) {
        .Yielded(value) { if !eq_u32(value, 2) { return 6; } }
        .Complete(_) { return 7; }
        .Terminated { return 99; }
    }
    match resume(first) {
        .Yielded(_) { return 8; }
        .Complete(value) { if !eq_u32(value, 3) { return 9; } }
        .Terminated { return 99; }
    }
    return 0;
}
"#,
    )
    .unwrap();
    let output = ak(&dir.0, &["run", "main.ak"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    fs::write(
        dir.0.join("main.ak"),
        r#"
mod worker;
use worker::child;
async fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) { return start_task(allocator, child(39), return 99).await; }
"#,
    )
    .unwrap();
    let output = ak(&dir.0, &["run", "--release", "main.ak"]);
    assert_eq!(
        output.status.code(),
        Some(40),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn task_operations_allow_ordinary_names_and_preserve_enum_payloads() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("task-enum-payloads");
    fs::write(
        dir.0.join("driver.ak"),
        r#"
use crate::Result;
use crate::child;
use std::math::eq_f64;

coroutine fn values() -> Result yields f64 {
    yield 1.5f64;
    return Result::Ok(20, 22);
}

pub fn verify(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    let future = start_task(allocator, child(Result::Error(7)), return 99);
    if is_complete(future) { cancel(future); return 4; }
    match poll(future) { .Pending {} .Ready(result) { return 5; } .Terminated { return 99; } }
    if is_complete(future) { return 6; }
    match poll(future) {
        .Pending { return 7; }
        .Ready(result) {
            match result { .Error(code) {} .Ok(a, b) { return 8; } }
        }
        .Terminated { return 99; }
    }
    if !is_complete(future) { return 9; }

    let sequence = start_task(allocator, values(), return 99);
    if is_complete(sequence) { cancel(sequence); return 10; }
    match resume(sequence) {
        .Yielded(value) { if !eq_f64(value, 1.5f64) { return 11; } }
        .Complete(result) { return 12; }
        .Terminated { return 99; }
    }
    match resume(sequence) {
        .Yielded(value) { return 13; }
        .Complete(result) {
            match result { .Ok(a, b) {} .Error(code) { return 14; } }
        }
        .Terminated { return 99; }
    }
    if !is_complete(sequence) { return 15; }
    return 0;
}
"#,
    )
    .unwrap();
    fs::write(
        dir.0.join("main.ak"),
        r#"
mod driver;
use driver::verify;

pub enum Result { Ok(u32, u32), Error(u8) }

fn poll() -> Result { return Result::Ok(20, 22); }
fn resume(value: u32) -> Result { return Result::Ok(value, 22); }

pub async fn child(result: Result) -> Result {
    yield;
    return result;
}

async fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    let status = verify(allocator);
    if less_u32(0, status) { return status; }
    match poll() {
        .Error(code) { return 1; }
        .Ok(left, right) {
            match resume(left) {
                .Error(code) { return 2; }
                .Ok(a, b) {}
            }
        }
    }
    let result = start_task(allocator, child(poll()), return 99).await;
    match result {
        .Error(code) { return 3; }
        .Ok(left, right) { return add_wrapping_u32(left, right); }
    }
}
"#,
    )
    .unwrap();
    for args in [
        &["run", "main.ak"][..],
        &["run", "--release", "main.ak"][..],
    ] {
        let output = ak(&dir.0, args);
        assert_eq!(
            output.status.code(),
            Some(42),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn recursive_generic_tasks_suspend_inside_expressions_and_return_named_steps() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("nested-await");
    fs::write(
        dir.0.join("main.ak"),
        r#"
use std::num::eq_u32;
use std::num::wrapping_sub_u32;

enum Pair { Values(u32, u32) }

async fn pause[T: Copy](value: T) -> T {
    yield;
    return value;
}

async fn recurse(allocator: TaskAllocator, depth: u32) -> u32 effects(allocate, release) {
    if eq_u32(depth, 0) { return start_task(allocator, pause(3), return 99).await; }
    return add_wrapping_u32(start_task(allocator, pause(depth), return 99).await, start_task(allocator, recurse(allocator, wrapping_sub_u32(depth, 1)), return 99).await);
}

fn sum(a: u32, b: u32, c: u32) -> u32 {
    return add_wrapping_u32(a, add_wrapping_u32(b, c));
}

async fn pair(allocator: TaskAllocator) -> Pair effects(allocate, release) {
    return Pair::Values(start_task(allocator, pause(2), return Pair::Values(0, 0)).await,
                        start_task(allocator, pause(3), return Pair::Values(0, 0)).await);
}

fn inspect(step: Poll[u32]) -> u32 {
    match step {
        .Pending { return 0; }
        .Ready(value) { return value; }
        .Terminated { return 99; }
    }
}

async fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    let task = start_task(allocator, pause(7u32), return 99);
    let pending: Poll[u32] = poll(task);
    let ready = poll(task);
    if !eq_u32(inspect(pending), 0) { return 1; }
    if !eq_u32(inspect(ready), 7) { return 2; }
    let never = start_task(allocator, pause(false), return 99);
    if start_task(allocator, pause(true), return 99).await or never.await {
        if is_complete(never) { cancel(never); return 3; }
    }
    cancel(never);
    if !is_complete(never) { return 4; }
    let parent = start_task(allocator, recurse(allocator, 2), return 99);
    match poll(parent) {
        .Pending { cancel(parent); }
        .Ready(_) { return 5; }
        .Terminated { return 99; }
    }
    cancel(parent);
    let result = sum(start_task(allocator, pause(1), return 99).await,
                     start_task(allocator, recurse(allocator, 2), return 99).await,
                     start_task(allocator, pause(2), return 99).await);
    if !eq_u32(result, 9) { return 6; }
    match start_task(allocator, pair(allocator), return 99).await {
        .Values(a, b) {
            if !eq_u32(a, 2) or !eq_u32(b, 3) { return 7; }
        }
    }
    return 0;
}
"#,
    )
    .unwrap();
    succeeded(ak(&dir.0, &["run", "main.ak"]));
}

#[test]
fn async_main_waits_for_a_nested_timer() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("async-timer");
    fs::write(
        dir.0.join("main.ak"),
        r#"
async fn timer(clock: TaskClock) -> unit effects(nondeterministic) {
    yield;
    sleep_ms(clock, 30).await;
    return unit;
}

async fn fast() -> u32 {
    yield;
    return 0;
}

async fn slow(clock: TaskClock) -> u32 effects(nondeterministic) {
    sleep_ms(clock, 1000).await;
    return 1;
}

async fn main(allocator: TaskAllocator, clock: TaskClock) -> u32 effects(allocate, nondeterministic, release) {
    let loser = start_task(allocator, slow(clock), return 99);
    let result = race(start_task(allocator, fast(), return 99), loser).await;
    if !is_complete(loser) { return 2; }
    join(start_task(allocator, timer(clock), return 99), start_task(allocator, timer(clock), return 99)).await;
    match timeout(clock, start_task(allocator, fast(), return 99), 1000).await {
        .TimedOut { return 3; }
        .Ready(_) {}
    }
    let timed = start_task(allocator, slow(clock), return 99);
    let expired: Timeout[u32] = timeout(clock, timed, 0).await;
    if !(expired is .TimedOut) or !is_complete(timed) { return 4; }
    return result;
}
"#,
    )
    .unwrap();
    succeeded(ak(&dir.0, &["build", "main.ak", "-o", "test"]));
    let start = std::time::Instant::now();
    succeeded(Command::new(dir.0.join("test")).output().unwrap());
    assert!(start.elapsed() >= std::time::Duration::from_millis(29));
}

#[test]
fn owned_resources_must_not_cross_an_await_in_bindings_or_arguments() {
    let dir = TestDir::new("owned-across-await");
    let source = r#"
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::num::eq_u32;

async fn pause() -> u32 { yield; return 42; }

fn consume(buffer: own ByteBuffer, value: u32) -> u32 effects(foreign, release) {
    release_byte_buffer(move(buffer));
    if eq_u32(value, 42) { return 0; }
    return 1;
}

async fn main(allocator: TaskAllocator) -> u32 effects(allocate, foreign, release) {
    let task = start_task(allocator, pause(), return 99);
    BODY
}
"#;
    let path = dir.0.join("main.ak");
    for body in [
        "let buffer = empty_byte_buffer(); let value = task.await; return consume(move(buffer), value);",
        "return consume(empty_byte_buffer(), task.await);",
    ] {
        fs::write(&path, source.replace("BODY", body)).unwrap();
        let checked = ak(&dir.0, &["check", "--json", "main.ak"]);
        assert_eq!(checked.status.code(), Some(1));
        let report: serde_json::Value = serde_json::from_slice(&checked.stdout).unwrap();
        let diagnostics = report["diagnostics"].as_array().unwrap();
        assert_eq!(diagnostics.len(), 1, "{report}");
        assert_eq!(diagnostics[0]["rule_id"], "O003");

        let built = ak(
            &dir.0,
            &["build", "--emit-llvm", "main.ak", "-o", "main.ll"],
        );
        assert_eq!(built.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&built.stderr).contains("O003"));
        assert!(!dir.0.join("main.ll").exists());
    }

    fs::write(
        &path,
        source.replace(
            "BODY",
            "let value = task.await; return consume(empty_byte_buffer(), value);",
        ),
    )
    .unwrap();
    succeeded(ak(&dir.0, &["check", "main.ak"]));
    if Command::new("clang").arg("--version").output().is_ok() {
        succeeded(ak(&dir.0, &["run", "main.ak"]));
        succeeded(ak(&dir.0, &["run", "--release", "main.ak"]));
    }
}

#[test]
fn coroutine_yield_receives_the_next_resume_value() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("resume-input");
    fs::write(
        dir.0.join("main.ak"),
        r#"
use std::num::eq_u32;

coroutine fn dialogue() -> u32 yields u32 resumes u32 {
    var local = 42;
    region 'r {
        let reference = borrow['r](local);
        return add_wrapping_u32(*reference, add_wrapping_u32(yield -> { 10 }, yield -> { *reference }));
    }
}

fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    let task = start_task(allocator, dialogue(), return 99);
    let first: CoroutineState[u32, u32] = resume(task, 100);
    match first {
        .Yielded(value) { if !eq_u32(value, 10) { return 1; } }
        .Complete(_) { return 2; }
        .Terminated { return 99; }
    }
    match resume(task, 2) {
        .Yielded(value) { if !eq_u32(value, 42) { return 3; } }
        .Complete(_) { return 4; }
        .Terminated { return 99; }
    }
    match resume(task, 3) {
        .Yielded(_) { return 5; }
        .Complete(value) { if !eq_u32(value, 47) { return 6; } }
        .Terminated { return 99; }
    }
    return 0;
}
"#,
    )
    .unwrap();
    succeeded(ak(&dir.0, &["run", "main.ak"]));
}

#[test]
fn advancing_cancelled_or_completed_tasks_returns_terminated() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("terminal-task");
    for (declaration, operation) in [
        ("async fn work() -> unit { return unit; }", "poll"),
        (
            "coroutine fn work() -> unit yields unit { return unit; }",
            "resume",
        ),
    ] {
        for advance in [
            "cancel(task);".to_owned(),
            format!("let first = {operation}(task);"),
        ] {
            fs::write(
                dir.0.join("main.ak"),
                format!(
                    "{declaration}
                 fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) {{
                     let task = start_task(allocator, work(), return 99);
                     {advance}
                     if {operation}(task) is .Terminated {{ return 0; }}
                     return 1;
                 }}"
                ),
            )
            .unwrap();
            succeeded(ak(&dir.0, &["run", "main.ak"]));
        }
    }
}

#[test]
fn task_driver_replays_allocation_failure_and_timer_wakes() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("task-providers");
    fs::write(
        dir.0.join("main.ak"),
        r#"
use std::num::eq_u32;

extern "c" fn test_counts() -> u32 effects(foreign);
extern "c" fn mark_started() -> unit effects(foreign);

async fn pending(clock: TaskClock) -> unit effects(foreign, nondeterministic) {
    unsafe { mark_started() };
    sleep_ms(clock, 30).await;
    return unit;
}

async fn parent(allocator: TaskAllocator, clock: TaskClock) -> unit
    effects(allocate, foreign, nondeterministic, release) {
    return start_task(allocator, pending(clock), return unit).await;
}

async fn second_child_fails(allocator: TaskAllocator, clock: TaskClock) -> u32
    effects(allocate, foreign, nondeterministic, release) {
    let left = start_task(allocator, pending(clock), return 5);
    let right = start_task(allocator, pending(clock), return 6);
    race(left, right).await;
    return 7;
}

async fn main(allocator: TaskAllocator, clock: TaskClock) -> u32
    effects(allocate, foreign, nondeterministic, release) {
    let _ = start_task(allocator, pending(clock), return 1);
    let running = start_task(allocator, parent(allocator, clock), return 2);
    match poll(running) { .Pending {} .Ready { return 3; } .Terminated { return 99; } }
    sleep_ms(clock, 5).await;
    cancel(running);
    cancel(running);
    if true {
        let unstarted = start_task(allocator, parent(allocator, clock), return 8);
        cancel(unstarted);
        if !(poll(unstarted) is .Terminated) { return 9; }
    }
    if true {
        let failed = start_task(allocator, second_child_fails(allocator, clock), return 10);
        match poll(failed) {
            .Ready(code) { if !eq_u32(code, 6) { return 11; } }
            .Pending { return 12; }
            .Terminated { return 13; }
        }
        cancel(failed);
    }
    let _ = start_task(allocator, pending(clock), return unsafe { test_counts() });
    return 4;
}
"#,
    )
    .unwrap();
    fs::write(
        dir.0.join("providers.c"),
        concat!(
            "#define AK_TASK_CUSTOM_PROVIDERS\n",
            include_str!("../stdlib/task.c"),
            r#"
#include <assert.h>

static unsigned allocations, releases, waits, started;
static void *frames[8];
static uint64_t ticks = 1;

static void *allocate(const struct ak_task_allocator *allocator, size_t size) {
    (void)allocator;
    assert(allocations < 8);
    unsigned id = allocations++;
    if (id == 6 || id == 7) {
        return NULL;
    }
    frames[id] = malloc(size);
    assert(frames[id] != NULL);
    return frames[id];
}
static void release(const struct ak_task_allocator *allocator, void *memory) {
    (void)allocator;
    const unsigned cleanup_order[] = {0, 2, 3, 5, 4, 1};
    assert(releases < sizeof(cleanup_order) / sizeof(cleanup_order[0]));
    unsigned id = cleanup_order[releases++];
    assert(memory == frames[id]);
    frames[id] = NULL;
    free(memory);
}
const struct ak_task_allocator *ak_task_runtime_entry_allocator(void) {
    static const struct ak_task_allocator allocator = {allocate, release};
    return &allocator;
}
static uint64_t now(const struct ak_task_clock *clock) {
    (void)clock;
    return ticks;
}
static void test_clock_wait(const struct ak_task_clock *clock, uint64_t deadline) {
    (void)clock;
    assert(deadline == 5000001);
    ++waits;
    ticks = deadline;
}
const struct ak_task_clock *ak_task_runtime_entry_clock(void) {
    static const struct ak_task_clock clock = {now, test_clock_wait};
    return &clock;
}
void mark_started(void) {
    ++started;
}
uint32_t test_counts(void) {
    assert(allocations == 8 && releases == 5 && waits == 1 && started == 1);
    return 0;
}
static void verify_cleanup(void) {
    assert(releases == 6);
    for (unsigned id = 0; id < 8; ++id) {
        assert(frames[id] == NULL);
    }
}
__attribute__((constructor)) static void install_cleanup_check(void) {
    assert(atexit(verify_cleanup) == 0);
}
"#
        ),
    )
    .unwrap();
    succeeded(ak(
        &dir.0,
        &["build", "--emit-llvm", "main.ak", "-o", "main.ll"],
    ));
    if std::env::var("AK_TEST_SANITIZERS").as_deref() == Ok("address,undefined") {
        sanitizers::run(
            &dir.0,
            "address,undefined",
            &[std::path::Path::new("providers.c")],
        );
    }
    for profile in ["-O0", "-O2"] {
        succeeded(
            Command::new("clang")
                .current_dir(&dir.0)
                .args([
                    profile,
                    "-Wno-override-module",
                    "main.ll",
                    "providers.c",
                    "-o",
                    "test",
                ])
                .output()
                .unwrap(),
        );
        succeeded(Command::new(dir.0.join("test")).output().unwrap());
    }

    fs::write(
        dir.0.join("main.ak"),
        r#"extern "c" fn ak_runtime_alloc(size: usize) -> usize effects(foreign);
           async fn main() -> u32 { return 0; }"#,
    )
    .unwrap();
    succeeded(ak(&dir.0, &["check", "main.ak"]));
    succeeded(ak(&dir.0, &["run", "main.ak"]));
}

#[test]
fn owned_enum_payloads_and_reborrows_reach_native_code() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("owned-enum");
    fs::write(
        dir.0.join("main.ak"),
        r#"
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::bytes::append_byte;
use std::bytes::system_allocator;
use std::bytes::release_allocator;
use std::bytes::byte_len;
use std::num::eq_u32;

enum Slot {
    Full(u32, own ByteBuffer),
    Mixed(own ByteBuffer, u32, own ByteBuffer, u32),
    Empty,
}
enum Owned { Value(own ByteBuffer) }

fn unpack(value: Owned) -> own ByteBuffer {
    match move(value) {
        .Value(buffer) { return move(buffer); }
    }
}

fn package(buffer: own ByteBuffer) -> Slot {
    return Slot::Full(40, move(buffer));
}

fn release(slot: Slot) -> u32 effects(foreign, release) {
    match move(slot) {
        .Full(n, buffer) {
            let size = byte_len(borrow(buffer));
            release_byte_buffer(move(buffer));
            return add_wrapping_u32(n, size);
        }
        .Mixed(first, left, second, right) {
            let size = add_wrapping_u32(byte_len(borrow(first)), byte_len(borrow(second)));
            release_byte_buffer(move(first));
            release_byte_buffer(move(second));
            return add_wrapping_u32(size, add_wrapping_u32(left, right));
        }
        .Empty { return 0; }
    }
}

fn fill['r, 'a](buffer: &'r mut ByteBuffer, allocator: &'a Allocator) -> &'r mut ByteBuffer from(buffer) effects(allocate, foreign) {
    let first = append_byte(borrow_mut(buffer), allocator, 65);
    let second = append_byte(borrow_mut(buffer), allocator, 66);
    return move(buffer);
}

fn main() -> u32 effects(allocate, foreign, release) {
    if !eq_u32(release(Slot::Empty), 0) { return 2; }
    let allocator = system_allocator();
    var first = empty_byte_buffer();
    var second = empty_byte_buffer();
    let a = append_byte(borrow_mut(first), borrow(allocator), 7);
    let b = append_byte(borrow_mut(second), borrow(allocator), 8);
    let c = append_byte(borrow_mut(second), borrow(allocator), 9);
    let unpacked = unpack(Owned::Value(move(first)));
    let mixed = Slot::Mixed(move(unpacked), 10, move(second), 20);
    if !eq_u32(release(move(mixed)), 33) {
        release_allocator(move(allocator));
        return 3;
    }
    var buffer = empty_byte_buffer();
    region 'r {
        let filled = fill['r, 'r](borrow_mut['r](buffer), borrow['r](allocator));
        if !eq_u32(byte_len(borrow(filled)), 2) {
            release_byte_buffer(move(buffer));
            release_allocator(move(allocator));
            return 1;
        }
    }
    release_allocator(move(allocator));
    let slot = package(move(buffer));
    if slot is .Full { return release(move(slot)); }
    return release(move(slot));
}
"#,
    )
    .unwrap();
    succeeded(ak(
        &dir.0,
        &["build", "--emit-llvm", "main.ak", "-o", "main.ll"],
    ));
    let ir = fs::read_to_string(dir.0.join("main.ll")).unwrap();
    assert!(ir.contains("{ i32, [2 x i64], [2 x ptr] }"));
    assert!(ir.contains("{ i32, [0 x i64], [1 x ptr] }"));
    for args in [
        &["run", "main.ak"][..],
        &["run", "--release", "main.ak"][..],
    ] {
        let output = ak(&dir.0, args);
        assert_eq!(
            output.status.code(),
            Some(42),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn thread_bound_reference_returns_preserve_concrete_types() {
    if Command::new("clang").arg("--version").output().is_err() {
        return;
    }
    let dir = TestDir::new("thread-bound-reference");
    fs::write(
        dir.0.join("main.ak"),
        r#"
use std::bytes::byte_len;
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::collections::array_list_len;
use std::collections::empty_array_list;
use std::collections::release_array_list;
use std::num::eq_u8;
use std::num::eq_u32;
use std::num::eq_u64;

fn shared['a, T: Sync](value: &'a T) -> &'a T from(value) {
    return value;
}

fn forward['a, T: Sync](value: &'a T) -> &'a T from(value) {
    return shared(value);
}

fn read['a, T: Copy](value: &'a T) -> T {
    let reference = forward(value);
    return *reference;
}

fn exclusive['a, T: Send](value: &'a mut T) -> &'a mut T from(value) {
    return move(value);
}

fn choose['a, T: Sync, N: Copy](value: &'a T, number: N) -> &'a T from(value) {
    return shared(value);
}

fn main() -> u32 effects(foreign, release) {
    let small = 7u8;
    var value = 41u32;
    let large = 4294967296u64;
    let flag = true;
    let buffer = empty_byte_buffer();
    let list: own ArrayList[u8] = empty_array_list();
    var valid = false;
    region 'r {
        let writable = exclusive['r, u32](borrow_mut['r](value));
        *writable = 42;
        let scalar = shared['r, u32](borrow['r](value));
        let wide = choose(borrow['r](large), 1u16);
        let bytes = forward(borrow['r](buffer));
        let items = shared(borrow['r](list));
        valid = eq_u32(*scalar, 42)
            and eq_u64(*wide, 4294967296u64)
            and eq_u8(read(borrow['r](small)), 7u8)
            and read(borrow['r](flag))
            and eq_u32(byte_len(borrow(bytes)), 0)
            and eq_u32(array_list_len(borrow(items)), 0);
    }
    release_array_list(move(list));
    release_byte_buffer(move(buffer));
    if valid { return 0; }
    return 1;
}
"#,
    )
    .unwrap();
    for profile in [&[][..], &["--release"][..]] {
        for incremental in [&[][..], &["--no-incremental"][..]] {
            let mut args = vec!["run"];
            args.extend(profile);
            args.extend(incremental);
            args.push("main.ak");
            succeeded(ak(&dir.0, &args));
        }
    }
    succeeded(ak(
        &dir.0,
        &["build", "--emit-llvm", "main.ak", "-o", "main.ll"],
    ));
    let ir = fs::read_to_string(dir.0.join("main.ll")).unwrap();
    // Each erased reference function is shared across concrete target types.
    assert_eq!(
        ir.lines()
            .filter(
                |line| line.starts_with("define internal ptr ") && line.ends_with("(ptr %arg0) {")
            )
            .count(),
        3,
    );
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    if std::env::var("AK_TEST_SANITIZERS").as_deref() == Ok("address,undefined") {
        sanitizers::run(
            &dir.0,
            "address,undefined",
            &[Path::new(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/stdlib/runtime.c"
            ))],
        );
    }
}

fn write_library(dir: &Path, source: &str) {
    fs::create_dir_all(dir.join("src")).unwrap();
    let name = dir.file_name().unwrap().to_str().unwrap();
    fs::write(
        dir.join("Ak.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n"),
    )
    .unwrap();
    fs::write(dir.join("src/lib.ak"), source).unwrap();
}

fn find_git_checkout(root: &Path) -> Option<PathBuf> {
    for entry in fs::read_dir(root).ok()? {
        let path = entry.ok()?.path();
        if path.join(".git").is_dir() {
            return Some(path);
        }
        if path.is_dir() {
            if let Some(checkout) = find_git_checkout(&path) {
                return Some(checkout);
            }
        }
    }
    None
}

#[test]
fn path_dependencies_import_public_items_and_replay_without_the_tree() {
    let dir = TestDir::new("path-deps");
    write_library(
        &dir.0.join("codec"),
        "pub fn base() -> u32 {\n    return 1u32;\n}\n",
    );
    write_library(&dir.0.join("math"), "");
    fs::write(
        dir.0.join("math/Ak.toml"),
        "[package]\nname = \"math\"\nversion = \"0.1.0\"\n\n[dependencies]\ncodec = { path = \"../codec\" }\n",
    )
    .unwrap();
    fs::write(
        dir.0.join("math/src/lib.ak"),
        "mod secret;\npub mod extra;\nuse codec::base;\npub fn answer() -> u32 {\n    return base();\n}\n",
    )
    .unwrap();
    fs::write(
        dir.0.join("math/src/extra.ak"),
        "use crate::answer;\npub fn from_root() -> u32 {\n    return answer();\n}\n",
    )
    .unwrap();
    fs::write(
        dir.0.join("math/src/secret.ak"),
        "pub fn hidden() -> u32 {\n    return 7u32;\n}\n",
    )
    .unwrap();
    let app = dir.0.join("app");
    fs::create_dir_all(app.join("src")).unwrap();
    fs::write(
        app.join("Ak.toml"),
        "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nmath = { path = \"../math\" }\n",
    )
    .unwrap();
    fs::write(
        app.join("src/main.ak"),
        "use math::extra::from_root;\nfn main() -> u32 {\n    return from_root();\n}\n",
    )
    .unwrap();

    succeeded(ak(&app, &["check"]));
    let lock = fs::read_to_string(app.join("Ak.lock")).unwrap();
    assert!(lock.contains("path = \"../math\""), "{lock}");
    assert!(lock.contains("via = \"math\""), "{lock}");
    assert!(lock.contains("path = \"../codec\""), "{lock}");
    succeeded(ak(&app, &["check"]));
    assert_eq!(fs::read_to_string(app.join("Ak.lock")).unwrap(), lock);

    fs::write(
        app.join("src/main.ak"),
        "use math::secret::hidden;\nfn main() -> u32 {\n    return hidden();\n}\n",
    )
    .unwrap();
    let private = ak(&app, &["check", "--json", "--no-incremental"]);
    assert_eq!(private.status.code(), Some(1));
    let report: serde_json::Value = serde_json::from_slice(&private.stdout).unwrap();
    assert!(
        report["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("private"),
        "{report}"
    );

    fs::write(
        app.join("src/main.ak"),
        "use codec::base;\nfn main() -> u32 {\n    return base();\n}\n",
    )
    .unwrap();
    assert_eq!(
        ak(&app, &["check", "--no-incremental"]).status.code(),
        Some(1)
    );

    fs::write(
        app.join("src/main.ak"),
        "use math::extra::from_root;\nfn main() -> u32 {\n    return from_root();\n}\n",
    )
    .unwrap();
    let snapshot = ak(&app, &["snapshot"]);
    assert!(snapshot.status.success(), "{:?}", snapshot.stderr);
    fs::remove_dir_all(dir.0.join("math")).unwrap();
    fs::remove_dir_all(dir.0.join("codec")).unwrap();
    fs::write(dir.0.join("case.json"), &snapshot.stdout).unwrap();
    succeeded(ak(&dir.0, &["replay", "case.json"]));
}

#[test]
fn git_dependencies_pin_a_commit_and_its_content_hash() {
    let dir = TestDir::new("git-deps");
    let repo = dir.0.join("repo");
    write_library(&repo, "pub fn answer() -> u32 {\n    return 42u32;\n}\n");
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .env("GIT_AUTHOR_NAME", "ak")
            .env("GIT_AUTHOR_EMAIL", "ak@example.com")
            .env("GIT_COMMITTER_NAME", "ak")
            .env("GIT_COMMITTER_EMAIL", "ak@example.com")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output
    };
    git(&["init", "-b", "main"]);
    git(&["add", "."]);
    git(&["commit", "-m", "init"]);
    let rev = String::from_utf8(git(&["rev-parse", "HEAD"]).stdout).unwrap();
    let rev = rev.trim();
    assert_eq!(rev.len(), 40);

    let app = dir.0.join("app");
    fs::create_dir_all(app.join("src")).unwrap();
    fs::write(
        app.join("Ak.toml"),
        format!(
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nrepo = {{ git = \"{}\", rev = \"{rev}\" }}\n",
            repo.to_string_lossy().replace('\\', "/")
        ),
    )
    .unwrap();
    fs::write(
        app.join("src/main.ak"),
        "use repo::answer;\nfn main() -> u32 {\n    return answer();\n}\n",
    )
    .unwrap();
    succeeded(ak(&app, &["check"]));
    let lock = fs::read_to_string(app.join("Ak.lock")).unwrap();
    assert!(lock.contains(&format!("rev = \"{rev}\"")), "{lock}");
    let hash = lock
        .lines()
        .find_map(|line| line.strip_prefix("hash = \""))
        .and_then(|line| line.strip_suffix('"'))
        .unwrap()
        .to_owned();
    assert!(hash.starts_with("sha256:"), "{lock}");

    let checkout = find_git_checkout(&app.join("target/git")).unwrap();
    fs::write(checkout.join("src/lib.ak"), "tampered tracked source").unwrap();
    fs::write(checkout.join("untracked.txt"), "tampered untracked file").unwrap();
    fs::remove_file(app.join("Ak.lock")).unwrap();
    succeeded(ak(&app, &["check"]));
    assert!(!checkout.join("untracked.txt").exists());
    assert_eq!(fs::read_to_string(app.join("Ak.lock")).unwrap(), lock);

    succeeded(ak(&app, &["check"]));
    assert_eq!(fs::read_to_string(app.join("Ak.lock")).unwrap(), lock);

    let tampered = lock.replace(
        &hash,
        "sha256:0000000000000000000000000000000000000000000000000000000000000000",
    );
    fs::write(app.join("Ak.lock"), &tampered).unwrap();
    let mismatch = ak(&app, &["check"]);
    assert_eq!(mismatch.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&mismatch.stderr);
    assert!(stderr.contains("Ak.lock"), "{stderr}");
    assert_eq!(fs::read_to_string(app.join("Ak.lock")).unwrap(), tampered);

    let short = dir.0.join("short");
    fs::create_dir_all(short.join("src")).unwrap();
    fs::write(
        short.join("Ak.toml"),
        "[package]\nname = \"short\"\nversion = \"0.1.0\"\n\n[dependencies]\nrepo = { git = \"https://example.invalid/repo.git\", rev = \"main\" }\n",
    )
    .unwrap();
    fs::write(
        short.join("src/main.ak"),
        "fn main() -> unit { return unit; }\n",
    )
    .unwrap();
    let branch = ak(&short, &["check"]);
    assert_eq!(branch.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&branch.stderr).contains("40-digit"));
}
