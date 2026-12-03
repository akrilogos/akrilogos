use akrilogos::{
    check_source, check_source_with_options, format_source, CheckOptions, Project, UsizeWidth,
};
use serde_json::{json, Value};
use std::{
    env, fs,
    path::{Component, Path},
    process::ExitCode,
};

mod build;
mod native_adapter;

const USAGE: &str = "usage: akrilogos check [--json] <file>\n       akrilogos build [--release] [--c-source <path>]... [--link-lib <name>]... [-o <output>] <file>\n       akrilogos build --emit-llvm [-o <output>] <file>\n       akrilogos fmt <file>\n       akrilogos snapshot <file>\n       akrilogos replay <snapshot.json>";

fn main() -> ExitCode {
    match run(env::args().skip(1).collect()) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("akrilogos: {error}");
            ExitCode::from(2)
        }
    }
}

fn run(args: Vec<String>) -> Result<u8, String> {
    match args.as_slice() {
        [command, args @ ..] if command == "build" => build::run(args),
        [command, flag, file] if command == "check" && flag == "--json" => {
            report_path(file)?;
            let project = load_project(file)?;
            let diagnostics = project.check();
            print_json(&project.report(&diagnostics, |path| report_path(path))?)?;
            Ok(u8::from(!diagnostics.is_empty()))
        }
        [command, file] if command == "check" => {
            let project = load_project(file)?;
            let diagnostics = project.check();
            if diagnostics.is_empty() {
                println!("checked {file}");
                return Ok(0);
            }
            for diagnostic in diagnostics.items {
                if project.has_modules() {
                    println!(
                        "{}:{diagnostic}",
                        project.path_for(diagnostic.span).display()
                    );
                } else {
                    println!("{diagnostic}");
                }
            }
            Ok(1)
        }
        [command, file] if command == "fmt" => match format_source(&read(file)?) {
            Ok(formatted) => {
                print!("{formatted}");
                Ok(0)
            }
            Err(diagnostics) => {
                for diagnostic in diagnostics.items {
                    eprintln!("{diagnostic}");
                }
                Ok(1)
            }
        },
        [command, file] if command == "snapshot" => {
            let path = report_path(file)?;
            let source = read(file)?;
            let report = check_source(&source).report(&path, &source);
            print_json(
                &json!({"snapshot_version": 1, "path": path, "source": source, "usize_bits": usize::BITS, "expected": report}),
            )?;
            Ok(0)
        }
        [command, file] if command == "replay" => replay(&read(file)?),
        _ => Err(USAGE.into()),
    }
}

fn read(file: &str) -> Result<String, String> {
    fs::read_to_string(file).map_err(|error| format!("{file}: {error}"))
}

fn load_project(file: &str) -> Result<Project, String> {
    Project::load(Path::new(file)).map_err(|error| format!("{file}: {error}"))
}

fn print_json(value: &Value) -> Result<(), String> {
    println!(
        "{}",
        serde_json::to_string_pretty(value).map_err(|error| error.to_string())?
    );
    Ok(())
}

fn report_path(file: impl AsRef<Path>) -> Result<String, String> {
    let cwd = env::current_dir().map_err(|error| error.to_string())?;
    let path = file.as_ref();
    let relative = if path.is_absolute() {
        path.strip_prefix(cwd)
            .map_err(|_| "path is outside the current workspace")?
    } else {
        path
    };
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str().ok_or("expected UTF-8 path")?),
            Component::CurDir => {}
            Component::ParentDir if parts.pop().is_some() => {}
            _ => return Err("path is outside the current workspace".into()),
        }
    }
    if parts.is_empty() {
        return Err("expected a workspace-relative file path".into());
    }
    Ok(parts.join("/"))
}

fn replay(snapshot: &str) -> Result<u8, String> {
    let snapshot: Value = serde_json::from_str(snapshot).map_err(|error| error.to_string())?;
    if snapshot["snapshot_version"].as_u64() != Some(1) {
        return Err("unsupported snapshot version".into());
    }
    let path = snapshot["path"]
        .as_str()
        .ok_or("snapshot is missing its path")?;
    if report_path(path)? != path {
        return Err("snapshot path must be normalized and workspace-relative".into());
    }
    let source = snapshot["source"]
        .as_str()
        .ok_or("snapshot is missing source text")?;
    let usize_bits = match snapshot["usize_bits"].as_u64() {
        Some(16) => UsizeWidth::Bits16,
        Some(32) => UsizeWidth::Bits32,
        Some(64) => UsizeWidth::Bits64,
        _ => return Err("snapshot has an invalid usize width".into()),
    };
    let expected = snapshot
        .get("expected")
        .ok_or("snapshot is missing its expected report")?;
    let options = CheckOptions {
        usize_bits,
        ..CheckOptions::default()
    };
    let actual = check_source_with_options(source, &options).report(path, source);
    if &actual == expected {
        println!("replayed {path}");
        Ok(0)
    } else {
        eprintln!("akrilogos: replay differs from the expected report");
        print_json(&actual)?;
        Ok(1)
    }
}
