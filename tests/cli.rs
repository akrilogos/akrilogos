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
fn replays_borrow_diagnostics_with_and_without_related_spans() {
    let dir = TestDir::new("borrow-snapshot");
    fs::write(
        dir.0.join("case.ak"),
        "fn f() -> u8 { var x: u8 = 1u8; region 'r { let r: &'r u8 = borrow['r](x); x = 2u8; return copy(*r); } }",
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
    assert_eq!(value["snapshot_version"], 2);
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
use reading::read;

fn keep['r, T: Copy](value: &'r T) -> &'r T from(value) {
    return value;
}

fn main() -> u32 {
    var result = 0u32;
    let reading = read();
    match reading {
        .End { return 1u32; }
        .Value(value) {
            region 'r {
                let source = borrow['r](value);
                let reference = keep['r, u32](source);
                result = copy(*reference);
            }
        }
    }
    return result;
}
"#,
    )
    .unwrap();
    fs::write(
        dir.0.join("reading.ak"),
        r#"pub enum Reading { Value(u32), End }
pub fn read() -> Reading { return Reading::Value(42u32); }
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
