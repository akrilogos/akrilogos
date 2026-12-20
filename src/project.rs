use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::{
    ast::{
        finite_float_bits, integer_literal_bits, BinaryOp, ByteViewOp, EnumDecl, Expr, ExprKind,
        Function, Import, Program, SliceOp, StructDecl, TraitDecl, TraitImpl, Type,
    },
    checker::{check_functions, intrinsic, InferredTypes, Intrinsic, ScalarBits, ScalarOperator},
    codegen::{compile_functions, compile_functions_incremental},
    diagnostics::{Diagnostic, Diagnostics, Span},
    incremental::{digest, key, Interfaces, Key, Lookup},
    lexer::{integer_value, lex_file},
    parse_source, CheckOptions, CompileMode, IncrementalCache, Parser, Target, UsizeWidth,
};

pub(crate) enum ConstantError {
    Unknown,
    DivisionByZero(Span),
    Overflow(Span),
}

const MIN_CACHED_SOURCE_BYTES: usize = 4096;
const MAX_CACHED_PARSE_SOURCE_BYTES: usize = 256 * 1024;
const PROJECT_CHECK_SLOT: Key = [0; 32];
const MODULE_IR_SLOT: Key = [0; 32];
const EXECUTABLE_IR_SLOT: Key = [1; 32];
const PROJECT_INPUTS_SLOT: Key = [0; 32];

// Snapshot JSON uses `/`. Windows `Path::join` uses `\`, and `PathBuf`
// equality compares those bytes, so replay has to use one spelling.
fn slash_path(path: &Path) -> PathBuf {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => parts.push(".."),
            std::path::Component::Normal(part) => {
                parts.push(part.to_str().unwrap_or(""));
            }
            std::path::Component::Prefix(_) | std::path::Component::RootDir => {}
        }
    }
    PathBuf::from(parts.join("/"))
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CachedProjectInput {
    path: PathBuf,
    canonical: Option<PathBuf>,
    module_key: Key,
    source_key: Key,
}

/// A package named in a manifest, already resolved to its `src/lib.ak`.
#[derive(Clone, Debug)]
pub struct ExternalPackage {
    pub name: String,
    pub root: PathBuf,
    pub dependencies: Vec<ExternalPackage>,
}

/// A root source file and the modules declared by its sources.
pub struct Project {
    target: Target,
    files: Vec<SourceFile>,
    diagnostics: Diagnostics,
    standard_modules: BTreeMap<String, usize>,
    module_load_errors: BTreeMap<PathBuf, String>,
    packages: Vec<BTreeMap<String, usize>>,
    stdlib_package: Option<usize>,
    usize_bits: UsizeWidth,
}

struct SourceFile {
    path: PathBuf,
    canonical: Option<PathBuf>,
    source: String,
    program: Program,
    function_keys: Vec<Option<Key>>,
    module_key: Key,
    source_key: Option<Key>,
    parent: Option<usize>,
    package: usize,
    crate_root: usize,
    children: BTreeMap<String, ChildModule>,
}

struct ChildModule {
    file: usize,
    public: bool,
}

type ModuleReader<'a> =
    dyn FnMut(&Path, &dyn Fn(&Path) -> bool) -> Result<(PathBuf, String), String> + 'a;

fn read_disk_module(
    path: &Path,
    is_ancestor: &dyn Fn(&Path) -> bool,
) -> Result<(PathBuf, String), String> {
    let canonical = path.canonicalize().map_err(|error| error.to_string())?;
    if is_ancestor(&canonical) {
        return Err("module file refers to an ancestor source".into());
    }
    let source = fs::read_to_string(&canonical).map_err(|error| error.to_string())?;
    Ok((canonical, source))
}

impl Project {
    pub fn load(root: &Path) -> io::Result<Self> {
        Self::load_with_dependencies(root, &[], None)
    }

    pub fn load_incremental(root: &Path, cache: &mut IncrementalCache) -> io::Result<Self> {
        Self::load_with_dependencies(root, &[], Some(cache))
    }

    /// Reuse a successful standalone build after verifying its cached source set.
    #[doc(hidden)]
    pub fn cached_ir(
        root: &Path,
        output: &Path,
        mode: CompileMode,
        cache: &IncrementalCache,
    ) -> Option<String> {
        let snapshot = verified_cached_snapshot(root, Some(output), cache)?;
        let ir_slot = match mode {
            CompileMode::Module => MODULE_IR_SLOT,
            CompileMode::Executable => EXECUTABLE_IR_SLOT,
        };
        cache.read("project-ir", &ir_slot, &snapshot)
    }

    /// Reuse a successful standalone check after verifying its cached source set.
    #[doc(hidden)]
    pub fn cached_check(root: &Path, cache: &IncrementalCache) -> bool {
        verified_cached_snapshot(root, None, cache)
            .and_then(|snapshot| cache.read::<()>("project-check", &PROJECT_CHECK_SLOT, &snapshot))
            .is_some()
    }

    pub fn load_with_dependencies(
        root: &Path,
        dependencies: &[ExternalPackage],
        cache: Option<&mut IncrementalCache>,
    ) -> io::Result<Self> {
        Self::load_for_target(root, dependencies, cache, Target::host())
    }

    pub fn load_for_target(
        root: &Path,
        dependencies: &[ExternalPackage],
        mut cache: Option<&mut IncrementalCache>,
        target: Target,
    ) -> io::Result<Self> {
        let canonical = root.canonicalize()?;
        let source = fs::read_to_string(&canonical)?;
        let usize_bits = match target.pointer_bits() {
            16 => UsizeWidth::Bits16,
            32 => UsizeWidth::Bits32,
            64 => UsizeWidth::Bits64,
            _ => unreachable!("unsupported pointer width for target"),
        };
        let mut project = Self::new(usize_bits);
        project.target = target;
        project.load_root(root, canonical, source, &mut cache, &mut read_disk_module);
        project.load_external(
            0,
            dependencies,
            &mut BTreeMap::new(),
            &mut cache,
            &mut read_disk_module,
        );
        project.load_standard_modules(&mut cache, &mut read_disk_module);
        Ok(project)
    }

    /// Load a project from captured module inputs without reading the filesystem.
    #[doc(hidden)]
    pub fn load_snapshot(
        root: &Path,
        sources: BTreeMap<PathBuf, String>,
        load_errors: BTreeMap<PathBuf, String>,
        usize_bits: UsizeWidth,
        dependencies: &[ExternalPackage],
    ) -> Result<Self, String> {
        Self::load_snapshot_for_target(
            root,
            sources,
            load_errors,
            usize_bits,
            Target::host(),
            dependencies,
        )
    }

    /// Load captured project inputs using their recorded compilation target.
    #[doc(hidden)]
    pub fn load_snapshot_for_target(
        root: &Path,
        sources: BTreeMap<PathBuf, String>,
        load_errors: BTreeMap<PathBuf, String>,
        usize_bits: UsizeWidth,
        target: Target,
        dependencies: &[ExternalPackage],
    ) -> Result<Self, String> {
        let root = slash_path(root);
        let mut sources = sources
            .into_iter()
            .map(|(path, source)| (slash_path(&path), source))
            .collect::<BTreeMap<_, _>>();
        let mut load_errors = load_errors
            .into_iter()
            .map(|(path, error)| (slash_path(&path), error))
            .collect::<BTreeMap<_, _>>();
        let source = sources
            .remove(&root)
            .ok_or("snapshot is missing its root source")?;
        let mut project = Self::new(usize_bits);
        project.target = target;
        let mut missing_input = None;
        let mut read_module = |path: &Path, _is_ancestor: &dyn Fn(&Path) -> bool| {
            let path = slash_path(path);
            if let Some(source) = sources.remove(&path) {
                Ok((path, source))
            } else if let Some(error) = load_errors.remove(&path) {
                Err(error)
            } else {
                let error = format!(
                    "snapshot is missing an input for module `{}`",
                    path.display()
                );
                missing_input.get_or_insert_with(|| error.clone());
                Err(error)
            }
        };
        project.load_root(&root, root.clone(), source, &mut None, &mut read_module);
        project.load_external(
            0,
            dependencies,
            &mut BTreeMap::new(),
            &mut None,
            &mut read_module,
        );
        project.load_standard_modules(&mut None, &mut read_module);
        if let Some(error) = missing_input {
            return Err(error);
        }
        if !sources.is_empty() || !load_errors.is_empty() {
            return Err("snapshot contains inputs outside its module graph".into());
        }
        Ok(project)
    }

