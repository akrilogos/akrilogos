use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "ak-wasm-{name}-{}-{}",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn source(&self, source: &str) -> PathBuf {
        let path = self.0.join("main.ak");
        fs::write(&path, source).unwrap();
        path
    }

    fn ak(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ak"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap()
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn wasm_target_uses_32_bit_usize_and_exports_main() {
    let dir = TestDir::new("module");
    let source = dir.source(
        "fn identity(value: usize) -> usize { return value; }\n\
         fn main() -> u32 {\n\
             if identity(4294967295usize) == 4294967295usize { return 42u32; }\n\
             return 0u32;\n\
         }\n",
    );
    let ir_path = dir.0.join("main.ll");
    let ir = dir.ak(&[
        "build",
        "--target",
        "wasm32-unknown-unknown",
        "--emit-llvm",
        source.to_str().unwrap(),
        "-o",
        ir_path.to_str().unwrap(),
    ]);
    assert!(ir.status.success(), "{ir:?}");
    let ir = fs::read_to_string(ir_path).unwrap();
    assert!(ir.contains("target triple = \"wasm32-unknown-unknown\""));
    assert!(ir.contains("define internal i32 @ak.0(i32 %arg0)"), "{ir}");

    let targets = Command::new("clang").arg("--print-targets").output();
    let linker = Command::new("wasm-ld").arg("--version").output();
    let Ok(targets) = targets else { return };
    let Ok(linker) = linker else { return };
    if !targets.status.success()
        || !String::from_utf8_lossy(&targets.stdout).contains("wasm32")
        || !linker.status.success()
    {
        return;
    }

    let wasm_path = dir.0.join("main.wasm");
    let build = dir.ak(&[
        "build",
        "--target",
        "wasm32-unknown-unknown",
        source.to_str().unwrap(),
    ]);
    assert!(build.status.success(), "{build:?}");
    let wasm = fs::read(wasm_path).unwrap();
    assert_eq!(&wasm[..8], b"\0asm\x01\0\0\0");
    assert!(exports_function(&wasm, "main"), "missing main export");
    assert!(
        !has_section(&wasm, 2),
        "module unexpectedly imports host APIs"
    );
    assert!(
        !has_section(&wasm, 8),
        "module unexpectedly has a start function"
    );

    let slices = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/slices.ak");
    let slice_build = dir.ak(&[
        "build",
        "--target",
        "wasm32-unknown-unknown",
        slices.to_str().unwrap(),
        "-o",
        "slices.wasm",
    ]);
    assert!(slice_build.status.success(), "{slice_build:?}");
    let slices_wasm = fs::read(dir.0.join("slices.wasm")).unwrap();
    assert!(exports_function(&slices_wasm, "main"));
    assert!(!has_section(&slices_wasm, 2));
}

#[test]
fn wasm_target_reports_native_system_calls_with_a_rule_id() {
    let dir = TestDir::new("unsupported-io");
    let source = dir.source(
        "use std::fs::empty_file;\n\
         use std::fs::close_file;\n\
         fn main() -> u32 effects(block, foreign, io, nondeterministic, release) {\n\
             let file = empty_file();\n\
             let closed = close_file(move(file));\n\
             if closed { return 1u32; }\n\
             return 0u32;\
         }\n",
    );
    let check = dir.ak(&[
        "check",
        "--json",
        "--target",
        "wasm32-unknown-unknown",
        source.to_str().unwrap(),
    ]);
    assert_eq!(check.status.code(), Some(1), "{check:?}");
    let report: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(report["target"], "wasm32-unknown-unknown");
    assert!(
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|diagnostic| diagnostic["rule_id"] == "P001"),
        "{report}"
    );

    let snapshot = dir.ak(&[
        "snapshot",
        "--target",
        "wasm32-unknown-unknown",
        source.to_str().unwrap(),
    ]);
    assert!(snapshot.status.success(), "{snapshot:?}");
    let snapshot_report: serde_json::Value = serde_json::from_slice(&snapshot.stdout).unwrap();
    assert_eq!(snapshot_report["expected"], report);
    fs::write(dir.0.join("wasm-io.json"), snapshot.stdout).unwrap();

    let build = dir.ak(&[
        "build",
        "--target",
        "wasm32-unknown-unknown",
        source.to_str().unwrap(),
        "-o",
        "main.wasm",
    ]);
    assert_eq!(build.status.code(), Some(1), "{build:?}");
    let stderr = String::from_utf8_lossy(&build.stderr);
    assert!(stderr.contains("P001"), "{stderr}");
    assert!(stderr.contains("unavailable for this target"), "{stderr}");

    fs::remove_file(source).unwrap();
    let replay = dir.ak(&["replay", "wasm-io.json"]);
    assert!(replay.status.success(), "{replay:?}");
}

