use std::{
    env,
    ffi::OsString,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    process::{self, Command},
    thread,
    time::Instant,
};

use akrilogos::{CompileMode, IncrementalCache, Project, Target};

use crate::{
    load_build_sources,
    native_adapter::{fingerprint, optimization_flag, Fingerprint},
    open_build_cache, BuildOptions,
};

type NativeAdapter = (&'static str, bool, bool, Fingerprint, &'static [u8]);

const NATIVE_ADAPTERS: &[NativeAdapter] = include!(concat!(env!("OUT_DIR"), "/native_adapters.rs"));

pub(super) fn run(options: BuildOptions, args: Vec<OsString>) -> Result<i32, String> {
    if options
        .target
        .as_deref()
        .map(Target::parse)
        .transpose()?
        .is_some_and(|target| target.triple != Target::host().triple)
    {
        return Err("`ak run` cannot execute a cross-compiled target".into());
    }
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
        target,
        c_sources,
        libraries,
        no_incremental,
        timings,
        output,
    } = options;
    let target = target.as_deref().map(Target::parse).transpose()?;
    let host_target = Target::host().triple;
    let cross_target = target.is_some_and(|target| target.triple != host_target);
    let mut timings = BuildTimings::new(timings);
    let mode = if emit_llvm {
        CompileMode::Module
    } else {
        CompileMode::Executable
    };
    let (source, package) = input.resolve()?;
    let create_output_parent = output.is_none() && package.is_some();
    let output = match (output, &package) {
        (Some(path), _) => path,
        (None, Some(package)) => {
            let profile = if release { "release" } else { "debug" };
            let mut directory = package.root().join("target");
            if let Some(target) = target {
                directory.push(target.triple);
            }
            let directory = directory.join(profile);
            directory.join(format!("{}{}", package.name, output_suffix(mode, target)))
        }
        (None, None) => default_output(&source, mode, target),
    };
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut cache = open_build_cache(&source, package.as_ref(), no_incremental);
    timings.phase("build setup");

    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let build_key = (target.is_none()
        && cache.is_some()
        && !emit_llvm
        && c_sources.is_empty()
        && libraries.is_empty())
    .then(|| crate::build_cache::BuildCache::key(release))
    .flatten();
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let mut build_cache = None;
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    if let Some(key) = &build_key {
        let manifest_output = package.as_ref().is_some_and(|package| {
            output
                .canonicalize()
                .ok()
                .zip(package.manifest.canonicalize().ok())
                .is_some_and(|(output, manifest)| output == manifest)
        });
        let artifact = cache
            .as_ref()
            .filter(|_| !manifest_output)
            .and_then(|cache| cache.read_build::<crate::build_cache::Artifact>(key));
        timings.phase("executable cache lookup");
        let artifact = artifact.filter(|artifact| {
            let probe = crate::build_cache::BuildCache::probe(clang_command(release, false, None));
            timings.phase("Clang driver probe");
            let matched = probe
                .as_ref()
                .is_some_and(|probe| probe.matches(artifact, &output));
            build_cache = Some(probe);
            matched
        });
        if let Some(artifact) = artifact {
            use std::os::unix::fs::PermissionsExt;

            validate_output(&output)?;
            let mode = fs::symlink_metadata(&output)
                .ok()
                .filter(|metadata| metadata.is_file())
                .map(|metadata| metadata.permissions().mode() & 0o7777);
            if mode == Some(artifact.mode)
                && fs::read(&output).is_ok_and(|bytes| bytes == artifact.bytes)
            {
                up_to_date(&output, package.as_ref());
                timings.phase("existing executable");
                return Ok(Some(output));
            }
            if create_output_parent {
                create_directory(parent)?;
            }
            let scratch = BuildDir::new(&resolve(parent)?)?;
            let path = scratch.0.join("program");
            fs::write(&path, artifact.bytes)
                .and_then(|_| fs::set_permissions(&path, fs::Permissions::from_mode(artifact.mode)))
                .map_err(|error| format!("restoring cached executable: {error}"))?;
            let result = publish_output(&path, output, package.as_ref());
            timings.phase("restore executable");
            return result;
        }
    }

    if emit_llvm
        && target.is_none()
        && package.is_none()
        && c_sources.is_empty()
        && libraries.is_empty()
    {
        validate_output(&output)?;
        if let Some(ir) = cache
            .as_ref()
            .and_then(|cache| Project::cached_ir(&source, &output, mode, cache))
        {
            timings.phase("verified project cache");
            if fs::symlink_metadata(&output)
                .is_ok_and(|metadata| metadata.is_file() && metadata.len() == ir.len() as u64)
                && fs::read(&output).is_ok_and(|existing| existing == ir.as_bytes())
            {
                up_to_date(&output, None);
                timings.phase("existing LLVM IR");
                return Ok(Some(output));
            }
            let scratch = BuildDir::new(&resolve(parent)?)?;
            let path = scratch.0.join("program.ll");
            fs::write(&path, ir).map_err(|error| format!("writing LLVM IR: {error}"))?;
            let result = publish_output(&path, output, None);
            timings.phase("cached LLVM IR output");
            return result;
        }
    }

    let project = load_build_sources(
        &source,
        package
            .as_ref()
            .map(|package| package.dependencies.as_slice())
            .unwrap_or(&[]),
        cache.as_mut(),
        target.unwrap_or_else(Target::host),
    )?;
    timings.phase("source loading and parsing");
    let compiled = match &mut cache {
        Some(cache) => project.compile_incremental(mode, cache),
        None => project.compile(mode),
    };
    timings.phase("checking and LLVM IR");
    let mut ir = match compiled {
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
    if create_output_parent {
        create_directory(parent)?;
    }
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
    validate_output(&output)?;

    if emit_llvm {
        if let Some(cache) = cache {
            cache.save();
            timings.phase("cache publication");
            if fs::symlink_metadata(&output)
                .is_ok_and(|metadata| metadata.is_file() && metadata.len() == ir.len() as u64)
                && fs::read(&output).is_ok_and(|existing| existing == ir.as_bytes())
            {
                up_to_date(&output, package.as_ref());
                return Ok(Some(output));
            }
        }
        let scratch = BuildDir::new(&resolve(parent)?)?;
        let path = scratch.0.join("program.ll");
        fs::write(&path, ir).map_err(|error| format!("writing LLVM IR: {error}"))?;
        let result = publish_output(&path, output, package.as_ref());
        timings.phase("LLVM IR output");
        return result;
    }
    let scratch = BuildDir::new(&resolve(parent)?)?;
    let ir_path = scratch.0.join("program.ll");
    let mut adapters = project.native_sources().collect::<Vec<_>>();
    let curl = project.needs_libcurl(&ir);
    if ir
        .lines()
        .any(|line| line.starts_with("declare ") && line.contains("@ak_task_runtime_"))
    {
        adapters.push(("std-task.c", include_str!("../stdlib/task.c")));
    }
    for (name, source) in project.native_headers().chain(adapters.iter().copied()) {
        fs::write(scratch.0.join(name), source)
            .map_err(|error| format!("writing {name}: {error}"))?;
    }
    let pthread = project.needs_pthreads();
    let zlib = project.needs_zlib();
    let libm = project.needs_libm();
    let libcrypto = project.needs_libcrypto();
    let platform = target.unwrap_or_else(Target::host);
    if platform.wasm()
        && (project.has_c_imports()
            || !adapters.is_empty()
            || !c_sources.is_empty()
            || !libraries.is_empty()
            || pthread
            || libm
            || zlib
            || libcrypto
            || curl)
    {
        return Err(
            "wasm32-unknown-unknown currently supports standalone modules without native C or system-library dependencies".into(),
        );
    }
    let standalone = (platform.linux() || platform.windows())
        && adapters.is_empty()
        && libraries.is_empty()
        && c_sources.is_empty()
        && !pthread
        && !libm
        && !zlib
        && !libcrypto
        && !curl
        && !project.has_c_imports();
    if standalone {
        crate::standalone::add_runtime(&mut ir, platform);
    }
    fs::write(&ir_path, &ir).map_err(|error| format!("writing LLVM IR: {error}"))?;
    let winsock = project.needs_winsock(&ir);
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let trace = build_key
        .as_ref()
        .filter(|_| adapters.is_empty() && !libm && !pthread && !zlib && !libcrypto && !curl)
        .and_then(|key| {
            let probe = build_cache.get_or_insert_with(|| {
                let probe =
                    crate::build_cache::BuildCache::probe(clang_command(release, false, None));
                timings.phase("Clang driver probe");
                probe
            });
            probe
                .as_ref()
                .filter(|probe| probe.supports_linker_trace())
                .map(|probe| (key, probe))
        });
    let executable = scratch
        .0
        .join(format!("program{}", executable_suffix(target)));
    timings.phase("native input preparation");
    let (object, precompiled) = thread::scope(|scope| {
        let precompiled = (!cross_target && !NATIVE_ADAPTERS.is_empty() && !adapters.is_empty())
            .then(|| scope.spawn(|| precompiled_adapters(&scratch.0, &adapters, release, pthread)));
        let object = cache
            .as_mut()
            .filter(|_| target.is_none())
            .map(|cache| native_object(cache, &ir_path, &ir, release, pthread, &mut timings))
            .transpose()
            .map(Option::flatten);
        let precompiled = precompiled.map(|job| job.join().unwrap());
        (object, precompiled)
    });
    let object = object?;
    if precompiled.is_some() {
        timings.phase("native adapter probes");
    }

    let mut clang = clang_command(release, pthread, target.map(|target| target.triple));
    if platform.wasm() {
        clang.args(["-nostdlib", "-Wl,--no-entry", "-Wl,--export=main"]);
    } else if standalone {
        clang.arg("-nostdlib");
        if platform.windows() {
            clang.arg("-Wl,-e,mainCRTStartup");
        } else {
            clang.args(["-static", "-Wl,-e,_start"]);
        }
        if cross_target {
            clang.arg("-fuse-ld=lld");
        }
    }
    if let Some(object) = object {
        clang.arg(object);
    } else {
        clang.args(["-x", "ir"]).arg(&ir_path);
    }
    if !c_sources.is_empty() {
        clang.args(["-x", "c"]).args(&c_sources);
    }
    let mut language = "";
    for (index, (name, _)) in adapters.iter().enumerate() {
        let (input_language, path) = if let Some(object) = precompiled
            .as_ref()
            .and_then(|objects| objects[index].as_ref())
        {
            ("none", object.clone())
        } else {
            ("c", scratch.0.join(name))
        };
        if language != input_language {
            clang.args(["-x", input_language]);
            language = input_language;
        }
        clang.arg(path);
    }
    clang.args(libraries.iter().map(|library| format!("-l{library}")));
    if libm && !libraries.iter().any(|library| library == "m") {
        clang.arg("-lm");
    }
    if zlib && !libraries.iter().any(|library| library == "z") {
        clang.arg("-lz");
    }
    if libcrypto && !libraries.iter().any(|library| library == "crypto") {
        clang.arg("-lcrypto");
    }
    if curl && !libraries.iter().any(|library| library == "curl") {
        clang.arg("-lcurl");
    }
    if standalone && platform.windows() {
        clang.arg("-lkernel32");
    }
    if winsock && !libraries.iter().any(|library| library == "ws2_32") {
        clang.arg("-lws2_32");
    }
    clang.arg("-o").arg(&executable);
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    if let Some((key, build_cache)) = trace {
        let result = clang
            .arg("-Wl,--verbose")
            .env("LC_ALL", "C")
            .output()
            .map_err(|error| format!("could not run clang: {error}"))?;
        if !result.stderr.is_empty() {
            eprint!("{}", String::from_utf8_lossy(&result.stderr));
        }
        if !result.status.success() {
            return Err(format!("clang failed ({})", result.status));
        }
        timings.phase("link");
        if let Some(cache) = cache.as_mut().filter(|_| result.stderr.is_empty()) {
            build_cache.save(
                cache,
                key,
                &project,
                &executable,
                &result.stdout,
                standalone,
            );
        }
    } else {
        run_clang(&mut clang)?;
        timings.phase("link and remaining native compilation");
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    {
        run_clang(&mut clang)?;
        timings.phase("link and remaining native compilation");
    }

    let output = publish_output(&executable, output, package.as_ref())?;
    if let Some(cache) = cache {
        cache.save();
    }
    timings.phase("output and cache publication");
    Ok(output)
}

fn up_to_date(output: &Path, package: Option<&crate::manifest::Package>) {
    if let Some(package) = package {
        eprintln!("    Up to date {} ({})", package.name, output.display());
    }
}

fn validate_output(output: &Path) -> Result<(), String> {
    match fs::metadata(output) {
        Ok(metadata) if !metadata.is_file() => Err(format!(
            "{}: output must be a regular file",
            output.display()
        )),
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(format!("{}: {error}", output.display()))
        }
        _ => Ok(()),
    }
}

