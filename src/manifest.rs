use akrilogos::ExternalPackage;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

const MANIFEST: &str = "Ak.toml";
const LOCK: &str = "Ak.lock";
static NEXT_LOCK_TEMP: AtomicU64 = AtomicU64::new(0);

pub(super) struct Package {
    pub name: String,
    pub manifest: PathBuf,
    pub dependencies: Vec<ExternalPackage>,
}

#[derive(Deserialize)]
struct Manifest {
    package: PackageMetadata,
    #[serde(default)]
    dependencies: BTreeMap<String, DependencySpec>,
}

#[derive(Deserialize)]
struct PackageMetadata {
    name: String,
}

#[derive(Deserialize)]
struct DependencySpec {
    path: Option<String>,
    git: Option<String>,
    rev: Option<String>,
}

#[derive(Deserialize)]
struct LockFile {
    version: u32,
    #[serde(default)]
    package: Vec<LockPackage>,
}

#[derive(Deserialize)]
struct LockPackage {
    name: String,
    #[serde(default)]
    via: String,
    git: Option<String>,
    rev: Option<String>,
    hash: Option<String>,
}

struct Node {
    name: String,
    via: String,
    path: Option<String>,
    git: Option<String>,
    rev: Option<String>,
    hash: Option<String>,
    lib: PathBuf,
    dependencies: Vec<Node>,
}

impl Package {
    pub fn load(path: Option<PathBuf>) -> Result<Self, String> {
        let path = match path {
            Some(path) => std::path::absolute(&path).map_err(|error| path_error(&path, error))?,
            None => discover()?,
        };
        let contents = fs::read_to_string(&path).map_err(|error| path_error(&path, error))?;
        let manifest: Manifest =
            toml::from_str(&contents).map_err(|error| path_error(&path, error))?;
        validate_name(&manifest.package.name).map_err(|error| path_error(&path, error))?;
        let dependencies = resolve_dependencies(&path, &manifest.dependencies)?;
        Ok(Self {
            name: manifest.package.name,
            manifest: path,
            dependencies,
        })
    }

    pub fn root(&self) -> &Path {
        self.manifest
            .parent()
            .expect("manifest has a parent directory")
    }
}

fn discover() -> Result<PathBuf, String> {
    let cwd = env::current_dir().map_err(|error| error.to_string())?;
    for directory in cwd.ancestors() {
        let candidate = directory.join(MANIFEST);
        match candidate.symlink_metadata() {
            Ok(_) => return Ok(candidate),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(path_error(&candidate, error)),
        }
    }
    Err(format!(
        "could not find {MANIFEST} in {} or any parent directory",
        cwd.display()
    ))
}

pub(super) fn create(path: &Path) -> Result<(), String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    validate_name(name)?;
    fs::create_dir(path).map_err(|error| path_error(path, error))?;
    let source_dir = path.join("src");
    fs::create_dir(&source_dir).map_err(|error| path_error(&source_dir, error))?;
    write_new(
        &source_dir.join("main.ak"),
        include_str!("../examples/hello.ak"),
    )?;
    write_new(&path.join(".gitignore"), "/target/\n")?;
    write_new(
        &path.join(MANIFEST),
        &format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n"),
    )?;
    eprintln!("     Created package {name} in {}", path.display());
    Ok(())
}

fn validate_name(name: &str) -> Result<(), String> {
    if !name
        .as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
    {
        return Err(format!(
            "invalid package name {name:?}; start with an ASCII letter or digit and use only ASCII letters, digits, hyphens, or underscores"
        ));
    }
    Ok(())
}

fn validate_dependency_name(name: &str) -> Result<(), String> {
    let mut bytes = name.bytes();
    let ident = bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
    if !ident || name == "std" || name == "crate" {
        return Err(format!(
            "invalid dependency name {name:?}; use an identifier other than `std` or `crate`"
        ));
    }
    Ok(())
}

