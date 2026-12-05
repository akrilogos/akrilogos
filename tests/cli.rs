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
    assert_eq!(value["snapshot_version"], 3);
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

    value["snapshot_version"] = 1.into();
    fs::write(dir.0.join("case.json"), value.to_string()).unwrap();
    succeeded(ak(&dir.0, &["replay", "case.json"]));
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
    assert_eq!(snapshot["snapshot_version"], 4);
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
    succeeded(ak(&dir.0, &["replay", "case.json"]));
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
