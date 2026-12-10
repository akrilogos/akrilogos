use std::{fs, path::Path, process::Command};

pub fn run(directory: &Path, sanitizers: &str, c_sources: &[&Path]) {
    run_with_link_flags(directory, Some(sanitizers), c_sources, &[]);
}

pub fn run_with_link_flags(
    directory: &Path,
    sanitizers: Option<&str>,
    c_sources: &[&Path],
    link_flags: &[&str],
) {
    let sanitizer = match sanitizers {
        Some("address,undefined") => Some("sanitize_address"),
        Some("thread") => Some("sanitize_thread"),
        None => None,
        Some(other) => panic!("unsupported sanitizer set {other}"),
    };
    let ir_input = if let Some(sanitizer) = sanitizer {
        let ir = fs::read_to_string(directory.join("main.ll")).unwrap();
        let mut instrumented = String::new();
        for line in ir.lines() {
            if let Some(signature) = line
                .strip_suffix(" {")
                .filter(|_| line.starts_with("define "))
            {
                instrumented.push_str(signature);
                instrumented.push(' ');
                instrumented.push_str(sanitizer);
                instrumented.push_str(" {");
            } else {
                instrumented.push_str(line);
            }
            instrumented.push('\n');
        }
        fs::write(directory.join("sanitized.ll"), instrumented).unwrap();
        "sanitized.ll"
    } else {
        "main.ll"
    };
    for optimization in ["-O0", "-O2"] {
        let mut clang = Command::new("clang");
        clang.current_dir(directory);
        if let Some(sanitizers) = sanitizers {
            clang.arg(format!("-fsanitize={sanitizers}"));
        }
        let output = clang
            .args([
                optimization,
                "-g",
                "-fno-omit-frame-pointer",
                "-fno-sanitize-recover=all",
                "-Wno-override-module",
                "-pthread",
            ])
            .arg(ir_input)
            .args(c_sources)
            .args(link_flags)
            .args(["-o", "program-under-test"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{optimization}: {output:?}");
        let output = Command::new(directory.join("program-under-test"))
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{optimization}: {}\n{}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