fn resolve_dependencies(
    manifest_path: &Path,
    dependencies: &BTreeMap<String, DependencySpec>,
) -> Result<Vec<ExternalPackage>, String> {
    let root = manifest_path
        .parent()
        .ok_or_else(|| format!("{} has no parent directory", manifest_path.display()))?;
    let lock_path = root.join(LOCK);
    if dependencies.is_empty() {
        if lock_path.symlink_metadata().is_ok() {
            fs::remove_file(&lock_path).map_err(|error| path_error(&lock_path, error))?;
        }
        return Ok(Vec::new());
    }
    let mut stack = vec![manifest_path
        .canonicalize()
        .map_err(|error| path_error(manifest_path, error))?];
    let mut nodes = Vec::new();
    resolve_map(
        root,
        dependencies,
        "",
        &mut stack,
        &root.join("target").join("git"),
        &mut nodes,
    )?;
    let saved = read_lock(&lock_path)?;
    check_hashes(&nodes, &saved)?;
    write_lock(&lock_path, &render_lock(&nodes))?;
    Ok(to_packages(&nodes))
}

fn resolve_map(
    importer: &Path,
    dependencies: &BTreeMap<String, DependencySpec>,
    via: &str,
    stack: &mut Vec<PathBuf>,
    git_cache: &Path,
    nodes: &mut Vec<Node>,
) -> Result<(), String> {
    for (name, spec) in dependencies {
        nodes.push(resolve_one(importer, name, spec, via, stack, git_cache)?);
    }
    Ok(())
}

fn resolve_one(
    importer: &Path,
    name: &str,
    spec: &DependencySpec,
    via: &str,
    stack: &mut Vec<PathBuf>,
    git_cache: &Path,
) -> Result<Node, String> {
    validate_dependency_name(name)?;
    let (package_root, path, git, rev) = match (
        spec.path.as_deref(),
        spec.git.as_deref(),
        spec.rev.as_deref(),
    ) {
        (Some(path), None, None) => {
            if path.is_empty() {
                return Err(format!("dependency `{name}` has an empty path"));
            }
            (importer.join(path), Some(path.to_owned()), None, None)
        }
        (None, Some(url), Some(rev)) => {
            if url.is_empty() || url.bytes().any(|byte| byte.is_ascii_whitespace()) {
                return Err(format!("dependency `{name}` has an invalid git url"));
            }
            let rev = normalize_rev(name, rev)?;
            let dest = git_cache
                .join(hex(&Sha256::digest(url.as_bytes())))
                .join(&rev);
            // shortcut: full clone per url and commit, share an object cache when checkouts get large.
            fetch_git(url, &rev, &dest)?;
            let hash = content_hash(&dest)?;
            (dest, None, Some(url.to_owned()), Some((rev, hash)))
        }
        _ => {
            return Err(format!(
                "dependency `{name}` must set `path` or both `git` and `rev`"
            ));
        }
    };
    let manifest = package_root.join(MANIFEST);
    let canonical = manifest
        .canonicalize()
        .map_err(|error| format!("dependency `{name}`: {}", path_error(&manifest, error)))?;
    if stack.iter().any(|frame| frame == &canonical) {
        return Err(format!("dependency cycle involving `{name}`"));
    }
    let parsed: Manifest = toml::from_str(
        &fs::read_to_string(&canonical).map_err(|error| path_error(&canonical, error))?,
    )
    .map_err(|error| path_error(&canonical, error))?;
    let lib = canonical.parent().unwrap().join("src").join("lib.ak");
    if !lib.is_file() {
        return Err(format!("dependency `{name}` has no {}", lib.display()));
    }
    let lib = lib
        .canonicalize()
        .map_err(|error| path_error(&lib, error))?;
    stack.push(canonical.clone());
    let mut dependencies = Vec::new();
    let child_via = if via.is_empty() {
        name.to_owned()
    } else {
        format!("{via}/{name}")
    };
    resolve_map(
        canonical.parent().unwrap(),
        &parsed.dependencies,
        &child_via,
        stack,
        git_cache,
        &mut dependencies,
    )?;
    stack.pop();
    let (rev, hash) = match rev {
        Some((rev, hash)) => (Some(rev), Some(hash)),
        None => (None, None),
    };
    Ok(Node {
        name: name.to_owned(),
        via: via.to_owned(),
        path,
        git,
        rev,
        hash,
        lib,
        dependencies,
    })
}