    fn new(usize_bits: UsizeWidth) -> Self {
        Self {
            target: Target::host(),
            files: Vec::new(),
            diagnostics: Diagnostics::default(),
            standard_modules: BTreeMap::new(),
            module_load_errors: BTreeMap::new(),
            packages: vec![BTreeMap::new()],
            stdlib_package: None,
            usize_bits,
        }
    }

    fn load_root(
        &mut self,
        root: &Path,
        identity: PathBuf,
        source: String,
        cache: &mut Option<&mut IncrementalCache>,
        read_module: &mut ModuleReader<'_>,
    ) {
        let directory = root.parent().unwrap_or(Path::new(""));
        self.load_file(
            root.to_owned(),
            Some(identity),
            source,
            (directory, None),
            None,
            cache,
            read_module,
        );
    }

    fn load_file(
        &mut self,
        path: PathBuf,
        canonical: Option<PathBuf>,
        source: String,
        (directory, parent): (&Path, Option<usize>),
        dependency_package: Option<usize>,
        cache: &mut Option<&mut IncrementalCache>,
        read_module: &mut ModuleReader<'_>,
    ) -> usize {
        let file = self.files.len();
        let inherited = parent.map(|parent| {
            (
                self.files[parent].package,
                self.files[parent].crate_root,
                self.files[parent].module_key,
            )
        });
        let (package, crate_root, module_key) =
            if let Some((package, crate_root, module_key)) = inherited {
                (
                    package,
                    crate_root,
                    digest([
                        module_key.as_slice(),
                        path.file_name().unwrap().as_encoded_bytes(),
                    ]),
                )
            } else if canonical.is_none() {
                (
                    self.stdlib_package(),
                    file,
                    digest([b"stdlib".as_slice(), path.as_os_str().as_encoded_bytes()]),
                )
            } else if let Some(package) = dependency_package {
                (
                    package,
                    file,
                    digest([
                        b"dependency".as_slice(),
                        &package.to_le_bytes(),
                        path.as_os_str().as_encoded_bytes(),
                    ]),
                )
            } else {
                (0, file, digest([b"root"]))
            };
        let mut diagnostics = Diagnostics::default();
        let source_key = cache.as_ref().map(|_| digest([source.as_bytes()]));
        let (program, function_keys) = if let Some(cache) = cache {
            let parse_key = source_key
                .filter(|_| {
                    (MIN_CACHED_SOURCE_BYTES..=MAX_CACHED_PARSE_SOURCE_BYTES)
                        .contains(&source.len())
                })
                .map(|source_key| key((file, source_key)));
            if let Some(parsed) = parse_key.and_then(|key| cache.read("parse", &module_key, &key)) {
                parsed
            } else {
                cache.parsed();
                let tokens = lex_file(&source, file, &mut diagnostics);
                let mut keys = Vec::new();
                let program = Parser::new(tokens, &mut diagnostics)
                    .parse_program_with_keys(Some((&source, &mut keys)));
                if let Some(key) = parse_key.filter(|_| diagnostics.is_empty()) {
                    cache.store("parse", &module_key, &key, (&program, &keys));
                }
                (program, keys)
            }
        } else {
            (parse_source(&source, file, &mut diagnostics), Vec::new())
        };
        let parsed = diagnostics.is_empty();
        self.diagnostics.items.extend(diagnostics.items);
        self.files.push(SourceFile {
            path,
            canonical,
            source,
            program,
            function_keys,
            module_key,
            source_key,
            parent,
            package,
            crate_root,
            children: BTreeMap::new(),
        });

        if parsed {
            self.load_children(file, directory, cache, read_module);
        }
        file
    }

    fn load_children(
        &mut self,
        file: usize,
        directory: &Path,
        cache: &mut Option<&mut IncrementalCache>,
        read_module: &mut ModuleReader<'_>,
    ) {
        let mut declared = BTreeSet::new();
        for module in self.files[file].program.modules.clone() {
            if !declared.insert(module.name.clone()) {
                self.diagnostics.push(Diagnostic::error(
                    module.span,
                    "N001",
                    format!("duplicate module `{}`", module.name),
                ));
                continue;
            }

            let stem = directory.join(&module.name);
            let path = stem.with_extension("ak");
            let input = read_module(&path, &|candidate| {
                self.ancestors(file)
                    .any(|ancestor| self.files[ancestor].canonical.as_deref() == Some(candidate))
            });
            match input {
                Ok((canonical, source)) => {
                    let child = self.load_file(
                        path,
                        Some(canonical),
                        source,
                        (&stem, Some(file)),
                        None,
                        cache,
                        read_module,
                    );
                    self.files[file].children.insert(
                        module.name,
                        ChildModule {
                            file: child,
                            public: module.public,
                        },
                    );
                }
                Err(error) => {
                    self.diagnostics.push(Diagnostic::error(
                        module.span,
                        "N001",
                        format!(
                            "cannot load module `{}` from `{}.ak`: {error}",
                            module.name, module.name
                        ),
                    ));
                    self.module_load_errors.insert(path, error);
                }
            }
        }
    }

