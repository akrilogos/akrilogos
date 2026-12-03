use std::{
    env,
    ffi::OsString,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{self, Command},
    thread,
};

use akrilogos::CompileMode;

use crate::{
    load_project,
    native_adapter::{fingerprint, optimization_flag, Fingerprint},
    BuildOptions,
};

type NativeAdapter = (&'static str, bool, bool, Fingerprint, &'static [u8]);

const NATIVE_ADAPTERS: &[NativeAdapter] = include!(concat!(env!("OUT_DIR"), "/native_adapters.rs"));

pub(super) fn run(options: BuildOptions, args: Vec<OsString>) -> Result<i32, String> {
    let Some(output) = build(options, false)? else {
        return Ok(1);
    };
    let executable =
        std::path::absolute(&output).map_err(|error| format!("{}: {error}", output.display()))?;
    eprintln!("     Running {}", output.display());
    let status = Command::new(&executable)
        .args(args)
        .status()
        .map_err(|error| format!("could not run {}: {error}", output.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return Ok(128 + signal);
        }
    }
    Ok(status.code().unwrap_or(1))
}

pub(super) fn build(options: BuildOptions, emit_llvm: bool) -> Result<Option<PathBuf>, String> {
    let BuildOptions {
        input,
        release,
        c_sources,
        libraries,
        output,
    } = options;
    let mode = if emit_llvm {
        CompileMode::Module
    } else {
        CompileMode::Executable
    };
    let (source, package) = input.resolve()?;
    let project = load_project(&source)?;
    let ir = match project.compile(mode) {
        Ok(ir) => ir,
        Err(diagnostics) => {
            for diagnostic in diagnostics.items {
                eprintln!(
                    "{}:{diagnostic}",
                    project.path_for(diagnostic.span).display()
                );
            }
            return Ok(None);
        }
    };

    let output = match (output, &package) {
        (Some(path), _) => path,
        (None, Some(package)) => {
            let profile = if release { "release" } else { "debug" };
            let directory = package.root().join("target").join(profile);
            fs::create_dir_all(&directory)
                .map_err(|error| format!("{}: {error}", directory.display()))?;
            directory.join(format!("{}{}", package.name, output_suffix(mode)))
        }
        (None, None) => default_output(&source, mode),
    };
    let c_sources = c_sources
        .iter()
        .map(|path| resolve(path))
        .collect::<Result<Vec<_>, _>>()?;
    if output
        .canonicalize()
        .is_ok_and(|path| project.contains_source(&path) || c_sources.contains(&path))
    {
        return Err("output path refers to the source file".into());
    }
    if let Some(package) = &package {
        if output.canonicalize().is_ok_and(|path| {
            package
                .manifest
                .canonicalize()
                .is_ok_and(|manifest| path == manifest)
        }) {
            return Err("output path refers to the package manifest".into());
        }
    }
    match fs::metadata(&output) {
        Ok(metadata) if !metadata.is_file() => {
            return Err(format!(
                "{}: output must be a regular file",
                output.display()
            ));
        }
        Err(error) if error.kind() != ErrorKind::NotFound => {
            return Err(format!("{}: {error}", output.display()));
        }
        _ => {}
    }

    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let scratch = BuildDir::new(&resolve(parent)?)?;
    let ir_path = scratch.0.join("program.ll");
    fs::write(&ir_path, ir).map_err(|error| format!("writing LLVM IR: {error}"))?;

    let artifact = match mode {
        CompileMode::Module => ir_path,
        CompileMode::Executable => {
            let adapters = project.native_sources().collect::<Vec<_>>();
            for &(name, source) in &adapters {
                fs::write(scratch.0.join(name), source)
                    .map_err(|error| format!("writing {name}: {error}"))?;
            }
            let pthread = project.needs_pthreads();
            let precompiled = precompiled_adapters(&scratch.0, &adapters, release, pthread);
            let executable = scratch
                .0
                .join(format!("program{}", env::consts::EXE_SUFFIX));
            let mut clang = Command::new("clang");
            if pthread {
                clang.arg("-pthread");
            }
            clang
                .arg(optimization_flag(release))
                .args(["-Wno-override-module", "-x", "ir"])
                .arg(&ir_path);
            if !c_sources.is_empty() {
                clang.args(["-x", "c"]).args(&c_sources);
            }
            if let Some(objects) = precompiled {
                clang.args(["-x", "none"]).args(objects);
            } else if !adapters.is_empty() {
                clang
                    .args(["-x", "c"])
                    .args(adapters.iter().map(|(name, _)| scratch.0.join(name)));
            }
            clang.args(libraries.iter().map(|library| format!("-l{library}")));
            if project.needs_libm() && !libraries.iter().any(|library| library == "m") {
                clang.arg("-lm");
            }
            let status = clang
                .arg("-o")
                .arg(&executable)
                .status()
                .map_err(|error| format!("could not run clang: {error}"))?;
            if !status.success() {
                return Err(format!("clang failed ({status})"));
            }
            executable
        }
    };

    // Publish only after the entire build has succeeded.
    fs::rename(artifact, &output).map_err(|error| format!("{}: {error}", output.display()))?;
    if let Some(package) = package {
        eprintln!("       Built {} ({})", package.name, output.display());
    }
    Ok(Some(output))
}

