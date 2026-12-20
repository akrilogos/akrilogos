use akrilogos::{format_source, CheckTrace, ExternalPackage, IncrementalCache, Project, UsizeWidth};
use clap::{Args, Parser, Subcommand};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    env,
    ffi::OsString,
    fs,
    path::{Component, Path, PathBuf},
    process,
};

mod build;
#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod build_cache;
mod manifest;
mod native_adapter;
mod platform;
mod standalone;

#[derive(Parser)]
#[command(
    name = "ak",
    version,
    about = "Check, build, and run Akrilogos programs"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Create a new Akrilogos package
    New {
        /// Directory to create
        path: PathBuf,
    },
    /// Check a package or source file without building
    #[command(visible_alias = "c")]
    Check {
        #[command(flatten)]
        input: Input,

        /// Print machine-readable diagnostics
        #[arg(long)]
        json: bool,

        /// Check using a target's pointer width and platform interfaces
        #[arg(long, value_name = "TRIPLE")]
        target: Option<String>,

        /// Check without reading or writing the incremental cache
        #[arg(long)]
        no_incremental: bool,

        /// Explain incremental checker decisions on stderr
        #[arg(long, conflicts_with = "no_incremental")]
        explain_incremental: bool,
    },
    /// Build a package or source file
    #[command(visible_alias = "b")]
    Build {
        #[command(flatten)]
        options: BuildOptions,

        /// Emit textual LLVM IR instead of an executable
        #[arg(long, conflicts_with_all = ["release", "c_sources", "libraries"])]
        emit_llvm: bool,
    },
    /// Build and run a package or source file
    #[command(visible_alias = "r")]
    Run {
        #[command(flatten)]
        options: BuildOptions,

        /// Arguments for the program, after --
        #[arg(last = true, value_name = "ARGS")]
        args: Vec<OsString>,
    },
    /// Print canonically formatted source
    Fmt { file: PathBuf },
    /// Save a package or source file and its diagnostics as JSON
    Snapshot {
        #[command(flatten)]
        input: Input,

        /// Capture checks for a target triple
        #[arg(long, value_name = "TRIPLE")]
        target: Option<String>,
    },
    /// Verify the diagnostics recorded in a snapshot
    Replay { file: PathBuf },
}

#[derive(Args)]
struct Input {
    /// Build or check a standalone source file
    #[arg(value_name = "FILE")]
    file: Option<PathBuf>,

    /// Use this manifest instead of looking for Ak.toml in parent directories
    #[arg(long, value_name = "PATH", conflicts_with = "file")]
    manifest_path: Option<PathBuf>,
}

impl Input {
    fn resolve(self) -> Result<(PathBuf, Option<manifest::Package>), String> {
        if let Some(file) = self.file {
            return Ok((file, None));
        }
        let package = manifest::Package::load(self.manifest_path)?;
        Ok((package.root().join("src/main.ak"), Some(package)))
    }
}

#[derive(Args)]
struct BuildOptions {
    #[command(flatten)]
    input: Input,

    /// Build with optimizations
    #[arg(long)]
    release: bool,

    /// Compile for a supported LLVM target triple
    #[arg(long, value_name = "TRIPLE")]
    target: Option<String>,

    /// Compile and link a C source file (repeatable)
    #[arg(long = "c-source", value_name = "PATH")]
    c_sources: Vec<PathBuf>,

    /// Link a system C library (repeatable)
    #[arg(long = "link-lib", value_name = "NAME", value_parser = parse_library)]
    libraries: Vec<String>,

    /// Build without reading or writing the incremental cache
    #[arg(long)]
    no_incremental: bool,

    /// Print build phase timings to stderr
    #[arg(long)]
    timings: bool,

    /// Write the build artifact to this path
    #[arg(short = 'o', long, value_name = "PATH")]
    output: Option<PathBuf>,
}

fn parse_library(name: &str) -> Result<String, String> {
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_+-".contains(&byte))
    {
        return Err(format!("invalid C library name `{name}`"));
    }
    Ok(name.into())
}