    fn ancestors(&self, file: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(file), |&file| self.files[file].parent)
    }

    // A local `mod std;` keeps the same precedence as any other local module.
    fn is_standard_import(&self, file: usize, import: &Import) -> bool {
        !import.from_root
            && import.modules.first().is_some_and(|name| name == "std")
            && !self.files[file].children.contains_key("std")
    }

    fn load_standard_modules(
        &mut self,
        cache: &mut Option<&mut IncrementalCache>,
        read_module: &mut ModuleReader<'_>,
    ) {
        let mut requested = BTreeSet::new();
        let mut http_session = false;
        for (file, source) in self.files.iter().enumerate() {
            if source.program.needs_std_bytes {
                requested.insert("bytes".into());
            }
            for import in &source.program.imports {
                if let [_, name, ..] = import.modules.as_slice() {
                    if self.is_standard_import(file, import) {
                        // The optional HTTPS session API shares std::http's public
                        // namespace. Keep its platform imports out of plain HTTP,
                        // including whole-module IR and mixed C builds.
                        http_session |= name == "http"
                            && matches!(
                                import.name.as_str(),
                                "empty_client"
                                    | "close_client"
                                    | "open_client"
                                    | "queue_request"
                                    | "perform_requests"
                                    | "take_response"
                            );
                        requested.insert(name.clone());
                    }
                }
            }
        }
        while let Some(name) = requested.pop_first() {
            if self.standard_modules.contains_key(&name) {
                continue;
            }
            let Some(module) = standard_module(&name, self.target) else {
                continue;
            };
            let path = Path::new("<stdlib>").join(&name).with_extension("ak");
            let mut source = module.source.to_owned();
            if name == "http" && http_session {
                source.push_str(include_str!("../stdlib/http/session.ak"));
            }
            let file = self.load_file(
                path,
                None,
                source,
                (Path::new(""), None),
                None,
                cache,
                read_module,
            );
            for import in &self.files[file].program.imports {
                if let [_, dependency, ..] = import.modules.as_slice() {
                    if self.is_standard_import(file, import) {
                        requested.insert(dependency.clone());
                    }
                }
            }
            self.standard_modules.insert(name, file);
        }
    }

    fn load_external(
        &mut self,
        package: usize,
        dependencies: &[ExternalPackage],
        seen: &mut BTreeMap<PathBuf, usize>,
        cache: &mut Option<&mut IncrementalCache>,
        read_module: &mut ModuleReader<'_>,
    ) {
        for dependency in dependencies {
            if let Some(&file) = seen.get(&dependency.root) {
                self.packages[package].insert(dependency.name.clone(), file);
                continue;
            }
            let directory = dependency.root.parent().unwrap_or(Path::new(""));
            let loaded = read_module(&dependency.root, &|_| false);
            let file = match loaded {
                Ok((canonical, source)) => {
                    let dep_package = self.packages.len();
                    self.packages.push(BTreeMap::new());
                    let file = self.load_file(
                        dependency.root.clone(),
                        Some(canonical),
                        source,
                        (directory, None),
                        Some(dep_package),
                        cache,
                        read_module,
                    );
                    seen.insert(dependency.root.clone(), file);
                    self.load_external(
                        dep_package,
                        &dependency.dependencies,
                        seen,
                        cache,
                        read_module,
                    );
                    file
                }
                Err(error) => {
                    self.diagnostics.push(Diagnostic::error(
                        Span {
                            file: 0,
                            start: 0,
                            end: 0,
                        },
                        "N001",
                        format!("cannot load dependency `{}`: {error}", dependency.name),
                    ));
                    self.module_load_errors
                        .insert(dependency.root.clone(), error);
                    continue;
                }
            };
            self.packages[package].insert(dependency.name.clone(), file);
        }
    }

    fn stdlib_package(&mut self) -> usize {
        if let Some(package) = self.stdlib_package {
            return package;
        }
        let package = self.packages.len();
        self.packages.push(BTreeMap::new());
        self.stdlib_package = Some(package);
        package
    }

    fn dependency_file(&self, caller: usize, import: &Import) -> Option<usize> {
        if import.from_root {
            return None;
        }
        let name = import.modules.first()?;
        if self.files[caller].children.contains_key(name) {
            return None;
        }
        let package = self.files[caller].package;
        self.packages.get(package)?.get(name).copied()
    }

    fn import_target(&self, caller: usize, import: &Import) -> Result<usize, String> {
        let (mut file, modules) = if self.is_standard_import(caller, import) {
            let [_, name, rest @ ..] = import.modules.as_slice() else {
                return Err("expected a standard library module after `std`".into());
            };
            if name.starts_with('_') && self.files[caller].canonical.is_some() {
                return Err(format!("standard library module `{name}` is private"));
            }
            let file = self
                .standard_modules
                .get(name)
                .copied()
                .ok_or_else(|| format!("unknown standard library module `{name}`"))?;
            (file, rest)
        } else if let Some(file) = self.dependency_file(caller, import) {
            (file, &import.modules[1..])
        } else {
            (
                if import.from_root {
                    self.files[caller].crate_root
                } else {
                    caller
                },
                import.modules.as_slice(),
            )
        };
        for name in modules {
            let child = self.files[file]
                .children
                .get(name)
                .ok_or_else(|| format!("unknown module `{name}`"))?;
            if !child.public && !self.ancestors(caller).any(|ancestor| ancestor == file) {
                return Err(format!("module `{name}` is private"));
            }
            file = child.file;
        }
        Ok(file)
    }

    fn checked_functions(
        &self,
        mut cache: Option<&mut IncrementalCache>,
    ) -> Result<Functions<'_>, Diagnostics> {
        let mut diagnostics = self.diagnostics.clone();
        if !diagnostics.is_empty() {
            diagnostics.sort();
            return Err(diagnostics);
        }

        let mut functions = Functions::new(
            self.files
                .iter()
                .map(|file| (&file.program, file.canonical.is_none(), file.module_key)),
            &mut diagnostics,
        );
        functions.target = self.target;
        functions.usize_bits = self.usize_bits;
        if let Some(&file) = self.standard_modules.get("bytes") {
            functions.byte_load = functions.find_enum(file, "ByteLoad");
        }
        let declaration_errors = diagnostics.items.len();
        // Resolve against declarations before adding any imports to the scopes.
        let mut imports = Vec::new();
        for (file, source) in self.files.iter().enumerate() {
            for import in &source.program.imports {
                let export = self
                    .import_target(file, import)
                    .and_then(|target| functions.export(target, &import.name));
                imports.push((file, import, export));
            }
        }
        for (file, import, export) in imports {
            if let Err(message) = export.and_then(|item| functions.import(file, &import.name, item))
            {
                diagnostics.push(Diagnostic::error(import.span, "N001", message));
            }
        }
        if diagnostics.items.len() == declaration_errors {
            let mut options = CheckOptions {
                usize_bits: self.usize_bits,
                ..CheckOptions::default()
            };
            if [
                "base64",
                "bytes",
                "collections",
                "compress",
                "fmt",
                "http",
                "io",
                "net",
                "unicode",
            ]
            .iter()
            .any(|name| self.standard_modules.contains_key(*name))
            {
                options
                    .resource_types
                    .extend(["Allocator", "ByteBuffer"].map(String::from));
            }
            if self.standard_modules.contains_key("io") {
                options.resource_types.extend(
                    [
                        "Stdin",
                        "Stdout",
                        "Stderr",
                        "BufferedReader",
                        "BufferedWriter",
                    ]
                    .map(String::from),
                );
            }
            if self.standard_modules.contains_key("fs") {
                options
                    .resource_types
                    .extend(["File", "Directory"].map(String::from));
            }
            if self.standard_modules.contains_key("http") {
                options.resource_types.extend(
                    ["HttpHead", "HttpListener", "HttpConnection", "HttpClient"].map(String::from),
                );
            }
            if self.standard_modules.contains_key("net") {
                options.resource_types.extend(
                    ["SocketAddress", "TcpStream", "TcpListener", "UdpSocket"].map(String::from),
                );
            }
            if self.standard_modules.contains_key("process") {
                options
                    .resource_types
                    .extend(["Command", "Child"].map(String::from));
            }
            if self.standard_modules.contains_key("thread") {
                options.resource_types.extend(
                    [
                        "Allocator",
                        "ByteBuffer",
                        "Thread",
                        "BufferThread",
                        "AtomicU32",
                        "MutexU32",
                        "ChannelU32",
                    ]
                    .map(String::from),
                );
            }
            if self.standard_modules.contains_key("collections") {
                options.resource_types.extend(
                    [
                        "ArrayList",
                        "HashMap",
                        "StringHashMap",
                        "HashSet",
                        "Deque",
                        "BinaryHeap",
                    ]
                    .map(String::from),
                );
            }
            let inputs = self.function_keys();
            let incremental = cache
                .take()
                .filter(|_| inputs.len() == functions.definitions.len())
                .map(|cache| (cache, &inputs[..], Interfaces::new(&functions)));
            functions.inferred_types =
                check_functions(&functions, &options, &mut diagnostics, incremental);
        }
        if diagnostics.is_empty() {
            Ok(functions)
        } else {
            diagnostics.sort();
            Err(diagnostics)
        }
    }

    pub fn check(&self) -> Diagnostics {
        self.checked_functions(None).err().unwrap_or_default()
    }

    pub fn compile(&self, mode: CompileMode) -> Result<String, Diagnostics> {
        compile_functions(&self.checked_functions(None)?, mode)
    }

    fn function_keys(&self) -> Vec<Option<Key>> {
        self.files
            .iter()
            .flat_map(|file| file.function_keys.iter().copied())
            .collect()
    }

    fn snapshot_key(&self) -> Option<Key> {
        if !self.diagnostics.is_empty()
            || self
                .files
                .iter()
                .map(|file| file.source.len())
                .sum::<usize>()
                < MIN_CACHED_SOURCE_BYTES
        {
            return None;
        }
        let sources = self
            .files
            .iter()
            .map(|file| Some((file.module_key, file.source_key?)))
            .collect::<Option<Vec<_>>>()?;
        Some(key((self.target.triple, sources)))
    }

    fn store_cached_inputs(&self, cache: &mut IncrementalCache) {
        let inputs = self
            .files
            .iter()
            .map(|file| {
                Some(CachedProjectInput {
                    path: file.path.clone(),
                    canonical: file.canonical.clone(),
                    module_key: file.module_key,
                    source_key: file.source_key?,
                })
            })
            .collect::<Option<Vec<_>>>();
        if let Some(inputs) = inputs {
            cache.store(
                "project-inputs",
                &PROJECT_INPUTS_SLOT,
                &key(self.target.triple),
                inputs,
            );
        }
    }

    pub fn check_incremental(&self, cache: &mut IncrementalCache) -> Diagnostics {
        let snapshot = self.snapshot_key();
        if snapshot
            .and_then(|key| cache.read::<()>("project-check", &PROJECT_CHECK_SLOT, &key))
            .is_some()
        {
            cache.reused_project_check();
            return Diagnostics::default();
        }
        if let Err(diagnostics) = self.checked_functions(Some(cache)) {
            return diagnostics;
        }
        if let Some(key) = snapshot {
            cache.store("project-check", &PROJECT_CHECK_SLOT, &key, ());
            self.store_cached_inputs(cache);
        }
        Diagnostics::default()
    }

    pub fn compile_incremental(
        &self,
        mode: CompileMode,
        cache: &mut IncrementalCache,
    ) -> Result<String, Diagnostics> {
        let snapshot = self.snapshot_key();
        let ir_slot = match mode {
            CompileMode::Module => MODULE_IR_SLOT,
            CompileMode::Executable => EXECUTABLE_IR_SLOT,
        };
        if let Some(ir) = snapshot.and_then(|key| cache.read("project-ir", &ir_slot, &key)) {
            return Ok(ir);
        }
        let functions = self.checked_functions(Some(cache))?;
        let inputs = self.function_keys();
        if inputs.len() != functions.definitions.len() {
            return compile_functions(&functions, mode);
        }
        let ir = compile_functions_incremental(&functions, mode, cache, &inputs)?;
        if let Some(snapshot) = snapshot {
            cache.store("project-check", &PROJECT_CHECK_SLOT, &snapshot, ());
            cache.store("project-ir", &ir_slot, &snapshot, &ir);
            self.store_cached_inputs(cache);
        }
        Ok(ir)
    }

    pub fn path_for(&self, span: Span) -> &Path {
        &self.files[span.file].path
    }

    pub fn has_modules(&self) -> bool {
        !self.files[0].program.modules.is_empty() || !self.standard_modules.is_empty()
    }

    pub fn contains_source(&self, canonical: &Path) -> bool {
        self.files
            .iter()
            .any(|file| file.canonical.as_deref() == Some(canonical))
    }

    #[doc(hidden)]
    pub fn source_inputs(&self) -> impl Iterator<Item = (&Path, &Path, &[u8])> {
        self.files.iter().filter_map(|file| {
            Some((
                file.path.as_path(),
                file.canonical.as_deref()?,
                file.source.as_bytes(),
            ))
        })
    }

    #[doc(hidden)]
    pub fn module_load_errors(&self) -> impl Iterator<Item = (&Path, &str)> {
        self.module_load_errors
            .iter()
            .map(|(path, error)| (path.as_path(), error.as_str()))
    }

    /// C sources needed to link a native executable using the imported standard modules.
    pub fn native_sources(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        self.native_files().filter(|(name, _)| name.ends_with(".c"))
    }

    pub fn has_c_imports(&self) -> bool {
        self.files.iter().any(|file| {
            file.program
                .functions
                .iter()
                .any(|function| function.abi == crate::ast::Abi::C)
        })
    }

    /// Headers staged next to the bundled C sources.
    pub fn native_headers(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        self.native_files().filter(|(name, _)| name.ends_with(".h"))
    }

    fn native_files(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        self.standard_modules
            .keys()
            .filter_map(|name| standard_module(name, self.target))
            .flat_map(|module| module.native_sources.iter().copied())
            .collect::<BTreeSet<_>>()
            .into_iter()
    }

    pub fn needs_pthreads(&self) -> bool {
        self.standard_modules.contains_key("thread")
    }

    pub fn needs_libm(&self) -> bool {
        self.standard_modules.contains_key("math")
    }

    pub fn needs_zlib(&self) -> bool {
        self.standard_modules.contains_key("compress")
    }

    pub fn needs_libcrypto(&self) -> bool {
        self.standard_modules.contains_key("crypto")
    }

    pub fn needs_winsock(&self, ir: &str) -> bool {
        self.target.windows()
            && (self.calls_system_module(ir, "_socket_os")
                || self.calls_system_module(ir, "_resolve"))
    }

    pub fn needs_libcurl(&self, ir: &str) -> bool {
        self.calls_system_module(ir, "_http_client")
    }

    // A module can declare platform functions without reaching any of
    // them. In particular, parsing HTTP in memory needs no socket library.
    fn calls_system_module(&self, ir: &str, module: &str) -> bool {
        use crate::ast::Abi;
        let Some(&file) = self.standard_modules.get(module) else {
            return false;
        };
        let functions = &self.files[file].program.functions;
        ir.lines()
            .filter_map(|line| line.split_once("call ccc "))
            .filter_map(|(_, call)| call.split_once(" @"))
            .filter_map(|(_, target)| target.split_once('('))
            .any(|(symbol, _)| {
                functions.iter().any(|function| {
                    matches!(function.abi, Abi::System | Abi::SystemVararg)
                        && function.name == symbol
                })
            })
    }

    pub fn report<E>(
        &self,
        diagnostics: &Diagnostics,
        mut report_path: impl FnMut(&Path) -> Result<String, E>,
    ) -> Result<Value, E> {
        let paths = self
            .files
            .iter()
            .map(|file| report_path(&file.path))
            .collect::<Result<Vec<_>, _>>()?;
        let sources = paths
            .iter()
            .zip(&self.files)
            .map(|(path, file)| (path.as_str(), file.source.as_str()))
            .collect::<Vec<_>>();
        let mut report = diagnostics.report_sources(&sources);
        if self.target != Target::host() {
            report["target"] = self.target.triple.into();
            report["usize_bits"] = match self.usize_bits {
                UsizeWidth::Bits16 => 16,
                UsizeWidth::Bits32 => 32,
                UsizeWidth::Bits64 => 64,
            }
            .into();
        }
        Ok(report)
    }
}