#[test]
fn target_check_uses_pointer_width_and_records_its_configuration() {
    let dir = TestDir::new("target-check");
    let source = dir.source("fn main() -> usize { return 4294967296usize; }\n");
    let host = dir.ak(&["check", "--json", source.to_str().unwrap()]);
    assert!(host.status.success(), "{host:?}");

    let wasm = dir.ak(&[
        "check",
        "--json",
        "--target",
        "wasm32-unknown-unknown",
        source.to_str().unwrap(),
    ]);
    assert_eq!(wasm.status.code(), Some(1), "{wasm:?}");
    let report: serde_json::Value = serde_json::from_slice(&wasm.stdout).unwrap();
    assert_eq!(report["target"], "wasm32-unknown-unknown");
    assert_eq!(report["usize_bits"], 32);
    assert_eq!(report["diagnostics"][0]["rule_id"], "T001");
}

#[test]
fn target_snapshots_replay_with_the_recorded_pointer_width() {
    let dir = TestDir::new("target-snapshot");
    let source = dir.source("fn main() -> usize { return 4294967296usize; }\n");
    let snapshot = dir.ak(&[
        "snapshot",
        "--target",
        "wasm32-unknown-unknown",
        source.to_str().unwrap(),
    ]);
    assert!(snapshot.status.success(), "{snapshot:?}");
    let report: serde_json::Value = serde_json::from_slice(&snapshot.stdout).unwrap();
    assert_eq!(report["snapshot_version"], 1);
    assert_eq!(report["target"], "wasm32-unknown-unknown");
    assert_eq!(report["usize_bits"], 32);
    assert_eq!(report["expected"]["diagnostics"][0]["rule_id"], "T001");

    let case = dir.0.join("case.json");
    fs::write(&case, snapshot.stdout).unwrap();
    fs::remove_file(source).unwrap();
    let replay = dir.ak(&["replay", "case.json"]);
    assert_eq!(replay.status.code(), Some(0), "{replay:?}");
    assert!(String::from_utf8_lossy(&replay.stdout).contains("replayed"));
}

#[test]
fn wasm_target_rejects_native_abi_declarations() {
    let dir = TestDir::new("native-abi");
    let source = dir.source(
        "extern \"c\" fn foreign_value() -> u32 effects(foreign);\n\
         fn main() -> u32 effects(foreign) {\n\
             return unsafe { foreign_value() };\n\
         }\n",
    );
    let check = dir.ak(&[
        "check",
        "--json",
        "--target",
        "wasm32-unknown-unknown",
        source.to_str().unwrap(),
    ]);
    assert_eq!(check.status.code(), Some(1), "{check:?}");
    let report: serde_json::Value = serde_json::from_slice(&check.stdout).unwrap();
    assert!(
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|diagnostic| diagnostic["rule_id"] == "C002"),
        "{report}"
    );
}

fn exports_function(wasm: &[u8], wanted: &str) -> bool {
    if wasm.get(..8) != Some(b"\0asm\x01\0\0\0") {
        return false;
    }
    let mut offset = 8;
    while offset < wasm.len() {
        let section = wasm[offset];
        offset += 1;
        let Some(length) = read_u32(wasm, &mut offset) else {
            return false;
        };
        let end = offset.saturating_add(length as usize);
        if end > wasm.len() {
            return false;
        }
        if section == 7 {
            let Some(count) = read_u32(wasm, &mut offset) else {
                return false;
            };
            for _ in 0..count {
                let Some(name_length) = read_u32(wasm, &mut offset) else {
                    return false;
                };
                let name_end = offset.saturating_add(name_length as usize);
                let Some(name) = wasm.get(offset..name_end) else {
                    return false;
                };
                offset = name_end;
                let Some(&kind) = wasm.get(offset) else {
                    return false;
                };
                offset += 1;
                if read_u32(wasm, &mut offset).is_none() {
                    return false;
                }
                if kind == 0 && name == wanted.as_bytes() {
                    return true;
                }
            }
            return false;
        }
        offset = end;
    }
    false
}

fn has_section(wasm: &[u8], wanted: u8) -> bool {
    if wasm.get(..8) != Some(b"\0asm\x01\0\0\0") {
        return false;
    }
    let mut offset = 8;
    while offset < wasm.len() {
        let section = wasm[offset];
        offset += 1;
        let Some(length) = read_u32(wasm, &mut offset) else {
            return false;
        };
        if section == wanted {
            return true;
        }
        let Some(end) = offset.checked_add(length as usize) else {
            return false;
        };
        if end > wasm.len() {
            return false;
        }
        offset = end;
    }
    false
}

fn read_u32(bytes: &[u8], offset: &mut usize) -> Option<u32> {
    let mut value = 0u32;
    let mut shift = 0;
    loop {
        let byte = *bytes.get(*offset)?;
        *offset += 1;
        value |= u32::from(byte & 0x7f).checked_shl(shift)?;
        if byte & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
        if shift >= 32 {
            return None;
        }
    }
}