fn main() {
    match run(Cli::parse().command) {
        Ok(code) => process::exit(code),
        Err(error) => {
            eprintln!("ak: {error}");
            process::exit(2)
        }
    }
}

fn run(command: Command) -> Result<i32, String> {
    match command {
        Command::New { path } => {
            manifest::create(&path)?;
            Ok(0)
        }
        Command::Check {
            input,
            json,
            target,
            no_incremental,
            explain_incremental,
        } => {
            let (file, package) = input.resolve()?;
            let target = target
                .as_deref()
                .map(akrilogos::Target::parse)
                .transpose()?
                .unwrap_or_else(akrilogos::Target::host);
            check(
                &file,
                package.as_ref(),
                json,
                no_incremental,
                explain_incremental,
                target,
            )
        }
        Command::Build { options, emit_llvm } => {
            let artifact = build::build(options, emit_llvm)?;
            Ok(i32::from(artifact.is_none()))
        }
        Command::Run { options, args } => build::run(options, args),
        Command::Fmt { file } => match format_source(&read(&file)?) {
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
        Command::Snapshot { input, target } => {
            let (file, package) = input.resolve()?;
            let target = target
                .as_deref()
                .map(akrilogos::Target::parse)
                .transpose()?
                .unwrap_or_else(akrilogos::Target::host);
            let snapshot = match package {
                Some(package) => snapshot_package(&file, &package, target)?,
                None => snapshot_standalone(&file, target)?,
            };
            print_json(&snapshot)?;
            Ok(0)
        }
        Command::Replay { file } => replay(&read(&file)?),
    }
}

fn check(
    file: &Path,
    package: Option<&manifest::Package>,
    json: bool,
    no_incremental: bool,
    explain_incremental: bool,
    target: akrilogos::Target,
) -> Result<i32, String> {
    let report_root = if json {
        let root = match package {
            Some(package) => package.root().to_owned(),
            None => env::current_dir().map_err(|error| error.to_string())?,
        };
        report_path_from(file, &root)?;
        Some(root)
    } else {
        None
    };

    if !json && package.is_none() && !no_incremental && target == akrilogos::Target::host() {
        if let Some(cache) = open_build_cache(file, None, false) {
            if Project::cached_check(file, &cache) {
                if explain_incremental {
                    eprintln!("incremental: reused project check");
                }
                cache.save();
                println!("checked {}", file.display());
                return Ok(0);
            }
        }
    }

    let (project, mut cache) = load_build_project(file, package, no_incremental, target)?;
    let diagnostics = match &mut cache {
        Some(cache) => {
            if explain_incremental {
                cache.enable_check_trace();
            }
            let diagnostics = project.check_incremental(cache);
            for event in cache.check_trace() {
                match event {
                    CheckTrace::ReusedProject => eprintln!("incremental: reused project check"),
                    CheckTrace::Function {
                        span,
                        name,
                        reused,
                        reason,
                    } => {
                        let action = if *reused { "reused" } else { "checked" };
                        eprintln!(
                            "incremental: {}: {action} `{name}`: {reason}",
                            project.path_for(*span).display()
                        );
                    }
                }
            }
            diagnostics
        }
        None => {
            if explain_incremental {
                eprintln!("incremental: cache unavailable");
            }
            project.check()
        }
    };
    if diagnostics.is_empty() {
        if let Some(cache) = cache {
            cache.save();
        }
    }
    if let Some(root) = report_root {
        print_json(&project.report(&diagnostics, |path| report_path_from(path, &root))?)?;
        return Ok(i32::from(!diagnostics.is_empty()));
    }
    if diagnostics.is_empty() {
        if let Some(package) = package {
            eprintln!("    Checked {}", package.name);
        } else {
            println!("checked {}", file.display());
        }
        return Ok(0);
    }
    for diagnostic in diagnostics.items {
        if package.is_some() || project.has_modules() {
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

fn read(file: &Path) -> Result<String, String> {
    fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))
}

fn load_build_project(
    file: &Path,
    package: Option<&manifest::Package>,
    no_incremental: bool,
    target: akrilogos::Target,
) -> Result<(Project, Option<IncrementalCache>), String> {
    let mut cache = open_build_cache(file, package, no_incremental);
    let project = load_build_sources(
        file,
        package
            .map(|package| package.dependencies.as_slice())
            .unwrap_or(&[]),
        cache.as_mut(),
        target,
    )?;
    Ok((project, cache))
}

fn open_build_cache(
    file: &Path,
    package: Option<&manifest::Package>,
    no_incremental: bool,
) -> Option<IncrementalCache> {
    let directory = if no_incremental {
        None
    } else if let Some(package) = package {
        Some(package.root().join("target").join("ak-incremental"))
    } else {
        user_cache_directory().map(|root| root.join("akrilogos").join("incremental"))
    };
    directory.map(|directory| IncrementalCache::open(Some(&directory), file))
}

fn load_build_sources(
    file: &Path,
    dependencies: &[ExternalPackage],
    cache: Option<&mut IncrementalCache>,
    target: akrilogos::Target,
) -> Result<Project, String> {
    Project::load_for_target(file, dependencies, cache, target)
        .map_err(|error| format!("{}: {error}", file.display()))
}

fn user_cache_directory() -> Option<PathBuf> {
    let absolute_env = |name| {
        env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    if cfg!(windows) {
        absolute_env("LOCALAPPDATA")
    } else {
        absolute_env("XDG_CACHE_HOME")
            .or_else(|| absolute_env("HOME").map(|home| home.join(".cache")))
    }
}

fn print_json(value: &Value) -> Result<(), String> {
    println!(
        "{}",
        serde_json::to_string_pretty(value).map_err(|error| error.to_string())?
    );
    Ok(())
}

fn snapshot_standalone(file: &Path, target: akrilogos::Target) -> Result<Value, String> {
    let root = env::current_dir().map_err(|error| error.to_string())?;
    let path = report_path_from(file, &root)?;
    let project = Project::load_for_target(file, &[], None, target)
        .map_err(|error| format!("{}: {error}", file.display()))?;
    let sources = project
        .source_inputs()
        .map(|(file, _, bytes)| {
            let source = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
            Ok::<_, String>((report_path_from(file, &root)?, source))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    let load_errors = project
        .module_load_errors()
        .map(|(file, error)| Ok((report_path_from(file, &root)?, error)))
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    let expected = project.report(&project.check(), |file| report_path_from(file, &root))?;
    Ok(json!({
        "snapshot_version": 1,
        "path": path,
        "source": read(file)?,
        "sources": sources,
        "module_load_errors": load_errors,
        "target": target.triple,
        "usize_bits": target.pointer_bits(),
        "expected": expected,
    }))
}

fn report_path_from(path: &Path, root: &Path) -> Result<String, String> {
    let path = comparable_path(path);
    let root = comparable_path(root);
    if !path.is_absolute() {
        return normalize_relative(&path);
    }
    if root.as_os_str().is_empty() || !root.is_absolute() {
        return Err("path is outside the current workspace".into());
    }
    if let Ok(relative) = path.strip_prefix(&root) {
        return normalize_relative(relative);
    }
    let mut ups = 0usize;
    let mut base = root;
    loop {
        let Some(parent) = base
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        else {
            return Err("path is outside the current workspace".into());
        };
        ups += 1;
        if ups > 32 {
            return Err("path is outside the current workspace".into());
        }
        if let Ok(relative) = path.strip_prefix(parent) {
            let mut parts = vec!["..".to_owned(); ups];
            if !relative.as_os_str().is_empty() {
                parts.push(normalize_relative(relative)?);
            }
            return Ok(parts.join("/"));
        }
        base = parent.to_path_buf();
    }
}

fn comparable_path(path: &Path) -> PathBuf {
    if !path.is_absolute() {
        return path.to_path_buf();
    }
    // Windows canonicalize keeps the \\?\ prefix and expands 8.3 names.
    // JSON paths have to compare the same spelling on both sides.
    // A missing module file cannot be canonicalized itself; walk up to the
    // directory that does exist so it still matches the package root.
    let plain = strip_windows_verbatim(path);
    if let Ok(canonical) = plain.canonicalize() {
        return strip_windows_verbatim(&canonical);
    }
    let mut suffix = Vec::new();
    let mut cursor = plain.as_path();
    while let Some(parent) = cursor.parent() {
        if parent.as_os_str().is_empty() || parent == cursor {
            break;
        }
        let Some(name) = cursor.file_name() else {
            break;
        };
        suffix.push(name.to_os_string());
        if let Ok(canonical) = parent.canonicalize() {
            let mut combined = strip_windows_verbatim(&canonical);
            for name in suffix.iter().rev() {
                combined.push(name);
            }
            return combined;
        }
        cursor = parent;
    }
    plain
}

fn strip_windows_verbatim(path: &Path) -> PathBuf {
    let text = path.as_os_str().to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path.to_path_buf()
}

fn normalize_relative(path: &Path) -> Result<String, String> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                parts.push(part.to_str().ok_or("expected UTF-8 path")?.to_owned())
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if parts.last().is_some_and(|part| part != "..") {
                    parts.pop();
                } else {
                    parts.push("..".to_owned());
                }
            }
            _ => return Err("path is outside the current workspace".into()),
        }
    }
    if parts.is_empty() {
        return Err("expected a workspace-relative file path".into());
    }
    Ok(parts.join("/"))
}

fn snapshot_package(
    file: &Path,
    package: &manifest::Package,
    target: akrilogos::Target,
) -> Result<Value, String> {
    let root = package.root();
    let path = report_path_from(file, root)?;
    let project = Project::load_for_target(file, &package.dependencies, None, target)
        .map_err(|error| format!("{}: {error}", file.display()))?;
    let sources = project
        .source_inputs()
        .map(|(file, _, bytes)| {
            let source = std::str::from_utf8(bytes).map_err(|error| error.to_string())?;
            Ok::<_, String>((report_path_from(file, root)?, source))
        })
        .collect::<Result<BTreeMap<_, _>, _>>()?;
    let load_errors = project
        .module_load_errors()
        .map(|(file, error)| Ok((report_path_from(file, root)?, error)))
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    let expected = project.report(&project.check(), |file| report_path_from(file, root))?;
    let mut snapshot = json!({
        "snapshot_version": 1,
        "path": path,
        "sources": sources,
        "module_load_errors": load_errors,
        "target": target.triple,
        "usize_bits": target.pointer_bits(),
        "expected": expected,
    });
    if !package.dependencies.is_empty() {
        snapshot["dependencies"] = snapshot_dependencies(&package.dependencies, root)?;
    }
    Ok(snapshot)
}

fn snapshot_dependencies(dependencies: &[ExternalPackage], root: &Path) -> Result<Value, String> {
    dependencies
        .iter()
        .map(|dependency| {
            Ok(json!({
                "name": dependency.name,
                "root": report_path_from(&dependency.root, root)?,
                "dependencies": snapshot_dependencies(&dependency.dependencies, root)?,
            }))
        })
        .collect()
}

fn snapshot_path(path: &str) -> Result<PathBuf, String> {
    let path_buf = PathBuf::from(path);
    if path_buf.is_absolute() || report_path_from(&path_buf, Path::new(""))? != path {
        return Err("snapshot path must be normalized and workspace-relative".into());
    }
    Ok(path_buf)
}

fn snapshot_external_packages(value: Option<&Value>) -> Result<Vec<ExternalPackage>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let items = value
        .as_array()
        .ok_or("snapshot dependencies must be an array")?;
    items
        .iter()
        .map(|dependency| {
            let name = dependency["name"]
                .as_str()
                .ok_or("snapshot dependency is missing a name")?;
            let root = dependency["root"]
                .as_str()
                .ok_or("snapshot dependency is missing a root")?;
            Ok(ExternalPackage {
                name: name.to_owned(),
                root: snapshot_path(root)?,
                dependencies: snapshot_external_packages(dependency.get("dependencies"))?,
            })
        })
        .collect()
}