fn verified_cached_snapshot(
    root: &Path,
    output: Option<&Path>,
    cache: &IncrementalCache,
) -> Option<Key> {
    let cached: Vec<CachedProjectInput> = cache.read(
        "project-inputs",
        &PROJECT_INPUTS_SLOT,
        &key(Target::host().triple),
    )?;
    if cached.first()?.path != root {
        return None;
    }
    let output = output.and_then(|path| path.canonicalize().ok());
    let mut snapshot = Vec::with_capacity(cached.len());
    for input in cached {
        if let Some(output) = &output {
            if input.canonical.as_ref() == Some(output)
                || input
                    .path
                    .canonicalize()
                    .is_ok_and(|source| source == *output)
            {
                return None;
            }
        }
        if let Some(canonical) = &input.canonical {
            if input.path.canonicalize().ok().as_ref() != Some(canonical) {
                return None;
            }
            let bytes = fs::read(&input.path).ok()?;
            if digest([bytes.as_slice()]) != input.source_key {
                return None;
            }
        } else if !input.path.starts_with("<stdlib>") {
            return None;
        }
        snapshot.push((input.module_key, input.source_key));
    }
    Some(key((Target::host().triple, snapshot)))
}

struct StandardModule {
    source: &'static str,
    native_sources: &'static [(&'static str, &'static str)],
}

