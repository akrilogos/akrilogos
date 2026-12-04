// Shared by the Cargo build script and the native build command.
use std::{env, path::Path, process::Command};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fingerprint(pub(crate) u64);

pub(crate) fn optimization_flag(release: bool) -> &'static str {
    if release {
        "-O2"
    } else {
        "-O0"
    }
}

pub(crate) const COMPILER_ENV: &[&str] = &["CPATH", "C_INCLUDE_PATH", "CCC_OVERRIDE_OPTIONS"];

#[cfg(target_os = "linux")]
pub(crate) fn has_clang_version_banner(output: &str) -> bool {
    // Distribution builds can prepend their vendor name on the first line.
    output.lines().next().is_some_and(|banner| {
        banner.starts_with("clang version ") || banner.contains(" clang version ")
    })
}

pub(crate) fn adapter_clang(directory: &Path, release: bool, pthread: bool) -> Command {
    let mut clang = Command::new("clang");
    clang.current_dir(directory);
    if pthread {
        clang.arg("-pthread");
    }
    clang.args([
        optimization_flag(release),
        "-Wno-override-module",
        "-x",
        "c",
    ]);
    clang
}

#[cfg(target_os = "linux")]
pub(crate) fn fingerprint(
    directory: &Path,
    source: &str,
    release: bool,
    pthread: bool,
    mut dependency: impl FnMut(&Path),
) -> Option<Fingerprint> {
    use std::{
        fs,
        hash::{DefaultHasher, Hash, Hasher},
        os::unix::fs::PermissionsExt,
    };

    // Probes run beside the generated source to give it the same relative name.
    // Relative search paths and driver overrides belong to the regular build.
    let search_path = env::var_os("PATH")?;
    if env::split_paths(&search_path).any(|path| !path.is_absolute())
        || COMPILER_ENV.iter().any(|name| env::var_os(name).is_some())
    {
        return None;
    }
    let (compiler, metadata) = env::split_paths(&search_path).find_map(|path| {
        let compiler = path.join("clang");
        let metadata = fs::metadata(&compiler).ok()?;
        (metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
            .then_some((compiler, metadata))
    })?;
    dependency(&compiler);

    let probe = adapter_clang(directory, release, pthread)
        .args([
            "-v",
            "-H",
            "-E",
            "-fdebug-compilation-dir=.",
            "-fcoverage-compilation-dir=.",
            source,
        ])
        .output()
        .ok()?;
    let driver = std::str::from_utf8(&probe.stderr).ok()?;
    if !probe.status.success()
        || !has_clang_version_banner(driver)
        || driver.contains("Configuration file:")
        || driver.contains("warning:")
    {
        return None;
    }
    for line in driver.lines().filter(|line| line.starts_with('.')) {
        if let Some(header) = line.trim_start_matches('.').strip_prefix(' ') {
            let header = Path::new(header);
            if header.is_absolute() {
                dependency(header);
            }
        }
    }

    // Keep objects local to the Clang installation and compare the driver
    // settings and the fully preprocessed translation unit on every build.
    let mut hasher = DefaultHasher::new();
    compiler.canonicalize().ok()?.hash(&mut hasher);
    metadata.len().hash(&mut hasher);
    metadata.modified().ok()?.hash(&mut hasher);
    probe.stderr.hash(&mut hasher);
    probe.stdout.hash(&mut hasher);
    Some(Fingerprint(hasher.finish()))
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn fingerprint(
    _directory: &Path,
    _source: &str,
    _release: bool,
    _pthread: bool,
    _dependency: impl FnMut(&Path),
) -> Option<Fingerprint> {
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::has_clang_version_banner;

    #[test]
    fn recognizes_clang_version_banners_with_vendor_prefixes() {
        assert!(has_clang_version_banner(
            "clang version 23.1.5\nTarget: x86_64-pc-linux-gnu"
        ));
        assert!(has_clang_version_banner(
            "Ubuntu clang version 18.1.3 (1ubuntu1)"
        ));
        assert!(!has_clang_version_banner(
            "gcc version 14.2\nclang version 18.1.3"
        ));
    }
}
