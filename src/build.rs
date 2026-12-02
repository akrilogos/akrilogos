use std::{
    env, fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{self, Command},
};

use akrilogos::{compile_source, CompileMode};

use crate::{read, USAGE};

pub(super) fn run(args: &[String]) -> Result<u8, String> {
    let mut mode = CompileMode::Executable;
    let mut release = false;
    let mut output = None;
    let mut source = None;
    let mut flags = true;
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--" if flags => flags = false,
            "--emit-llvm" if flags => mode = CompileMode::Module,
            "--release" if flags => release = true,
            "-o" if flags && output.is_none() => {
                output = Some(PathBuf::from(args.next().ok_or(USAGE)?));
            }
            _ if flags && arg.starts_with('-') => return Err(USAGE.into()),
            _ if source.is_none() => source = Some(arg),
            _ => return Err(USAGE.into()),
        }
    }
    if release && mode == CompileMode::Module {
        return Err(USAGE.into());
    }
    let source = source.ok_or(USAGE)?;
    let ir = match compile_source(&read(source)?, mode) {
        Ok(ir) => ir,
        Err(diagnostics) => {
            for diagnostic in diagnostics.items {
                eprintln!("{source}:{diagnostic}");
            }
            return Ok(1);
        }
    };

    let source_path = Path::new(source);
    let output = output.unwrap_or_else(|| default_output(source_path, mode));
    let source_absolute = resolve(source_path)?;
    if output
        .canonicalize()
        .is_ok_and(|path| path == source_absolute)
    {
        return Err("output path refers to the source file".into());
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
            let executable = scratch
                .0
                .join(format!("program{}", env::consts::EXE_SUFFIX));
            let status = Command::new("clang")
                .arg(if release { "-O2" } else { "-O0" })
                .args(["-Wno-override-module", "-x", "ir"])
                .arg(&ir_path)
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
    Ok(0)
}

fn default_output(source: &Path, mode: CompileMode) -> PathBuf {
    let extension = match mode {
        CompileMode::Module => "ll",
        CompileMode::Executable => env::consts::EXE_EXTENSION,
    };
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
}