fn create_directory(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|error| format!("{}: {error}", path.display()))
}

struct BuildTimings(Option<(Instant, Instant)>);

impl BuildTimings {
    fn new(enabled: bool) -> Self {
        Self(enabled.then(|| {
            let now = Instant::now();
            (now, now)
        }))
    }

    fn phase(&mut self, name: &str) {
        if let Some((_, previous)) = &mut self.0 {
            let now = Instant::now();
            eprintln!(
                "     Timing {name:<38} {:>8.2} ms",
                (now - *previous).as_secs_f64() * 1000.0
            );
            *previous = now;
        }
    }
}

impl Drop for BuildTimings {
    fn drop(&mut self) {
        if let Some((start, _)) = self.0 {
            eprintln!(
                "     Timing {:<38} {:>8.2} ms",
                "total",
                start.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
}

fn publish_output(
    artifact: &Path,
    output: PathBuf,
    package: Option<&crate::manifest::Package>,
) -> Result<Option<PathBuf>, String> {
    // Publish only after the entire build has succeeded.
    crate::platform::replace_file(artifact, &output)
        .map_err(|error| format!("{}: {error}", output.display()))?;
    if let Some(package) = package {
        eprintln!("       Built {} ({})", package.name, output.display());
    }
    Ok(Some(output))
}

fn clang_command(release: bool, pthread: bool, target: Option<&str>) -> Command {
    let mut clang = Command::new("clang");
    if let Some(target) = target {
        clang.arg(format!("--target={target}"));
        // Clang's outlined AArch64 atomics require compiler-rt helper symbols.
        // Keep generated binaries self-contained by using baseline instructions.
        if target.starts_with("aarch64-") {
            clang.arg("-mno-outline-atomics");
        }
    } else if cfg!(target_arch = "aarch64") {
        clang.arg("-mno-outline-atomics");
    }
    if pthread {
        clang.arg("-pthread");
    }
    clang
        .arg(optimization_flag(release))
        .arg("-Wno-override-module");
    clang
}

fn run_clang(clang: &mut Command) -> Result<(), String> {
    let status = clang
        .status()
        .map_err(|error| format!("could not run clang: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("clang failed ({status})"))
    }
}

fn native_object(
    cache: &mut IncrementalCache,
    ir_path: &Path,
    ir: &str,
    release: bool,
    pthread: bool,
    timings: &mut BuildTimings,
) -> Result<Option<PathBuf>, String> {
    let fingerprint = object_fingerprint(ir, release, pthread);
    timings.phase("LLVM object cache probe");
    let Some(fingerprint) = fingerprint else {
        return Ok(None);
    };
    let object = ir_path.with_extension("o");
    if let Some(bytes) = cache.read_object(fingerprint.as_bytes()) {
        fs::write(&object, bytes).map_err(|error| format!("writing LLVM object: {error}"))?;
        timings.phase("restore LLVM object");
    } else {
        let input = fs::File::open(ir_path).map_err(|error| format!("reading LLVM IR: {error}"))?;
        run_clang(
            clang_command(release, pthread, None)
                .args(["-x", "ir", "-c", "-"])
                .stdin(input)
                .arg("-o")
                .arg(&object),
        )?;
        if let Ok(bytes) = fs::read(&object) {
            cache.save_object(fingerprint.as_bytes(), bytes);
        }
        timings.phase("compile LLVM object");
    }
    Ok(Some(object))
}

#[cfg(target_os = "linux")]
fn object_fingerprint(ir: &str, release: bool, pthread: bool) -> Option<String> {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    // A custom driver configuration can change how inputs are compiled and linked.
    let path = env::var_os("PATH")?;
    if env::split_paths(&path).any(|dir| !dir.is_absolute())
        || crate::native_adapter::COMPILER_ENV
            .iter()
            .any(|name| env::var_os(name).is_some())
    {
        return None;
    }
    let (compiler, metadata) = env::split_paths(&path).find_map(|dir| {
        let compiler = dir.join("clang");
        let metadata = fs::metadata(&compiler).ok()?;
        (metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
            .then_some((compiler, metadata))
    })?;
    // The object recipe reads IR from stdin and differs from this probe only
    // in the output filename.
    let probe = clang_command(release, pthread, None)
        .args(["-###", "-x", "ir", "-c", "-", "-o", "program.o"])
        .output()
        .ok()?;
    let driver = std::str::from_utf8(&probe.stderr).ok()?;
    if !probe.status.success()
        || !crate::native_adapter::has_clang_version_banner(driver)
        || driver.contains("Configuration file:")
        || driver.contains("warning:")
        || driver.contains("error:")
    {
        return None;
    }
    let compiler = compiler.canonicalize().ok()?;
    let mut hash = Sha256::new();
    for part in [
        &b"akrilogos-native-object-v1"[..],
        compiler.as_os_str().as_encoded_bytes(),
        &metadata.dev().to_le_bytes(),
        &metadata.ino().to_le_bytes(),
        &metadata.len().to_le_bytes(),
        &metadata.mtime().to_le_bytes(),
        &metadata.mtime_nsec().to_le_bytes(),
        &metadata.ctime().to_le_bytes(),
        &metadata.ctime_nsec().to_le_bytes(),
        &probe.stderr,
        ir.as_bytes(),
    ] {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    Some(format!("{:x}", hash.finalize()))
}

#[cfg(not(target_os = "linux"))]
fn object_fingerprint(_ir: &str, _release: bool, _pthread: bool) -> Option<String> {
    None
}

fn precompiled_adapters(
    directory: &Path,
    adapters: &[(&str, &str)],
    release: bool,
    pthread: bool,
) -> Vec<Option<PathBuf>> {
    thread::scope(|scope| {
        let probes = adapters
            .iter()
            .map(|&(name, _)| {
                let &(_, _, _, key, object) =
                    NATIVE_ADAPTERS
                        .iter()
                        .find(|(source, optimized, threaded, _, _)| {
                            *source == name && *optimized == release && *threaded == pthread
                        })?;
                Some(scope.spawn(move || {
                    if fingerprint(directory, name, release, pthread, |_| {}) != Some(key) {
                        return None;
                    }
                    let path = directory.join(name).with_extension("o");
                    fs::write(&path, object).ok()?;
                    Some(path)
                }))
            })
            .collect::<Vec<_>>();
        probes
            .into_iter()
            .map(|probe| probe.and_then(|job| job.join().unwrap_or(None)))
            .collect()
    })
}

fn output_suffix(mode: CompileMode, target: Option<Target>) -> &'static str {
    match mode {
        CompileMode::Module => ".ll",
        CompileMode::Executable => executable_suffix(target),
    }
}

fn executable_suffix(target: Option<Target>) -> &'static str {
    match target {
        Some(target) if target.triple.contains("windows") => ".exe",
        Some(target) if target.wasm() => ".wasm",
        Some(_) => "",
        None => env::consts::EXE_SUFFIX,
    }
}

fn default_output(source: &Path, mode: CompileMode, target: Option<Target>) -> PathBuf {
    let extension = output_suffix(mode, target).trim_start_matches('.');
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
        counter = add_wrapping_u32(counter, 1u32);
        if less_u32(counter, 5u32) {
            continue;
        } else {
            break;
        }
    }
    var previous: u32 = 0u32;
    region 'write {
        let view: &'write mut u32 = borrow_mut['write](counter);
        previous = add_wrapping_u32(*view, replace['write](move(view)));
    }
    region 'read {
        return add_wrapping_u32(previous, read['read, u32](borrow['read](counter)));
    }
}

fn replace['r](view: &'r mut u32) -> u32 {
    *view = step(true, 38u32);
    return 0u32;
}

fn step(comptime recurse: bool, comptime value: u32) -> u32 {
    if recurse {
        return step(false, value);
    } else {
        return add_wrapping_u32(value, 4294967295u32);
    }
}

fn read['r, T: Copy](view: &'r T) -> T {
    return *view;
}
"#;