fn standard_module(name: &str, target: Target) -> Option<StandardModule> {
    const COMMON: (&str, &str) = ("std-runtime.c", include_str!("../stdlib/runtime.c"));
    const COMPRESS: (&str, &str) = ("std-compress.c", include_str!("../stdlib/compress.c"));
    const RUNTIME: &[(&str, &str)] = &[COMMON];
    let (source, native_sources) = match name {
        "_http_client" => (include_str!("../stdlib/http/client.ak"), &[][..]),
        "_once" => (include_str!("../stdlib/sys/once.ak"), &[][..]),
        "_http_tcp" => (include_str!("../stdlib/http/tcp.ak"), &[][..]),
        "_http_parser" => (include_str!("../stdlib/http/parser.ak"), &[][..]),
        "_http_format" => (include_str!("../stdlib/http/format.ak"), &[][..]),
        "_http_fields" => (include_str!("../stdlib/http/fields.ak"), &[][..]),
        "_socket" => (include_str!("../stdlib/sys/socket.ak"), &[][..]),
        "_socket_os" if target.windows() => {
            (include_str!("../stdlib/sys/windows_socket.ak"), &[][..])
        }
        "_socket_os" if target.triple.ends_with("-darwin") => {
            (include_str!("../stdlib/sys/darwin_socket.ak"), &[][..])
        }
        "_resolve" if target.windows() || target.triple.ends_with("-darwin") => {
            (include_str!("../stdlib/sys/system_resolve.ak"), &[][..])
        }
        "_socket_os" => (include_str!("../stdlib/sys/linux_socket.ak"), &[][..]),
        "_dns" => (include_str!("../stdlib/sys/linux_dns.ak"), &[][..]),
        "_ip" => (include_str!("../stdlib/sys/linux_ip.ak"), &[][..]),
        "_resolve" => (include_str!("../stdlib/sys/linux_resolve.ak"), &[][..]),
        "_buffer" => (include_str!("../stdlib/sys/buffer.ak"), &[][..]),
        "_stream" => (include_str!("../stdlib/sys/stream.ak"), &[][..]),
        "_raw" => (include_str!("../stdlib/sys/raw.ak"), &[][..]),
        "_fs" if target.windows() => (include_str!("../stdlib/sys/windows_fs.ak"), &[][..]),
        "_os" if target.windows() => (include_str!("../stdlib/sys/windows.ak"), &[][..]),
        "_fs" if target.triple.ends_with("-darwin") => {
            (include_str!("../stdlib/sys/darwin_fs.ak"), &[][..])
        }
        "_os" if target.triple.ends_with("-darwin") => {
            (include_str!("../stdlib/sys/darwin.ak"), &[][..])
        }
        "_fs" => (include_str!("../stdlib/sys/linux_fs.ak"), &[][..]),
        "_os" => (include_str!("../stdlib/sys/linux.ak"), &[][..]),
        "ascii" => (include_str!("../stdlib/ascii.ak"), &[][..]),
        "base64" => (include_str!("../stdlib/base64.ak"), RUNTIME),
        "crypto" => (
            include_str!("../stdlib/crypto.ak"),
            &[COMMON, ("std-crypto.c", include_str!("../stdlib/crypto.c"))][..],
        ),
        "fmt" => (include_str!("../stdlib/fmt.ak"), RUNTIME),
        "fs" => (include_str!("../stdlib/fs.ak"), &[][..]),
        "hash" => (include_str!("../stdlib/hash.ak"), RUNTIME),
        "hex" => (include_str!("../stdlib/hex.ak"), RUNTIME),
        "http" => (include_str!("../stdlib/http.ak"), &[][..]),
        "io" => (include_str!("../stdlib/io.ak"), &[][..]),
        "bytes" => (include_str!("../stdlib/bytes.ak"), &[][..]),
        "collections" => (include_str!("../stdlib/collections.ak"), RUNTIME),
        "compress" => (
            include_str!("../stdlib/compress.ak"),
            &[COMMON, COMPRESS][..],
        ),
        "math" => (
            include_str!("../stdlib/math.ak"),
            &[("std-math.c", include_str!("../stdlib/math.c"))][..],
        ),
        "mem" => (include_str!("../stdlib/mem.ak"), &[][..]),
        "net" => (include_str!("../stdlib/net.ak"), &[][..]),
        "num" => (include_str!("../stdlib/num.ak"), &[][..]),
        "vec" => (include_str!("../stdlib/vec.ak"), &[][..]),
        "matrix" => (include_str!("../stdlib/matrix.ak"), &[][..]),
        "geometry" => (include_str!("../stdlib/geometry.ak"), &[][..]),
        "slice" => (include_str!("../stdlib/slice.ak"), &[][..]),
        "array" => (include_str!("../stdlib/array.ak"), &[][..]),
        "result" => (include_str!("../stdlib/result.ak"), &[][..]),
        "alloc" => (include_str!("../stdlib/alloc.ak"), &[][..]),
        "process" => (include_str!("../stdlib/process.ak"), RUNTIME),
        "thread" => (
            include_str!("../stdlib/thread.ak"),
            &[COMMON, ("std-thread.c", include_str!("../stdlib/thread.c"))][..],
        ),
        "unicode" => (include_str!("../stdlib/unicode.ak"), RUNTIME),
        _ => return None,
    };
    Some(StandardModule {
        source,
        native_sources,
    })
}

#[derive(Clone, Copy)]
enum Export {
    Function(usize),
    Enum(usize),
    Struct(usize),
    Trait(usize),
}

/// Field indices for a matrix product in row-major order. A vector occupies
/// one row on the left or one column on the right.
pub(crate) struct MatrixProduct<'t> {
    pub left: Vec<usize>,
    pub right: Vec<usize>,
    pub inner: usize,
    pub columns: usize,
    pub result: &'t Type,
}

/// Declarations and the names available in each source module.
pub(crate) struct Functions<'a> {
    pub definitions: Vec<&'a Function>,
    pub inferred_types: Vec<InferredTypes>,
    module_keys: Vec<Key>,
    files_by_key: BTreeMap<Key, usize>,
    scopes: Vec<BTreeMap<&'a str, usize>>,
    pub enums: Vec<&'a EnumDecl>,
    enum_scopes: Vec<BTreeMap<&'a str, usize>>,
    pub structs: Vec<&'a StructDecl>,
    pub layouts: std::cell::OnceCell<Vec<crate::generics::Layout>>,
    struct_scopes: Vec<BTreeMap<&'a str, usize>>,
    pub traits: Vec<&'a TraitDecl>,
    trait_scopes: Vec<BTreeMap<&'a str, usize>>,
    pub trait_impls: Vec<(&'a TraitImpl, usize)>,
    standard_start: usize,
    pub(crate) target: Target,
    pub(crate) usize_bits: UsizeWidth,
    byte_load: Option<usize>,
    lookups: RefCell<Option<BTreeSet<Lookup>>>,
}

