use serde::Deserialize;
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

const MANIFEST: &str = "Ak.toml";

pub(super) struct Package {
    pub name: String,
    pub manifest: PathBuf,
}

#[derive(Deserialize)]
struct Manifest {
    package: PackageMetadata,
}

#[derive(Deserialize)]
struct PackageMetadata {
    name: String,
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
        Ok(Self {
            name: manifest.package.name,
            manifest: path,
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

fn write_new(path: &Path, contents: &str) -> Result<(), String> {
    fs::File::create_new(path)
        .and_then(|mut file| file.write_all(contents.as_bytes()))
        .map_err(|error| path_error(path, error))
}

fn path_error(path: &Path, error: impl std::fmt::Display) -> String {
    format!("{}: {error}", path.display())
}