    #[test]
    fn recognizes_windows_targets_and_executable_suffix() {
        let windows = Target::parse("x86_64-pc-windows-gnu").unwrap();
        assert_eq!(
            Target::host().triple.starts_with("x86_64-pc-windows-"),
            cfg!(windows)
        );
        assert_eq!(
            output_suffix(CompileMode::Executable, Some(windows)),
            ".exe"
        );
        assert_eq!(
            default_output(
                Path::new("program.ak"),
                CompileMode::Executable,
                Some(windows)
            ),
            PathBuf::from("program.exe")
        );
    }

    #[test]
    fn bundled_objects_match_clang_and_reject_changed_sources() {
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let source = dir.0.join("hello.ak");
        fs::write(&source, include_str!("../examples/hello.ak")).unwrap();
        let project = akrilogos::Project::load(&source).unwrap();
        assert!(project.native_sources().next().is_none());
        fs::write(
            &source,
            "use std::collections::empty_array_list; fn main() -> unit { return unit; }",
        )
        .unwrap();
        let project = akrilogos::Project::load(&source).unwrap();
        let adapters = project.native_sources().collect::<Vec<_>>();
        for &(name, text) in &adapters {
            fs::write(dir.0.join(name), text).unwrap();
        }
        let ir = dir.0.join("program.ll");
        fs::write(&ir, project.compile(CompileMode::Executable).unwrap()).unwrap();
        let adapter = dir.0.join(adapters[0].0);
        for release in [false, true] {
            let mut mixed = adapters.clone();
            mixed.push(("missing-adapter.c", ""));
            let objects = precompiled_adapters(&dir.0, &mixed, release, false);
            assert!(objects[1].is_none());
            let Some(object) = &objects[0] else {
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
                link("bundled", "none", object),
                link("compiled", "c", &adapter)
            );
        }
        fs::write(adapter, "int changed;").unwrap();
        for release in [false, true] {
            assert!(precompiled_adapters(&dir.0, &adapters, release, false)[0].is_none());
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
            let executable = default_output(&source, CompileMode::Executable, None);
            assert_eq!(Command::new(executable).status().unwrap().code(), Some(42));
        }
    }