impl<'a> Functions<'a> {
    pub(crate) fn matrix_product<'t>(
        &self,
        left: &'t Type,
        right: &'t Type,
    ) -> Option<MatrixProduct<'t>> {
        let (Type::Struct { id: a, .. }, Type::Struct { id: b, .. }) = (left, right) else {
            return None;
        };
        let (a, b) = (self.structs[*a], self.structs[*b]);
        if let Some((inner, fields)) = a.matrix_layout() {
            let (right_fields, columns) = if left == right {
                (fields.clone(), inner)
            } else {
                (b.vector_layout(inner)?, 1)
            };
            Some(MatrixProduct {
                left: fields,
                right: right_fields,
                inner,
                columns,
                result: right,
            })
        } else {
            let (inner, fields) = b.matrix_layout()?;
            Some(MatrixProduct {
                left: a.vector_layout(inner)?,
                right: fields,
                inner,
                columns: inner,
                result: left,
            })
        }
    }

    fn new(
        programs: impl IntoIterator<Item = (&'a Program, bool, Key)>,
        diagnostics: &mut Diagnostics,
    ) -> Self {
        let mut definitions = Vec::new();
        let mut scopes = Vec::new();
        let mut module_keys = Vec::new();
        let mut standard_start = None;
        let mut enums = Vec::new();
        let mut enum_scopes = Vec::new();
        let mut structs = Vec::new();
        let mut struct_scopes = Vec::new();
        let mut traits = Vec::new();
        let mut trait_scopes = Vec::new();
        let mut trait_impls = Vec::new();
        for (program, standard, module_key) in programs {
            module_keys.push(module_key);
            if standard {
                standard_start.get_or_insert(scopes.len());
            }
            let mut scope = BTreeMap::new();
            for function in &program.functions {
                let name = function.name.as_str();
                if scope.contains_key(name)
                    || intrinsic(name, standard).is_some()
                    || ByteViewOp::named(name).is_some()
                    || SliceOp::named(name).is_some()
                {
                    diagnostics.push(Diagnostic::error(
                        function.span,
                        "N001",
                        format!("duplicate function `{name}`"),
                    ));
                } else {
                    scope.insert(name, definitions.len());
                }
                definitions.push(function);
            }
            scopes.push(scope);
            let mut enum_scope = BTreeMap::new();
            for decl in &program.enums {
                let name = decl.name.as_str();
                if enum_scope.insert(name, enums.len()).is_some() {
                    diagnostics.push(Diagnostic::error(
                        decl.span,
                        "N001",
                        format!("duplicate type `{name}`"),
                    ));
                }
                enums.push(decl);
            }
            let mut struct_scope = BTreeMap::new();
            for decl in &program.structs {
                let name = decl.name.as_str();
                if enum_scope.contains_key(name)
                    || struct_scope.insert(name, structs.len()).is_some()
                {
                    diagnostics.push(Diagnostic::error(
                        decl.span,
                        "N001",
                        format!("duplicate type `{name}`"),
                    ));
                }
                structs.push(decl);
            }
            let mut trait_scope = BTreeMap::new();
            for decl in &program.traits {
                let name = decl.name.as_str();
                if trait_scope.insert(name, traits.len()).is_some() {
                    diagnostics.push(Diagnostic::error(
                        decl.span,
                        "N001",
                        format!("duplicate trait `{name}`"),
                    ));
                }
                traits.push(decl);
            }
            trait_impls.extend(
                program
                    .trait_impls
                    .iter()
                    .map(|implementation| (implementation, implementation.span.file)),
            );
            enum_scopes.push(enum_scope);
            struct_scopes.push(struct_scope);
            trait_scopes.push(trait_scope);
        }
        let standard_start = standard_start.unwrap_or(scopes.len());
        Self {
            definitions,
            inferred_types: Vec::new(),
            files_by_key: module_keys.iter().copied().zip(0..).collect(),
            module_keys,
            scopes,
            enums,
            enum_scopes,
            structs,
            layouts: std::cell::OnceCell::new(),
            struct_scopes,
            traits,
            trait_scopes,
            trait_impls,
            standard_start,
            target: Target::host(),
            usize_bits: match usize::BITS {
                16 => UsizeWidth::Bits16,
                32 => UsizeWidth::Bits32,
                _ => UsizeWidth::Bits64,
            },
            byte_load: None,
            lookups: RefCell::default(),
        }
    }

    pub fn single(program: &'a Program, diagnostics: &mut Diagnostics) -> Self {
        for span in program
            .modules
            .iter()
            .map(|module| module.span)
            .chain(program.imports.iter().map(|import| import.span))
        {
            diagnostics.push(Diagnostic::error(
                span,
                "N001",
                "modules require a project root file",
            ));
        }
        let mut functions = Self::new([(program, false, Key::default())], diagnostics);
        if program.needs_std_bytes {
            static BYTE_LOAD: std::sync::OnceLock<EnumDecl> = std::sync::OnceLock::new();
            functions.byte_load = Some(functions.enums.len());
            functions.enums.push(BYTE_LOAD.get_or_init(|| {
                parse_source(
                    standard_module("bytes", Target::host()).unwrap().source,
                    0,
                    &mut Diagnostics::default(),
                )
                .enums
                .into_iter()
                .find(|decl| decl.name == "ByteLoad")
                .unwrap()
            }));
        }
        functions
    }

    pub fn find(&self, file: usize, name: &str) -> Option<usize> {
        self.record(|| Lookup::Function(self.module_key(file), name.into()));
        self.lookup_function(file, name)
    }

    pub(crate) fn module_key(&self, file: usize) -> Key {
        self.module_keys[file]
    }

    pub(crate) fn file_for_key(&self, key: &Key) -> Option<usize> {
        self.files_by_key.get(key).copied()
    }

    pub(crate) fn lookup_function(&self, file: usize, name: &str) -> Option<usize> {
        self.scopes.get(file)?.get(name).copied()
    }

    fn export(&self, file: usize, name: &str) -> Result<Export, String> {
        match (
            self.find(file, name),
            self.find_enum(file, name),
            self.find_struct(file, name),
            self.find_trait(file, name),
        ) {
            (Some(function), Some(ty), _, _)
                if self.definitions[function].public && self.enums[ty].public =>
            {
                Err(format!("ambiguous import `{name}`"))
            }
            (Some(function), _, Some(ty), _)
                if self.definitions[function].public && self.structs[ty].public =>
            {
                Err(format!("ambiguous import `{name}`"))
            }
            (_, Some(_), _, Some(_)) | (_, _, Some(_), Some(_)) | (_, Some(_), Some(_), _) => {
                Err(format!("ambiguous type import `{name}`"))
            }
            (Some(index), _, _, Some(id))
                if self.definitions[index].public && self.traits[id].public =>
            {
                Err(format!("ambiguous import `{name}`"))
            }
            (Some(index), _, _, _) if self.definitions[index].public => Ok(Export::Function(index)),
            (_, Some(id), _, _) if self.enums[id].public => Ok(Export::Enum(id)),
            (_, _, Some(id), _) if self.structs[id].public => Ok(Export::Struct(id)),
            (_, _, _, Some(id)) if self.traits[id].public => Ok(Export::Trait(id)),
            (Some(_), _, _, _) => Err(format!("function `{name}` is private")),
            (_, Some(_), _, _) | (_, _, Some(_), _) | (_, _, _, Some(_)) => {
                Err(format!("type or trait `{name}` is private"))
            }
            _ => Err(format!("unknown function or type `{name}`")),
        }
    }

    fn import(&mut self, file: usize, name: &'a str, item: Export) -> Result<(), String> {
        match item {
            Export::Function(index) => {
                if self.intrinsic(file, name).is_some()
                    || ByteViewOp::named(name).is_some()
                    || SliceOp::named(name).is_some()
                    || self.find(file, name).is_some()
                {
                    return Err(format!("duplicate function name `{name}` in this module"));
                }
                self.scopes[file].insert(name, index);
            }
            Export::Enum(id) => {
                if self.find_enum(file, name).is_some()
                    || self.find_struct(file, name).is_some()
                    || self.find_trait(file, name).is_some()
                {
                    return Err(format!("duplicate type name `{name}` in this module"));
                }
                self.enum_scopes[file].insert(name, id);
            }
            Export::Struct(id) => {
                if self.find_enum(file, name).is_some()
                    || self.find_struct(file, name).is_some()
                    || self.find_trait(file, name).is_some()
                {
                    return Err(format!("duplicate type name `{name}` in this module"));
                }
                self.struct_scopes[file].insert(name, id);
            }
            Export::Trait(id) => {
                if self.find_trait(file, name).is_some()
                    || self.find_enum(file, name).is_some()
                    || self.find_struct(file, name).is_some()
                {
                    return Err(format!("duplicate trait name `{name}` in this module"));
                }
                self.trait_scopes[file].insert(name, id);
            }
        }
        Ok(())
    }

    pub fn find_enum(&self, file: usize, name: &str) -> Option<usize> {
        self.record(|| Lookup::Enum(self.module_key(file), name.into()));
        self.lookup_enum(file, name)
    }

    pub(crate) fn lookup_enum(&self, file: usize, name: &str) -> Option<usize> {
        self.enum_scopes.get(file)?.get(name).copied()
    }

    // Serialized type arguments and emitted %ak.struct symbols contain nominal
    // indices. Track their definitions even outside the caller's import scope.
    pub(crate) fn track_type_argument(&self, ty: &Type) {
        match ty {
            Type::Struct { id, args, .. } => {
                let decl = self.structs[*id];
                self.find_struct(decl.span.file, &decl.name);
                for arg in args {
                    self.track_type_argument(arg);
                }
            }
            Type::Enum { id, .. } => {
                let decl = self.enums[*id];
                self.find_enum(decl.span.file, &decl.name);
                self.record(|| {
                    Lookup::EnumArgument(self.module_key(decl.span.file), decl.name.clone())
                });
            }
            Type::Array { element, .. } | Type::Slice { element, .. } => {
                self.track_type_argument(element)
            }
            _ => {}
        }
    }

    pub fn find_struct(&self, file: usize, name: &str) -> Option<usize> {
        self.record(|| Lookup::Struct(self.module_key(file), name.into()));
        self.lookup_struct(file, name)
    }

    pub(crate) fn lookup_struct(&self, file: usize, name: &str) -> Option<usize> {
        self.struct_scopes.get(file)?.get(name).copied()
    }

    pub fn find_trait(&self, file: usize, name: &str) -> Option<usize> {
        self.record(|| Lookup::Trait(self.module_key(file), name.into()));
        self.lookup_trait(file, name)
    }

    pub(crate) fn lookup_trait(&self, file: usize, name: &str) -> Option<usize> {
        self.trait_scopes.get(file)?.get(name).copied()
    }

    pub(crate) fn trait_method(
        &self,
        file: usize,
        trait_name: &str,
        method: &str,
    ) -> Option<(usize, &'a Function)> {
        let trait_id = self.find_trait(file, trait_name)?;
        let declaration = self.traits[trait_id];
        let method = declaration
            .methods
            .iter()
            .find(|candidate| candidate.name == method)?;
        let file = declaration.span.file;
        let function = self.lookup_function(file, &method.dispatch_function)?;
        Some((function, self.definitions[function]))
    }

    pub(crate) fn byte_load_index(&self) -> Option<usize> {
        self.byte_load
    }

    pub(crate) fn trace<T>(&self, task: impl FnOnce() -> T) -> (T, BTreeSet<Lookup>) {
        self.lookups.replace(Some(BTreeSet::new()));
        let result = task();
        (result, self.lookups.take().unwrap())
    }

    fn record(&self, lookup: impl FnOnce() -> Lookup) {
        if let Some(lookups) = self.lookups.borrow_mut().as_mut() {
            lookups.insert(lookup());
        }
    }

    pub fn byte_load(&self) -> (usize, &'a EnumDecl) {
        self.record(|| Lookup::ByteLoad);
        let id = self
            .byte_load
            .expect("load_byte requires the standard enum");
        (id, self.enums[id])
    }

    pub fn resolve_type(&self, file: usize, ty: &Type) -> Type {
        if let Type::Ref {
            lifetime,
            mutable,
            target,
        } = ty
        {
            let resolved = self.resolve_type(file, &target.as_type());
            return Type::Ref {
                lifetime: lifetime.clone(),
                mutable: *mutable,
                target: resolved.as_name().unwrap_or_else(|| target.clone()),
            };
        }
        if let Type::Plain(name) = ty {
            if let Some(id) = self.find_enum(file, name) {
                return Type::Enum {
                    id,
                    name: name.clone(),
                };
            }
            if let Some(id) = self.find_struct(file, name) {
                return Type::Struct {
                    id,
                    name: name.clone(),
                    args: Vec::new(),
                };
            }
        }
        if let Type::Applied { name, args } = ty {
            let args = args
                .iter()
                .map(|arg| self.resolve_type(file, arg))
                .collect::<Vec<_>>();
            if let Some(id) = self.find_struct(file, name) {
                return Type::Struct {
                    id,
                    name: name.clone(),
                    args,
                };
            }
            return Type::Applied {
                name: name.clone(),
                args,
            };
        }
        if let Type::Struct { id, name, args } = ty {
            return Type::Struct {
                id: *id,
                name: name.clone(),
                args: args
                    .iter()
                    .map(|arg| self.resolve_type(file, arg))
                    .collect(),
            };
        }
        if let Type::Array { element, length } = ty {
            return Type::Array {
                element: Box::new(self.resolve_type(file, element)),
                length: *length,
            };
        }
        if let Type::Slice {
            lifetime,
            mutable,
            element,
        } = ty
        {
            return Type::Slice {
                lifetime: lifetime.clone(),
                mutable: *mutable,
                element: Box::new(self.resolve_type(file, element)),
            };
        }
        if let Type::TaskStep { kind, output } = ty {
            return Type::TaskStep {
                kind: kind.clone(),
                output: Box::new(self.resolve_type(file, output)),
            };
        }
        ty.clone()
    }

    pub(crate) fn integer_max(&self, ty: &str) -> u64 {
        match ty {
            "u8" => u64::from(u8::MAX),
            "u16" => u64::from(u16::MAX),
            "u32" => u64::from(u32::MAX),
            "usize" => match self.usize_bits {
                UsizeWidth::Bits16 => u64::from(u16::MAX),
                UsizeWidth::Bits32 => u64::from(u32::MAX),
                UsizeWidth::Bits64 => u64::MAX,
            },
            _ => u64::MAX,
        }
    }

    pub(crate) fn compile_time_value<K: std::borrow::Borrow<str> + Ord>(
        &self,
        file: usize,
        constants: &BTreeMap<K, u64>,
        expr: &Expr,
    ) -> Option<u64> {
        self.compile_time_value_inner(file, constants, None, expr, None)
            .ok()
    }

    pub(crate) fn compile_time_value_typed<K: std::borrow::Borrow<str> + Ord>(
        &self,
        file: usize,
        constants: &BTreeMap<K, u64>,
        expression_types: &BTreeMap<usize, Type>,
        expr: &Expr,
    ) -> Option<u64> {
        self.evaluate_constant(file, constants, expression_types, expr)
            .ok()
    }

    pub(crate) fn evaluate_constant<K: std::borrow::Borrow<str> + Ord>(
        &self,
        file: usize,
        constants: &BTreeMap<K, u64>,
        expression_types: &BTreeMap<usize, Type>,
        expr: &Expr,
    ) -> Result<u64, ConstantError> {
        self.compile_time_value_inner(file, constants, Some(expression_types), expr, None)
    }

    // Liveness runs before type checking. Leave a suffixless operand open until
    // we have consulted its sibling and the enclosing expression's context.
    // Ok(None) is a literal awaiting context. Unknown means that selecting a
    // width before checking (e.g. from an unselected variable branch) is unsafe.
    fn compile_time_expression_type<'e, K: std::borrow::Borrow<str> + Ord>(
        &self,
        file: usize,
        constants: &BTreeMap<K, u64>,
        expression_types: Option<&'e BTreeMap<usize, Type>>,
        expr: &'e Expr,
    ) -> Result<Option<&'e str>, ConstantError> {
        use ConstantError::Unknown;

        if let Some(ty) = expression_types.and_then(|types| types.get(&expr.id)) {
            return match ty {
                Type::Plain(name) => Ok(Some(name)),
                _ => Err(Unknown),
            };
        }
        let hint =
            |expr| self.compile_time_expression_type(file, constants, expression_types, expr);
        match &expr.kind {
            ExprKind::Unsafe(value) | ExprKind::Negate(value) => hint(value),
            ExprKind::Integer { ty, .. } => Ok(ty.as_deref()),
            ExprKind::Float { ty, .. } => Ok(Some(ty)),
            ExprKind::Bool(_) | ExprKind::Not(_) | ExprKind::Conditional { logical: true, .. } => {
                Ok(Some("bool"))
            }
            ExprKind::Binary { op, .. } if op.is_comparison() => Ok(Some("bool")),
            ExprKind::Binary { left, right, .. }
            | ExprKind::Conditional {
                yes: left,
                no: right,
                ..
            } => match hint(left) {
                Ok(Some(name)) => Ok(Some(name)),
                Ok(None) => hint(right),
                Err(_) => hint(right)?.map(Some).ok_or(Unknown),
            },
            ExprKind::Call { name, .. } => {
                Ok(Some(self.intrinsic(file, name).ok_or(Unknown)?.result()))
            }
            ExprKind::Copy(place) if constants.contains_key(place.name.as_str()) => Ok(Some("u32")),
            _ => Err(Unknown),
        }
    }

    fn compile_time_value_inner<K: std::borrow::Borrow<str> + Ord>(
        &self,
        file: usize,
        constants: &BTreeMap<K, u64>,
        expression_types: Option<&BTreeMap<usize, Type>>,
        expr: &Expr,
        expected: Option<&str>,
    ) -> Result<u64, ConstantError> {
        use ConstantError::{DivisionByZero, Unknown};

        let evaluate = |expr: &Expr, ty: Option<&str>| {
            self.compile_time_value_inner(file, constants, expression_types, expr, ty)
        };
        let hint =
            |expr| self.compile_time_expression_type(file, constants, expression_types, expr);
        match &expr.kind {
            ExprKind::Unsafe(value) => evaluate(value, expected),
            ExprKind::Integer { digits, .. } => {
                let number = integer_value(digits).map_err(|_| Unknown)?;
                Ok(integer_literal_bits(
                    number,
                    hint(expr)?.or(expected).unwrap_or("u32"),
                ))
            }
            ExprKind::Float { number, ty } => finite_float_bits(number, ty).ok_or(Unknown),
            ExprKind::Negate(value) => {
                let name = hint(expr)?.or(expected).unwrap_or("u32");
                let bits = evaluate(value, Some(name))?;
                match name {
                    "f32" => Ok(u64::from((bits as u32) ^ (1 << 31))),
                    "f64" => Ok(bits ^ (1 << 63)),
                    name if crate::lexer::INTEGER_TYPES.contains(&name) => {
                        Ok(bits.wrapping_neg() & self.integer_max(name))
                    }
                    _ => Err(Unknown),
                }
            }
            ExprKind::Bool(value) => Ok(u64::from(*value)),
            ExprKind::Copy(place) if !place.deref && place.projections.is_empty() => {
                constants.get(place.name.as_str()).copied().ok_or(Unknown)
            }
            ExprKind::Not(value) => Ok(u64::from(evaluate(value, Some("bool"))? == 0)),
            ExprKind::Binary { op, left, right } => {
                let name = hint(left)?
                    .or(hint(right)?)
                    .or(expected.filter(|_| !op.is_comparison()))
                    .unwrap_or("u32");
                let left = evaluate(left, Some(name))?;
                let right_bits = evaluate(right, Some(name))?;
                if matches!(op, BinaryOp::Divide)
                    && right_bits == 0
                    && crate::lexer::INTEGER_TYPES.contains(&name)
                {
                    return Err(DivisionByZero(right.span));
                }
                if crate::lexer::INTEGER_TYPES.contains(&name) {
                    let max = self.integer_max(name);
                    let overflow = match op {
                        BinaryOp::Add => left.checked_add(right_bits).is_none_or(|v| v > max),
                        BinaryOp::Subtract => left < right_bits,
                        BinaryOp::Multiply => left.checked_mul(right_bits).is_none_or(|v| v > max),
                        _ => false,
                    };
                    if overflow {
                        return Err(ConstantError::Overflow(expr.span));
                    }
                }
                compile_time_binary(*op, name, left, right_bits, self.integer_max(name))
                    .ok_or(Unknown)
            }
            ExprKind::Conditional {
                condition, yes, no, ..
            } => {
                let selected = if evaluate(condition, Some("bool"))? != 0 {
                    yes
                } else {
                    no
                };
                let ty = match expected {
                    Some(name) => Some(name),
                    None => hint(expr)?,
                };
                evaluate(selected, ty)
            }
            ExprKind::Call { name, args, .. } => {
                let operation = self.intrinsic(file, name).ok_or(Unknown)?;
                if !operation.comptime_u32() {
                    return Err(Unknown);
                }
                let [left, right] = args.as_slice() else {
                    return Err(Unknown);
                };
                let left = evaluate(left, Some("u32"))? as u32;
                let right = evaluate(right, Some("u32"))? as u32;
                Ok(match operation.operator {
                    ScalarOperator::Less => u64::from(left < right),
                    ScalarOperator::Add => u64::from(left.wrapping_add(right)),
                    _ => unreachable!(),
                })
            }
            _ => Err(Unknown),
        }
    }

    pub fn intrinsic(&self, file: usize, name: &str) -> Option<Intrinsic> {
        intrinsic(name, self.is_standard(file))
    }

    pub fn scalar_bits(&self, file: usize, name: &str) -> Option<ScalarBits> {
        if !self.is_standard(file) {
            return None;
        }
        match name {
            "primitive_pack_scalar" => Some(ScalarBits::Pack),
            "primitive_unpack_scalar" => Some(ScalarBits::Unpack),
            _ => None,
        }
    }

    pub fn is_standard(&self, file: usize) -> bool {
        file >= self.standard_start
    }
}