fn normalize_rev(name: &str, rev: &str) -> Result<String, String> {
    if rev.len() == 40 && rev.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(rev.to_ascii_lowercase())
    } else {
        Err(format!(
            "dependency `{name}` rev must be a 40-digit commit hash"
        ))
    }
}

fn fetch_git(url: &str, rev: &str, dest: &Path) -> Result<(), String> {
    if !dest.join(".git").is_dir() {
        if dest.symlink_metadata().is_ok() {
            fs::remove_dir_all(dest).map_err(|error| path_error(dest, error))?;
        }
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|error| path_error(parent, error))?;
        }
        git(None, &["clone", url, &dest.display().to_string()])?;
    }
    if dest.join(MANIFEST).is_file()
        && git(Some(dest), &["rev-parse", "HEAD"]).ok().as_deref() == Some(rev)
        && git(
            Some(dest),
            &[
                "status",
                "--porcelain",
                "--untracked-files=all",
                "--ignored",
            ],
        )?
        .is_empty()
    {
        return Ok(());
    }
    // A full clone already has commits on the default branch. Fetch the commit
    // when it is not among those objects.
    if git(Some(dest), &["checkout", "--detach", "--force", rev]).is_err() {
        git(Some(dest), &["fetch", "origin", rev])?;
        git(Some(dest), &["checkout", "--detach", "--force", rev])?;
    }
    let head = git(Some(dest), &["rev-parse", "HEAD"])?;
    if head != rev {
        return Err(format!(
            "git checkout of {rev} left HEAD at {head} in {}",
            dest.display()
        ));
    }
    git(Some(dest), &["clean", "--force", "-d", "-x"])?;
    Ok(())
}

fn git(cwd: Option<&Path>, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new("git");
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    let output = command
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|error| format!("git {}: {error}", args.join(" ")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git {} failed: {stderr}", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn content_hash(root: &Path) -> Result<String, String> {
    let mut files = Vec::new();
    collect_files(root, root, &mut files)?;
    files.sort();
    let mut hasher = Sha256::new();
    for (path, bytes) in &files {
        hasher.update((path.len() as u64).to_le_bytes());
        hasher.update(path.as_bytes());
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    }
    Ok(format!("sha256:{}", hex(&hasher.finalize())))
}

fn collect_files(
    root: &Path,
    dir: &Path,
    files: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), String> {
    let mut entries = fs::read_dir(dir)
        .map_err(|error| path_error(dir, error))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| path_error(dir, error))?;
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        if dir == root && (name == ".git" || name == "target") {
            continue;
        }
        let metadata = fs::symlink_metadata(&path).map_err(|error| path_error(&path, error))?;
        if metadata.file_type().is_symlink() {
            // shortcut: reject symlinks, hash the link text when a package needs one.
            return Err(format!(
                "{}: symlink in a package has no content hash",
                path.display()
            ));
        }
        if metadata.is_dir() {
            collect_files(root, &path, files)?;
        } else if metadata.is_file() {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            let mut rendered = String::new();
            for (index, component) in relative.components().enumerate() {
                if index > 0 {
                    rendered.push('/');
                }
                rendered.push_str(
                    component
                        .as_os_str()
                        .to_str()
                        .ok_or_else(|| format!("{}: path is not UTF-8", path.display()))?,
                );
            }
            let bytes = fs::read(&path).map_err(|error| path_error(&path, error))?;
            files.push((rendered, bytes));
        }
    }
    Ok(())
}