    #[test]
    fn runs_short_circuit_and_match_in_native_builds() {
        if let Err(error) = Command::new("clang").arg("--version").output() {
            assert_eq!(error.kind(), ErrorKind::NotFound);
            return;
        }
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let source = dir.0.join("branches.ak");
        fs::write(
            &source,
            r#"enum Tag { First, Second, Other(u32), }

fn mark['r](count: &'r mut u32) -> bool {
    *count = add_wrapping_u32(*count, 1u32);
    return true;
}

fn score(tag: Tag) -> u32 {
    match tag {
        .First { return 20u32; }
        .Second { return 20u32; }
        .Other(value) { return value; }
    }
}

fn main() -> u32 {
    var count = 0u32;
    region 'r {
        let a = false and mark['r](borrow_mut['r](count));
        let b = true or mark['r](borrow_mut['r](count));
        let c = !a and (b and mark['r](borrow_mut['r](count)));
        let d = true or false and mark['r](borrow_mut['r](count));
        let one = if c and d { if b { score(Tag::First) } else { 0u32 } } else { 0u32 };
        let two = if a { 0u32 } else if b { score(Tag::Second) } else { 0u32 };
        return add_wrapping_u32(add_wrapping_u32(one, two), add_wrapping_u32(count, score(Tag::Other(1u32))));
    }
}
"#,
        )
        .unwrap();
        let executable = default_output(&source, CompileMode::Executable, None);
        for options in [vec![], vec!["--release".into()]] {
            let mut args = vec![source.to_str().unwrap().into()];
            args.extend(options);
            assert_eq!(run(&args), Ok(0));
            assert_eq!(Command::new(&executable).status().unwrap().code(), Some(42));
        }
    }

    #[test]
    #[cfg(all(
        any(
            all(
                target_os = "linux",
                any(target_arch = "x86_64", target_arch = "aarch64")
            ),
            all(
                target_os = "macos",
                any(target_arch = "x86_64", target_arch = "aarch64")
            )
        ),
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
use bindings::ak_std_http_client_custom;
fn main() -> u32 effects(foreign) {
    let byte: u8 = 42u8;
    region 'read {
        unsafe { ak_std_http_client_custom() };
        return unsafe { test_bridge_check['read](4294967297u64, 4294967298usize, borrow['read](byte)) };
    }
}
"#,
        )
        .unwrap();
        fs::write(
            dir.0.join("bindings.ak"),
            r#"pub extern "c" fn test_bridge_check['r](wide: u64, length: usize, byte: &'r u8) -> u32 effects(foreign);
pub extern "c" fn ak_std_http_client_custom() -> unit effects(foreign);
"#,
        )
        .unwrap();
        fs::write(
            &bridge,
            r#"#include <stddef.h>
#include <stdint.h>
static int finished;
void ak_std_http_client_custom(void) { finished = 1; }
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
        let executable = default_output(Path::new(&root), CompileMode::Executable, None);
        assert_eq!(Command::new(executable).status().unwrap().code(), Some(42));

        let mut overwrite = args;
        overwrite.extend(["-o".into(), bridge.to_str().unwrap().into()]);
        assert!(run(&overwrite).unwrap_err().contains("source file"));
    }

    #[test]
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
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
        printed = println_to['r](borrow['r](output), *borrowed);
        reported = println_error['r](borrow['r](error), *borrowed);
    }
    release_stdout(move(output));
    release_stderr(move(error));
    if printed {} else { return 1u32; }
    if reported {} else { return 4u32; }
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
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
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
        let manifest = bootstrap.join("Ak.toml");
        let executable = dir.0.join("lexer");
        assert_eq!(
            run(&[
                "-o".into(),
                executable.to_str().unwrap().into(),
                "--no-incremental".into(),
                "--manifest-path".into(),
                manifest.to_str().unwrap().into(),
            ]),
            Ok(0)
        );

        let input = dir.0.join("source.ak");
        let keywords = "pub extern unsafe fn enum mod use crate from effects comptime own mut unit let var if match else loop while break continue return region move borrow borrow_mut yield true false";
        let lifetime_keywords = keywords
            .split_whitespace()
            .map(|word| format!("'{word} "))
            .collect::<String>();
        let lexical_edges = concat!(
            "1..16 0x1..0b10 1u32..4u32 0u8 1u16 2u32 3u64 4usize 00u8 0 55 0xFF 0b1010_0101 0o755 1_000 0b102 0x_ 12u32x 12_U32 1U8 256u8 ",
            "0b1010_0101u8 0o755u16 0xDeAd_BeEfu32 9_999usize 0_0u8 0b102u8 0o9u8 ",
            "0xu8 0x_ffu8 0xff_u8 10__00u32 12_u32 -0xffu8 0Xffu8 1_0.5f32 ",
            "0f32 -0.0f64 1.25f64 -0.03e+2f32 12e-3f64 1E5f32 1.f64 1e-f32 -5u32 3f32x ",
            "a-b -v.x 2*vec / 3 m@n == != < <= > >= a!=b v--1.5e-2f32 // + - @\n",
            "3usizeusize _ _r Upper9 copy 'copy borrow_mu borrow_mutated 'borrow_other 'ok '0 ",
            "( ) { } [ ] : ; , . .Byte = & * ! and or -> - > :: ::: \"c\" \"C\" / + \0 \x0b \x0c é 零 🦀\u{feff}",
        );
        let across_buffer_growth = format!("//{}\nnext 42u32", "🦀".repeat(3_000));
        let repeated_errors = "零!+\r\n?\r".repeat(128);
        let modules: Vec<_> = fs::read_dir(bootstrap.join("src"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "ak"))
            .map(|path| fs::read_to_string(path).unwrap())
            .collect();
        let cases = [
            "",
            " \r\n\t",
            keywords,
            &lifetime_keywords,
            lexical_edges,
            r#""" "你好，世界！🦀" "// \" \\ \0 \t \r \n" "bad\🦀" "#,
            "\"unterminated\\\nnext \"raw\r\nnext",
            "\\\\你好 // raw  \r\n \t\\\\\"\\n\"\r\\\\\n;\n\\\\EOF",
            "\\\\first\n\n\\\\second\n// comment\n\\\\third\n\\",
            "//零\r//\r\n// end🦀",
            "\"c",
            "'",
            "1usize",
            &across_buffer_growth,
            include_str!("../examples/zlib/main.ak"),
            include_str!("../benchmarks/kernels.ak"),
            &repeated_errors,
        ];
        for source in cases.into_iter().chain(modules.iter().map(String::as_str)) {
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
                    TokenKind::Range => 12,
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

            let mut messages = String::new();
            for diagnostic in diagnostics.items {
                let prefix = &source[..diagnostic.span.start];
                let line = 1 + prefix.replace("\r\n", "\n").matches(['\r', '\n']).count();
                let column = 1 + prefix.rsplit(['\r', '\n']).next().unwrap().len();
                messages.push_str(&format!("<stdin>:{line}:{column}: {diagnostic}\n"));
            }
            assert_eq!(
                String::from_utf8(output.stderr).unwrap(),
                messages,
                "{source}"
            );
        }

        for bytes in [b"// bad \xff".as_slice(), b"\x80", b"\"abc\xf0\x9f"] {
            fs::write(&input, bytes).unwrap();
            let invalid = Command::new(&executable)
                .stdin(fs::File::open(&input).unwrap())
                .output()
                .unwrap();
            let offset = std::str::from_utf8(bytes).unwrap_err().valid_up_to();
            assert_eq!(invalid.status.code(), Some(5));
            assert!(invalid.stdout.is_empty());
            assert_eq!(
                String::from_utf8(invalid.stderr).unwrap(),
                format!("<stdin>: invalid UTF-8 at byte {offset}\n")
            );
        }
    }

    #[test]
    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    fn bootstrap_frontend_storage() {
        if let Err(error) = Command::new("clang").arg("--version").output() {
            assert_eq!(error.kind(), ErrorKind::NotFound);
            return;
        }
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("bootstrap/src/tests.ak");
        let executable = dir.0.join("storage");
        assert_eq!(
            run(&[
                "--no-incremental".into(),
                "-o".into(),
                executable.to_str().unwrap().into(),
                tests.to_str().unwrap().into(),
            ]),
            Ok(0)
        );
        fs::write(
            dir.0.join("case.ak"),
            "fn f() -> u32 { return 7; }\r\n// 零\r",
        )
        .unwrap();
        let output = Command::new(executable)
            .current_dir(&dir.0)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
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
            "mod child; use child::Status; use child::make; fn take(result: Status) -> u32 { match result { .Empty { return 1u32; } .Value(value) { return 0u32; } } } fn main() -> u32 { return take(make()); }",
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
    fn resolves_struct_signatures_and_fields_across_modules() {
        let dir = BuildDir::new(&env::temp_dir()).unwrap();
        let root = dir.0.join("main.ak");
        fs::write(
            dir.0.join("child.ak"),
            "pub struct Point { x: u32, y: u32 } enum Private { Hidden } pub fn make() -> Point { return Point { x: 11, y: 31 }; }",
        )
        .unwrap();
        fs::write(
            &root,
            "mod child; use child::Point; use child::make; fn read(value: Point) -> u32 { return value.x; } fn main() -> u32 { let points: Point[2] = [make(), Point { x: 7, y: 8 }]; return read(points[0]); }",
        )
        .unwrap();
        let project = akrilogos::Project::load(&root).unwrap();
        assert!(project.check().is_empty(), "{:?}", project.check().items);
        let ir = project.compile(CompileMode::Executable).unwrap();
        assert!(ir.contains("%ak.struct."));
        assert!(ir.contains("[2 x %ak.struct."));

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
            let executable = default_output(&root, CompileMode::Executable, None);
            assert_eq!(Command::new(executable).status().unwrap().code(), Some(42));
        }

        fs::write(&root, "mod math; pub fn helper() -> u32 { return 21u32; }").unwrap();
        let project = akrilogos::Project::load(&root).unwrap();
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
            let project = akrilogos::Project::load(&root).unwrap();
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
        let math_source = "pub fn perform(value: u32) -> unit effects(io) { return unit; } pub fn forward['r](value: &'r u8) -> &'r u8 from(value) { return value; } pub extern \"c\" fn native_status() -> u32 effects(foreign);";
        let caller_source = "// 模块\nuse crate::math::perform; use crate::math::forward; fn run() -> unit { return perform(true); } fn invalid['r](left: &'r u8, right: &'r u8) -> &'r u8 from(left) { return forward['r](right); } fn incomplete() -> unit {} use crate::math::native_status; fn status() -> u32 effects(foreign) { return native_status(); }";
        fs::write(
            &root,
            "mod math; mod caller; fn main() -> unit { return unit; }",
        )
        .unwrap();
        fs::write(&math, math_source).unwrap();
        fs::write(&caller, caller_source).unwrap();

        let report = || {
            let project = akrilogos::Project::load(&root).unwrap();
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
        assert_eq!(items.len(), 5);
        for (code, primary) in [
            ("E001", "perform(true)"),
            ("T001", "true"),
            ("B001", "forward['r](right)"),
            ("T003", "}"),
            ("C003", "native_status()"),
        ] {
            let item = items.iter().find(|item| item["rule_id"] == code).unwrap();
            assert_eq!(item["primary"]["path"], "caller.ak");
            let start = item["primary"]["start"].as_u64().unwrap() as usize;
            let end = item["primary"]["end"].as_u64().unwrap() as usize;
            assert_eq!(&caller_source[start..end], primary);
        }
        let foreign_call = items.iter().find(|item| item["rule_id"] == "C003").unwrap();
        assert_eq!(foreign_call["related"][0]["path"], "math.ak");
        fs::write(math, format!("{math_source}\n")).unwrap();
        let after = report();
        assert_eq!(before["diagnostics"], after["diagnostics"]);
        assert_ne!(before["source_digest"], after["source_digest"]);
    }
}
