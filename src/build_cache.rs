use std::{
    collections::BTreeSet,
    env, fs,
    io::ErrorKind,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use akrilogos::{IncrementalCache, Project};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::native_adapter::has_clang_version_banner;

type Digest32 = [u8; 32];

pub(super) struct BuildCache {
    driver: Digest32,
    linker: PathBuf,
    started: SystemTime,
}

#[derive(Deserialize, Serialize)]
pub(super) struct Artifact {
    driver: Digest32,
    sources: Vec<SourceInput>,
    linker_inputs: Vec<(PathBuf, Option<FileState>)>,
    pub bytes: Vec<u8>,
    pub mode: u32,
}

#[derive(Deserialize, Serialize)]
struct SourceInput {
    path: PathBuf,
    canonical: PathBuf,
    digest: Digest32,
}

#[derive(Deserialize, PartialEq, Eq, Serialize)]
struct FileState {
    device: u64,
    inode: u64,
    size: u64,
    mode: u32,
    mtime: (i64, i64),
    ctime: (i64, i64),
}

impl BuildCache {
    pub fn key(release: bool) -> Option<Digest32> {
        let cwd = env::current_dir().ok()?;
        let status = fs::read_to_string("/proc/self/status").ok()?;
        let umask = status
            .lines()
            .find_map(|line| line.strip_prefix("Umask:"))?;
        let key = bincode::serialize(&(release, cwd, umask.trim())).ok()?;
        Some(Sha256::digest(key).into())
    }

    pub fn probe(mut clang: Command) -> Option<Self> {
        let started = SystemTime::now();
        let path = env::var_os("PATH")?;
        if env::split_paths(&path).any(|dir| !dir.is_absolute())
            || [
                "CCC_OVERRIDE_OPTIONS",
                "LIBRARY_PATH",
                "COMPILER_PATH",
                "GCC_EXEC_PREFIX",
                "LD_PRELOAD",
                "LD_AUDIT",
                "LD_LIBRARY_PATH",
                "LD_RUN_PATH",
            ]
            .iter()
            .any(|name| env::var_os(name).is_some())
        {
            return None;
        }
        let compiler = env::split_paths(&path).find_map(|dir| {
            let path = dir.join("clang");
            let metadata = fs::metadata(&path).ok()?;
            (metadata.is_file() && metadata.mode() & 0o111 != 0).then_some(path)
        })?;
        // A fixed input and output keep Clang's driver recipe independent of scratch filenames.
        let probe = clang
            .args(["-###", "/dev/null", "-o", "/dev/null"])
            .output()
            .ok()?;
        let recipe = std::str::from_utf8(&probe.stderr).ok()?;
        if !probe.status.success()
            || !has_clang_version_banner(recipe)
            || recipe.contains("Configuration file:")
            || recipe.contains("warning:")
            || recipe.contains("error:")
        {
            return None;
        }
        let command = recipe.lines().last()?.trim().strip_prefix('"')?;
        let linker = PathBuf::from(command.split_once('"')?.0);
        if !linker.is_absolute() {
            return None;
        }
        let files = [compiler, linker.clone()].map(|path| file_state(&path));
        let [Some(Some(compiler_state)), Some(Some(linker_state))] = files else {
            return None;
        };
        let driver = bincode::serialize(&(recipe, compiler_state, linker_state)).ok()?;
        Some(Self {
            driver: Sha256::digest(driver).into(),
            linker,
            started,
        })
    }

    pub fn matches(&self, artifact: &Artifact, output: &Path) -> bool {
        let output = output.canonicalize().ok();
        artifact.driver == self.driver
            && artifact.sources.iter().all(|source| {
                output.as_ref() != Some(&source.canonical)
                    && source.path.canonicalize().ok().as_ref() == Some(&source.canonical)
                    && fs::read(&source.path)
                        .is_ok_and(|bytes| Sha256::digest(bytes).as_slice() == source.digest)
            })
            && artifact
                .linker_inputs
                .iter()
                .all(|(path, state)| file_state(path).as_ref() == Some(state))
    }

    pub fn supports_linker_trace(&self) -> bool {
        Command::new(&self.linker)
            .arg("--version")
            .env("LC_ALL", "C")
            .output()
            .is_ok_and(|result| result.status.success() && result.stdout.starts_with(b"GNU ld "))
    }

    pub fn save(
        &self,
        cache: &mut IncrementalCache,
        key: &Digest32,
        project: &Project,
        executable: &Path,
        trace: &[u8],
        standalone: bool,
    ) -> Option<()> {
        let mut inputs = BTreeSet::new();
        let mut saw_object = false;
        let scratch = executable.parent()?;
        for line in std::str::from_utf8(trace).ok()?.lines() {
            let Some(attempt) = line.strip_prefix("attempt to open ") else {
                continue;
            };
            let (path, result) = attempt.rsplit_once(' ')?;
            if result != "succeeded" && result != "failed" {
                return None;
            }
            let path = std::path::absolute(path).ok()?;
            if path.starts_with(scratch) {
                saw_object |=
                    result == "succeeded" && path.extension().is_some_and(|ext| ext == "o");
            } else {
                inputs.insert((path, result == "succeeded"));
            }
        }
        // A freestanding link has no external startup objects or libraries.
        // Still require evidence that we recognized the linker's trace.
        if !(standalone && saw_object || inputs.iter().any(|(_, found)| *found)) {
            return None;
        }
        // The trace includes failed search candidates. If one appears before an
        // existing library on a later build, its selection can change.
        let started = self.started.duration_since(UNIX_EPOCH).ok()?;
        let started = (started.as_secs() as i64, i64::from(started.subsec_nanos()));
        let linker_inputs = inputs
            .into_iter()
            .map(|(path, found)| {
                let state = file_state(&path)?;
                if found != state.is_some() || state.as_ref().is_some_and(|s| s.ctime >= started) {
                    return None;
                }
                Some((path, state))
            })
            .collect::<Option<Vec<_>>>()?;
        let sources = project
            .source_inputs()
            .map(|(path, canonical, bytes)| {
                Some(SourceInput {
                    path: std::path::absolute(path).ok()?,
                    canonical: canonical.to_owned(),
                    digest: Sha256::digest(bytes).into(),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let artifact = Artifact {
            driver: self.driver,
            sources,
            linker_inputs,
            bytes: fs::read(executable).ok()?,
            mode: fs::metadata(executable).ok()?.permissions().mode() & 0o777,
        };
        cache.save_build(key, &artifact);
        Some(())
    }
}

fn file_state(path: &Path) -> Option<Option<FileState>> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Some(Some(FileState {
            device: metadata.dev(),
            inode: metadata.ino(),
            size: metadata.len(),
            mode: metadata.mode(),
            mtime: (metadata.mtime(), metadata.mtime_nsec()),
            ctime: (metadata.ctime(), metadata.ctime_nsec()),
        })),
        Err(error) if error.kind() == ErrorKind::NotFound => Some(None),
        _ => None,
    }
}