fn precompiled_adapters(
    directory: &Path,
    adapters: &[(&str, &str)],
    release: bool,
    pthread: bool,
) -> Option<Vec<PathBuf>> {
    if adapters.is_empty() {
        return None;
    }
    let objects = adapters
        .iter()
        .map(|(name, _)| {
            NATIVE_ADAPTERS
                .iter()
                .find(|(source, optimized, threaded, _, _)| {
                    source == name && *optimized == release && *threaded == pthread
                })
        })
        .collect::<Option<Vec<_>>>()?;

    thread::scope(|scope| {
        let probes = objects
            .iter()
            .map(|&&(name, _, _, key, _)| {
                scope.spawn(move || {
                    fingerprint(directory, name, release, pthread, |_| {}) == Some(key)
                })
            })
            .collect::<Vec<_>>();
        // Join every probe before selecting the compilation path.
        probes.into_iter().fold(true, |matched, probe| {
            probe.join().unwrap_or(false) && matched
        })
    })
    .then_some(())?;

    objects
        .into_iter()
        .map(|(name, _, _, _, object)| {
            let path = directory.join(name).with_extension("o");
            fs::write(&path, object).ok()?;
            Some(path)
        })
        .collect()
}

fn output_suffix(mode: CompileMode) -> &'static str {
    match mode {
        CompileMode::Module => ".ll",
        CompileMode::Executable => env::consts::EXE_SUFFIX,
    }
}

fn default_output(source: &Path, mode: CompileMode) -> PathBuf {
    let extension = output_suffix(mode).trim_start_matches('.');
    let output = source.with_extension(extension);
    if output == source {
        let mut file_name = source.file_name().unwrap().to_os_string();
        file_name.push(if extension == "ll" { ".ll" } else { ".out" });
        source.with_file_name(file_name)
    } else {
        output
    }
}

fn resolve(path: &Path) -> Result<PathBuf, String> {
    path.canonicalize()
        .map_err(|error| format!("{}: {error}", path.display()))
}

struct BuildDir(PathBuf);

impl BuildDir {
    fn new(parent: &Path) -> Result<Self, String> {
        for attempt in 0..100 {
            let path = parent.join(format!(".akrilogos-build-{}-{attempt}", process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
        }
        Err(format!(
            "could not create a build directory in {}",
            parent.display()
        ))
    }
}

impl Drop for BuildDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use akrilogos::compile_source;
    use clap::Parser;

    fn run(args: &[String]) -> Result<i32, String> {
        let cli = crate::Cli::try_parse_from(
            ["ak", "build"]
                .into_iter()
                .chain(args.iter().map(String::as_str)),
        )
        .map_err(|error| error.to_string())?;
        crate::run(cli.command)
    }

    const PROGRAM: &str = r#"
fn main() -> u32 {
    var counter: u32 = 0u32;
    loop {
        counter = add_wrapping_u32(copy(counter), 1u32);
        if less_u32(copy(counter), 5u32) {
            continue;
        } else {
            break;
        }
    }
    var previous: u32 = 0u32;
    region 'write {
        let view: &'write mut u32 = borrow_mut['write](counter);
        previous = add_wrapping_u32(copy(*view), replace['write](move(view)));
    }
    region 'read {
        return add_wrapping_u32(copy(previous), read['read, u32](borrow['read](counter)));
    }
}