fn snapshot_inputs(value: &Value) -> Result<BTreeMap<PathBuf, String>, String> {
    let entries = value
        .as_object()
        .ok_or("snapshot inputs must be a JSON object")?;
    entries
        .iter()
        .map(|(path, text)| {
            let text = text.as_str().ok_or("snapshot input must be a string")?;
            Ok((snapshot_path(path)?, text.to_owned()))
        })
        .collect()
}

fn report_span_is_valid(span: &Value) -> bool {
    let (Some(start), Some(end)) = (span["start"].as_u64(), span["end"].as_u64()) else {
        return false;
    };
    span["path"].is_string() && start <= end
}

fn report_diagnostic_is_valid(diagnostic: &Value) -> bool {
    diagnostic["rule_id"].is_string()
        && diagnostic["severity"].as_str() == Some("error")
        && diagnostic["message"].is_string()
        && report_span_is_valid(&diagnostic["primary"])
        && diagnostic["related"].as_array().is_some_and(|spans| {
            spans
                .iter()
                .all(|span| report_span_is_valid(span) && span["message"].is_string())
        })
        && diagnostic.get("fix").is_none_or(|fix| {
            fix["file_digest"].is_string()
                && report_span_is_valid(&fix["span"])
                && fix["replacement"].is_string()
        })
}