fn compile_time_binary(op: BinaryOp, name: &str, left: u64, right: u64, mask: u64) -> Option<u64> {
    match name {
        "f32" => {
            let left = f32::from_bits(left as u32);
            let right = f32::from_bits(right as u32);
            Some(match op {
                BinaryOp::Add => u64::from((left + right).to_bits()),
                BinaryOp::Subtract => u64::from((left - right).to_bits()),
                BinaryOp::Multiply => u64::from((left * right).to_bits()),
                BinaryOp::Divide => u64::from((left / right).to_bits()),
                BinaryOp::Equal => u64::from(left == right),
                BinaryOp::NotEqual => u64::from(left != right),
                BinaryOp::Less => u64::from(left < right),
                BinaryOp::LessEqual => u64::from(left <= right),
                BinaryOp::Greater => u64::from(left > right),
                BinaryOp::GreaterEqual => u64::from(left >= right),
                BinaryOp::MatrixMultiply => return None,
            })
        }
        "f64" => {
            let left = f64::from_bits(left);
            let right = f64::from_bits(right);
            Some(match op {
                BinaryOp::Add => (left + right).to_bits(),
                BinaryOp::Subtract => (left - right).to_bits(),
                BinaryOp::Multiply => (left * right).to_bits(),
                BinaryOp::Divide => (left / right).to_bits(),
                BinaryOp::Equal => u64::from(left == right),
                BinaryOp::NotEqual => u64::from(left != right),
                BinaryOp::Less => u64::from(left < right),
                BinaryOp::LessEqual => u64::from(left <= right),
                BinaryOp::Greater => u64::from(left > right),
                BinaryOp::GreaterEqual => u64::from(left >= right),
                BinaryOp::MatrixMultiply => return None,
            })
        }
        "bool" => Some(match op {
            BinaryOp::Equal => u64::from(left == right),
            BinaryOp::NotEqual => u64::from(left != right),
            _ => return None,
        }),
        "u8" | "u16" | "u32" | "u64" | "usize" => {
            let (left, right) = (left & mask, right & mask);
            Some(match op {
                BinaryOp::Add => left.wrapping_add(right) & mask,
                BinaryOp::Subtract => left.wrapping_sub(right) & mask,
                BinaryOp::Multiply => left.wrapping_mul(right) & mask,
                BinaryOp::Divide => left.checked_div(right)?,
                BinaryOp::Equal => u64::from(left == right),
                BinaryOp::NotEqual => u64::from(left != right),
                BinaryOp::Less => u64::from(left < right),
                BinaryOp::LessEqual => u64::from(left <= right),
                BinaryOp::Greater => u64::from(left > right),
                BinaryOp::GreaterEqual => u64::from(left >= right),
                BinaryOp::MatrixMultiply => return None,
            })
        }
        _ => None,
    }
}