fn read_lock(path: &Path) -> Result<Vec<LockPackage>, String> {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(path_error(path, error)),
    };
    let lock: LockFile = toml::from_str(&contents).map_err(|error| path_error(path, error))?;
    if lock.version != 1 {
        return Err(format!(
            "{}: unsupported lock version {}",
            path.display(),
            lock.version
        ));
    }
    Ok(lock.package)
}

fn check_hashes(nodes: &[Node], saved: &[LockPackage]) -> Result<(), String> {
    for node in nodes {
        if let (Some(git), Some(rev), Some(hash)) = (&node.git, &node.rev, &node.hash) {
            if let Some(old) = saved.iter().find(|entry| {
                entry.name == node.name
                    && entry.via == node.via
                    && entry.git.as_ref() == Some(git)
                    && entry.rev.as_ref() == Some(rev)
            }) {
                match &old.hash {
                    Some(recorded) if recorded == hash => {}
                    Some(recorded) => {
                        return Err(format!(
                            "dependency `{}` commit {rev} hashes to {hash}, but {LOCK} records {recorded}",
                            node.name
                        ));
                    }
                    None => {
                        return Err(format!(
                            "{LOCK} entry `{}` is missing a content hash",
                            node.name
                        ));
                    }
                }
            }
        }
        check_hashes(&node.dependencies, saved)?;
    }
    Ok(())
}

fn render_lock(nodes: &[Node]) -> String {
    let mut out = String::from("version = 1\n");
    render_nodes(&mut out, nodes);
    out
}

fn render_nodes(out: &mut String, nodes: &[Node]) {
    for node in nodes {
        out.push_str("\n[[package]]\n");
        out.push_str(&format!("name = {}\n", toml_string(&node.name)));
        if !node.via.is_empty() {
            out.push_str(&format!("via = {}\n", toml_string(&node.via)));
        }
        if let Some(path) = &node.path {
            out.push_str(&format!("path = {}\n", toml_string(path)));
        }
        if let Some(git) = &node.git {
            out.push_str(&format!("git = {}\n", toml_string(git)));
        }
        if let Some(rev) = &node.rev {
            out.push_str(&format!("rev = {}\n", toml_string(rev)));
        }
        if let Some(hash) = &node.hash {
            out.push_str(&format!("hash = {}\n", toml_string(hash)));
        }
        render_nodes(out, &node.dependencies);
    }
}

fn write_lock(path: &Path, contents: &str) -> Result<(), String> {
    if fs::read_to_string(path).ok().as_deref() == Some(contents) {
        return Ok(());
    }
    let temporary = loop {
        let sequence = NEXT_LOCK_TEMP.fetch_add(1, Ordering::Relaxed);
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(LOCK);
        let candidate = path.with_file_name(format!(
            ".{file_name}.{}.{}.tmp",
            std::process::id(),
            sequence
        ));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut file) => {
                if let Err(error) = file.write_all(contents.as_bytes()) {
                    let _ = fs::remove_file(&candidate);
                    return Err(path_error(&candidate, error));
                }
                break candidate;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(path_error(&candidate, error)),
        }
    };
    if let Err(error) = crate::platform::replace_file(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(path_error(path, error));
    }
    Ok(())
}

fn to_packages(nodes: &[Node]) -> Vec<ExternalPackage> {
    nodes
        .iter()
        .map(|node| ExternalPackage {
            name: node.name.clone(),
            root: node.lib.clone(),
            dependencies: to_packages(&node.dependencies),
        })
        .collect()
}

fn toml_string(value: &str) -> String {
    let mut out = String::from("\"");
    for character in value.chars() {
        match character {
            '\\' | '"' => {
                out.push('\\');
                out.push(character);
            }
            '\n' => out.push_str("\\n"),
            _ => out.push(character),
        }
    }
    out.push('"');
    out
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0xf) as usize] as char);
    }
    out
}

fn write_new(path: &Path, contents: &str) -> Result<(), String> {
    fs::File::create_new(path)
        .and_then(|mut file| file.write_all(contents.as_bytes()))
        .map_err(|error| path_error(path, error))
}

fn path_error(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}