fn replay(snapshot: &str) -> Result<i32, String> {
    let snapshot: Value = serde_json::from_str(snapshot).map_err(|error| error.to_string())?;
    if snapshot["snapshot_version"].as_u64() != Some(1) {
        return Err("unsupported snapshot version".into());
    }
    let path = snapshot["path"]
        .as_str()
        .ok_or("snapshot is missing its path")?;
    let root = snapshot_path(path)?;
    let recorded_usize_bits = snapshot["usize_bits"]
        .as_u64()
        .ok_or("snapshot has an invalid usize width")?;
    let usize_bits = match recorded_usize_bits {
        16 => UsizeWidth::Bits16,
        32 => UsizeWidth::Bits32,
        64 => UsizeWidth::Bits64,
        _ => unreachable!("usize width was validated"),
    };
    let triple = snapshot["target"]
        .as_str()
        .ok_or("snapshot is missing its target triple")?;
    let target = akrilogos::Target::parse(triple)?;
    if u64::from(target.pointer_bits()) != recorded_usize_bits {
        return Err("snapshot target and usize width do not match".into());
    }
    let expected = snapshot
        .get("expected")
        .ok_or("snapshot is missing its expected report")?;
    if expected["schema_version"].as_u64() != Some(1)
        || !expected["source_digest"].is_string()
        || !expected["diagnostics"]
            .as_array()
            .is_some_and(|diagnostics| diagnostics.iter().all(report_diagnostic_is_valid))
    {
        return Err("snapshot has an invalid expected report".into());
    }
    let sources = snapshot_inputs(
        snapshot
            .get("sources")
            .ok_or("snapshot is missing its source inputs")?,
    )?;
    let load_errors = snapshot_inputs(
        snapshot
            .get("module_load_errors")
            .ok_or("snapshot is missing its module load errors")?,
    )?;
    let dependencies = snapshot_external_packages(snapshot.get("dependencies"))?;
    let project = Project::load_snapshot_for_target(
        &root,
        sources,
        load_errors,
        usize_bits,
        target,
        &dependencies,
    )?;
    let actual = project.report(&project.check(), |file| {
        report_path_from(file, Path::new(""))
    })?;
    if &actual == expected {
        println!("replayed {path}");
        Ok(0)
    } else {
        eprintln!("ak: replay differs from the expected report");
        print_json(&actual)?;
        Ok(1)
    }
}

#[cfg(all(test, unix))]
mod path_tests {
    use super::report_path_from;
    use std::{fs, process};

    #[test]
    fn missing_module_follows_the_canonical_parent() {
        let root = std::env::temp_dir().join(format!("ak-path-{}", process::id()));
        let real = root.join("real");
        let link = root.join("link");
        fs::create_dir_all(real.join("src")).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let missing = link.join("src").join("helper.ak");
        let relative = report_path_from(&missing, &real).unwrap();
        let _ = fs::remove_dir_all(&root);
        assert_eq!(relative, "src/helper.ak");
    }
}
