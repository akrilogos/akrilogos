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