fn replace['r](view: &'r mut u32) -> u32 {
    *view = step(comptime true, comptime 38u32);
    return 0u32;
}

fn step(comptime recurse: bool, comptime value: u32) -> u32 {
    if copy(recurse) {
        return step(comptime false, comptime copy(value));
    } else {
        return add_wrapping_u32(copy(value), 4294967295u32);
    }
}

fn read['r, T: Copy](view: &'r T) -> T {
    return copy(*view);
}
"#;

    #[test]
    fn bundled_objects_match_clang_and_reject_changed_sources() {
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let source = dir.0.join("hello.ak");
        fs::write(&source, include_str!("../examples/hello.ak")).unwrap();
        let project = akrilogos::Project::load(&source).unwrap();
        let adapters = project.native_sources().collect::<Vec<_>>();
        for &(name, text) in &adapters {
            fs::write(dir.0.join(name), text).unwrap();
        }
        let ir = dir.0.join("program.ll");
        fs::write(&ir, project.compile(CompileMode::Executable).unwrap()).unwrap();
        let adapter = dir.0.join(adapters[0].0);
        for release in [false, true] {
            let Some(objects) = precompiled_adapters(&dir.0, &adapters, release, false) else {
                continue; // The current Clang installation cannot use the bundle.
            };
            let link = |name: &str, input: &str, adapter: &Path| {
                let output = dir.0.join(name);
                assert!(Command::new("clang")
                    .args([
                        optimization_flag(release),
                        "-Wno-override-module",
                        "-x",
                        "ir"
                    ])
                    .arg(&ir)
                    .args(["-x", input])
                    .arg(adapter)
                    .arg("-o")
                    .arg(&output)
                    .status()
                    .unwrap()
                    .success());
                fs::read(output).unwrap()
            };
            assert_eq!(
                link("bundled", "none", &objects[0]),
                link("compiled", "c", &adapter)
            );
        }
        fs::write(adapter, "int changed;").unwrap();
        for release in [false, true] {
            assert!(precompiled_adapters(&dir.0, &adapters, release, false).is_none());
        }
    }

    #[test]
    fn emits_ir_and_runs_native_builds() {
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let source = dir.0.join("core.ak");
        fs::write(&source, PROGRAM).unwrap();
        let file = source.to_str().unwrap().to_owned();

        assert_eq!(run(&["--emit-llvm".into(), file.clone()]), Ok(0));
        let ir = fs::read_to_string(source.with_extension("ll")).unwrap();
        assert!(ir.contains("define i32 @main()"));
        assert!(ir.contains("icmp ult i32"));
        assert_eq!(
            ir,
            compile_source(PROGRAM, CompileMode::Executable).unwrap()
        );

        if let Err(error) = Command::new("clang").arg("--version").output() {
            assert_eq!(error.kind(), ErrorKind::NotFound);
            return;
        }
        for release in [false, true] {
            let mut args = vec![file.clone()];
            if release {
                args.push("--release".into());
            }
            assert_eq!(run(&args), Ok(0));
            let executable = default_output(&source, CompileMode::Executable);
            assert_eq!(Command::new(executable).status().unwrap().code(), Some(42));
        }
    }

    #[test]
    #[cfg(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_pointer_width = "64"
    ))]
    fn calls_c_symbols_from_native_builds() {
        if let Err(error) = Command::new("clang").arg("--version").output() {
            assert_eq!(error.kind(), ErrorKind::NotFound);
            return;
        }
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let root = dir.0.join("main.ak");
        let bridge = dir.0.join("bridge.c");
        fs::write(
            &root,
            r#"mod bindings;
use bindings::test_bridge_check;
use bindings::test_bridge_finish;
fn main() -> u32 effects(foreign) {
    let byte: u8 = 42u8;
    region 'read {
        test_bridge_finish();
        return test_bridge_check['read](4294967297u64, 4294967298usize, borrow['read](byte));
    }
}
"#,
        )
        .unwrap();
        fs::write(
            dir.0.join("bindings.ak"),
            r#"pub extern "c" fn test_bridge_check['r](wide: u64, length: usize, byte: &'r u8) -> u32 effects(foreign);
pub extern "c" fn test_bridge_finish() -> unit effects(foreign);
"#,
        )
        .unwrap();
        fs::write(
            &bridge,
            r#"#include <stddef.h>
#include <stdint.h>
static int finished;
void test_bridge_finish(void) { finished = 1; }
uint32_t test_bridge_check(uint64_t wide, size_t length, const uint8_t *byte) {
    return finished && wide == 4294967297ULL && length == 4294967298ULL ? *byte : 1;
}
"#,
        )
        .unwrap();

        let root = root.to_str().unwrap().to_owned();
        let args = vec![
            "--c-source".into(),
            bridge.to_str().unwrap().into(),
            root.clone(),
        ];
        assert_eq!(run(&args), Ok(0));
        let executable = default_output(Path::new(&root), CompileMode::Executable);
        assert_eq!(Command::new(executable).status().unwrap().code(), Some(42));

        let mut overwrite = args;
        overwrite.extend(["-o".into(), bridge.to_str().unwrap().into()]);
        assert!(run(&overwrite).unwrap_err().contains("source file"));
    }

    #[test]
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    fn prints_utf8_literals_and_reports_flush_failure() {
        if let Err(error) = Command::new("clang").arg("--version").output() {
            assert_eq!(error.kind(), ErrorKind::NotFound);
            return;
        }
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let source = dir.0.join("main.ak");
        fs::write(&source, include_str!("../examples/hello.ak")).unwrap();
        let executable = dir.0.join("hello");
        let args = [
            "-o".into(),
            executable.to_str().unwrap().into(),
            source.to_str().unwrap().into(),
        ];
        assert_eq!(run(&args), Ok(0));
        let output = Command::new(&executable).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"Hello, World!\n");

        let failed = Command::new(&executable)
            .stdout(fs::File::options().write(true).open("/dev/full").unwrap())
            .status()
            .unwrap();
        assert_eq!(failed.code(), Some(1));

        fs::write(
            &source,
            r#"
use std::io::println;
use std::io::println_error;
use std::io::println_to;
use std::io::release_stderr;
use std::io::release_stdout;

fn message() -> Str {
    return "🦀\0\"\\\t\r\n";
}

fn main(output: own Stdout, error: own Stderr) -> u32 effects(block, foreign, io, nondeterministic) {
    let text: Str = message();
    var printed: bool = false;
    var reported: bool = false;
    region 'r {
        let borrowed: &'r Str = borrow['r](text);
        printed = println_to['r](borrow['r](output), copy(*borrowed));
        reported = println_error['r](borrow['r](error), copy(*borrowed));
    }
    release_stdout(move(output));
    release_stderr(move(error));
    if copy(printed) {} else { return 1u32; }
    if copy(reported) {} else { return 4u32; }
    if println("") {} else { return 2u32; }
    if println("c") {} else { return 3u32; }
    return 0u32;
}
"#,
        )
        .unwrap();
        assert_eq!(run(&args), Ok(0));
        let output = Command::new(&executable).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, "🦀\0\"\\\t\r\n\n\nc\n".as_bytes());
        assert_eq!(output.stderr, "🦀\0\"\\\t\r\n\n".as_bytes());
        let failed = Command::new(&executable)
            .stderr(fs::File::options().write(true).open("/dev/full").unwrap())
            .output()
            .unwrap();
        assert_eq!(failed.status.code(), Some(4));
    }

    #[test]
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    fn bootstrap_lexer_matches_the_rust_lexer() {
        use akrilogos::{
            diagnostics::Diagnostics,
            lexer::{lex, TokenKind},
        };

        if let Err(error) = Command::new("clang").arg("--version").output() {
            assert_eq!(error.kind(), ErrorKind::NotFound);
            return;
        }
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let bootstrap = Path::new(env!("CARGO_MANIFEST_DIR")).join("bootstrap");
        let lexer = bootstrap.join("lexer.ak");
        let executable = dir.0.join("lexer");
        assert_eq!(
            run(&[
                "-o".into(),
                executable.to_str().unwrap().into(),
                lexer.to_str().unwrap().into(),
            ]),
            Ok(0)
        );

        let input = dir.0.join("source.ak");
        let keywords = "pub extern fn enum mod use crate from effects comptime own mut unit let var if match else loop break continue return region copy move borrow borrow_mut true false";
        let lifetime_keywords = keywords
            .split_whitespace()
            .map(|word| format!("'{word} "))
            .collect::<String>();
        let lexical_edges = concat!(
            "0u8 1u16 2u32 3u64 4usize 00u8 0 55 12u32x 12_U32 1U8 256u8 ",
            "0f32 -0.0f64 1.25f64 -0.03e+2f32 12e-3f64 1E5f32 1.f64 1e-f32 -5u32 3f32x ",
            "3usizeusize _ _r Upper9 borrow_mu borrow_mutated 'borrow_other 'ok '0 ",
            "( ) { } [ ] : ; , = & * -> - > :: ::: \"c\" \"C\" / + \0 \x0b \x0c é 零 🦀\u{feff}",
        );
        let across_buffer_growth = format!("//{}\nnext 42u32", "🦀".repeat(3_000));
        for source in [
            "",
            " \r\n\t",
            keywords,
            &lifetime_keywords,
            lexical_edges,
            r#""" "你好，世界！🦀" "// \" \\ \0 \t \r \n" "bad\🦀" "#,
            "\"unterminated\\\nnext \"raw\r\nnext",
            "//零\r//\r\n// end🦀",
            "\"c",
            "'",
            "1usize",
            &across_buffer_growth,
            include_str!("../examples/zlib/main.ak"),
            include_str!("../benchmarks/kernels.ak"),
            include_str!("../bootstrap/lexer.ak"),
        ] {
            fs::write(&input, source).unwrap();
            let output = Command::new(&executable)
                .stdin(fs::File::open(&input).unwrap())
                .output()
                .unwrap();
            assert!(output.status.success(), "{:?}", output);
            let mut diagnostics = Diagnostics::default();
            let tokens = lex(source, &mut diagnostics);
            let mut expected = Vec::new();
            let mut cursor = 0;
            for token in tokens {
                // The Rust lexer skips comments. Its gaps contain comments and whitespace.
                while cursor < token.span.start {
                    if source.as_bytes()[cursor].is_ascii_whitespace() {
                        cursor += 1;
                        continue;
                    }
                    assert!(source[cursor..].starts_with("//"));
                    let start = cursor;
                    cursor += source[cursor..token.span.start]
                        .find(['\r', '\n'])
                        .unwrap_or(token.span.start - cursor);
                    expected.push(format!("9 {start} {cursor}"));
                }
                let kind = match token.kind {
                    TokenKind::Eof => 0,
                    TokenKind::Ident(_) => 1,
                    TokenKind::Lifetime(_) => 2,
                    TokenKind::Integer { .. } => 3,
                    TokenKind::Float { .. } => 11,
                    TokenKind::Keyword(_) => 4,
                    TokenKind::Arrow => 5,
                    TokenKind::PathSeparator => 6,
                    TokenKind::Invalid => 7,
                    TokenKind::CAbi => 8,
                    TokenKind::StringLiteral(_) => 10,
                    TokenKind::Symbol(symbol) => u32::from(symbol),
                };
                expected.push(format!("{kind} {} {}", token.span.start, token.span.end));
                cursor = token.span.end;
            }
            let actual = String::from_utf8(output.stdout).unwrap();
            assert_eq!(actual.lines().collect::<Vec<_>>(), expected, "{source}");
        }
    }

    #[test]
    fn failed_builds_preserve_the_output_and_the_source() {
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let source = dir.0.join("bad.ak");
        let output = dir.0.join("output.ll");
        fs::write(&source, "fn main() -> unit { return false; }").unwrap();
        fs::write(&output, "existing artifact").unwrap();
        let args = [
            "--emit-llvm".into(),
            "-o".into(),
            output.to_str().unwrap().into(),
            source.to_str().unwrap().into(),
        ];
        assert_eq!(run(&args), Ok(1));
        assert_eq!(fs::read_to_string(output).unwrap(), "existing artifact");

        let valid = "fn main() -> unit { return unit; }";
        fs::write(&source, valid).unwrap();
        let mut args = args;
        args[2] = args[3].clone();
        assert!(run(&args).is_err());
        assert_eq!(fs::read_to_string(source).unwrap(), valid);
    }

    #[test]
    fn requires_a_valid_entry_point_only_for_executables() {
        for source in [
            "fn helper() -> unit { return unit; }",
            "fn main() -> bool { return true; }",
        ] {
            let diagnostics = compile_source(source, CompileMode::Executable).unwrap_err();
            assert_eq!(diagnostics.items[0].code, "C001");
            let ir = compile_source(source, CompileMode::Module).unwrap();
            assert!(!ir.contains("@main()"));
        }
    }

    #[test]
    fn executable_ir_only_emits_functions_reachable_from_main() {
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let root = dir.0.join("main.ak");
        fs::write(
            &root,
            "use std::num::min_u32; fn main() -> u32 { return min_u32(42u32, 7u32); }",
        )
        .unwrap();
        let project = akrilogos::Project::load(&root).unwrap();
        let executable = project.compile(CompileMode::Executable).unwrap();
        assert_eq!(executable.matches("define internal").count(), 3);
        let module = project.compile(CompileMode::Module).unwrap();
        assert_eq!(module.matches("define internal").count(), 46);
    }

    #[test]
    fn resolves_enum_signatures_in_their_defining_module() {
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let root = dir.0.join("main.ak");
        fs::write(
            dir.0.join("child.ak"),
            "pub enum Status { Value(u64), Empty } enum Private { Empty } pub fn make() -> Status { return Status::Value(18446744073709551615u64); }",
        )
        .unwrap();
        fs::write(
            &root,
            "mod child; use child::Status; use child::make; fn take(result: Status) -> u32 { match copy(result) { Status::Empty { return 1u32; } Status::Value(value) { return 0u32; } } } fn main() -> u32 { return take(make()); }",
        )
        .unwrap();
        let project = akrilogos::Project::load(&root).unwrap();
        assert!(project.check().is_empty());
        let ir = project.compile(CompileMode::Executable).unwrap();
        assert!(ir.contains("switch i32"));
        assert!(ir.contains("i64 18446744073709551615"));

        fs::write(
            &root,
            "mod child; use child::make; enum Status { Value(u64), Empty } fn main() -> u32 { let result: Status = make(); return 0u32; }",
        )
        .unwrap();
        let project = akrilogos::Project::load(&root).unwrap();
        assert_eq!(project.check().items[0].code, "T001");

        fs::write(&root, "mod child; use child::Private;").unwrap();
        let project = akrilogos::Project::load(&root).unwrap();
        assert!(project.check().items[0].message.contains("is private"));
    }

    #[test]
    fn builds_nested_modules_from_one_root() {
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let root = dir.0.join("main.ak");
        let math = dir.0.join("math.ak");
        fs::create_dir(dir.0.join("math")).unwrap();
        fs::write(&root, "mod math; use math::double::answer; pub fn helper() -> u32 { return 21u32; } fn main() -> u32 { return answer(); }").unwrap();
        fs::write(&math, "pub mod double; fn main() -> u32 { return 1u32; }").unwrap();
        fs::write(dir.0.join("math/double.ak"), "use crate::helper; pub fn answer() -> u32 { return add_wrapping_u32(local(), helper()); } fn local() -> u32 { return 21u32; }").unwrap();
        let file = root.to_str().unwrap().to_owned();

        assert_eq!(
            crate::run(
                crate::Cli::try_parse_from(["ak", "check", &file])
                    .unwrap()
                    .command
            ),
            Ok(0)
        );
        assert_eq!(run(&["--emit-llvm".into(), file.clone()]), Ok(0));
        let ir = fs::read_to_string(root.with_extension("ll")).unwrap();
        assert_eq!(ir.matches("define i32 @main()").count(), 1);
        assert!(ir.contains("add i32"));

        let error = run(&[
            "--emit-llvm".into(),
            "-o".into(),
            math.to_str().unwrap().into(),
            file.clone(),
        ])
        .unwrap_err();
        assert!(error.contains("source file"));
        assert!(fs::read_to_string(&math)
            .unwrap()
            .starts_with("pub mod double;"));

        if Command::new("clang").arg("--version").output().is_ok() {
            assert_eq!(run(&[file]), Ok(0));
            let executable = default_output(&root, CompileMode::Executable);
            assert_eq!(Command::new(executable).status().unwrap().code(), Some(42));
        }

        fs::write(&root, "mod math; pub fn helper() -> u32 { return 21u32; }").unwrap();
        let project = load_project(&root).unwrap();
        assert_eq!(
            project.compile(CompileMode::Executable).unwrap_err().items[0].code,
            "C001"
        );
        assert!(!project
            .compile(CompileMode::Module)
            .unwrap()
            .contains("@main()"));
    }

    #[test]
    fn reports_private_and_missing_modules_at_the_declaration_or_import() {
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let root = dir.0.join("main.ak");
        fs::write(
            dir.0.join("math.ak"),
            "fn hidden() -> unit { return unit; }",
        )
        .unwrap();
        for (source, primary, message) in [
            (
                "mod math; use math::hidden;",
                "use math::hidden;",
                "is private",
            ),
            ("mod math; mod math;", "mod math;", "duplicate module"),
            ("mod absent;", "mod absent;", "cannot load module"),
        ] {
            fs::write(&root, source).unwrap();
            let project = load_project(&root).unwrap();
            let diagnostics = project.check();
            let [diagnostic] = diagnostics.items.as_slice() else {
                panic!("{diagnostics:?}")
            };
            assert_eq!(diagnostic.code, "N001");
            assert!(diagnostic.message.contains(message));
            assert_eq!(project.path_for(diagnostic.span), root);
            assert_eq!(&source[diagnostic.span.start..diagnostic.span.end], primary);
        }
    }

    #[test]
    fn checks_cross_module_contracts_and_reports_the_calling_file() {
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let root = dir.0.join("main.ak");
        let math = dir.0.join("math.ak");
        let caller = dir.0.join("caller.ak");
        let math_source = "pub fn perform(value: u32) -> unit effects(io) { return unit; } pub fn forward['r](value: &'r u8) -> &'r u8 from(value) { return copy(value); }";
        let caller_source = "// 模块\nuse crate::math::perform; use crate::math::forward; fn run() -> unit { return perform(true); } fn invalid['r](left: &'r u8, right: &'r u8) -> &'r u8 from(left) { return forward['r](copy(right)); } fn incomplete() -> unit {}";
        fs::write(
            &root,
            "mod math; mod caller; fn main() -> unit { return unit; }",
        )
        .unwrap();
        fs::write(&math, math_source).unwrap();
        fs::write(&caller, caller_source).unwrap();

        let report = || {
            let project = load_project(&root).unwrap();
            let diagnostics = project.check();
            project
                .report(&diagnostics, |path| {
                    path.strip_prefix(&dir.0)
                        .map(|path| path.to_str().unwrap().to_owned())
                })
                .unwrap()
        };
        let before = report();
        let items = before["diagnostics"].as_array().unwrap();
        assert_eq!(items.len(), 4);
        for (code, primary) in [
            ("E001", "perform(true)"),
            ("T001", "true"),
            ("B001", "forward['r](copy(right))"),
            ("T003", "}"),
        ] {
            let item = items.iter().find(|item| item["rule_id"] == code).unwrap();
            assert_eq!(item["primary"]["path"], "caller.ak");
            let start = item["primary"]["start"].as_u64().unwrap() as usize;
            let end = item["primary"]["end"].as_u64().unwrap() as usize;
            assert_eq!(&caller_source[start..end], primary);
        }
        fs::write(math, format!("{math_source}\n")).unwrap();
        let after = report();
        assert_eq!(before["diagnostics"], after["diagnostics"]);
        assert_ne!(before["source_digest"], after["source_digest"]);
    }
}
