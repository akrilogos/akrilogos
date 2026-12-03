use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::{
    ast::{Function, Import, Program},
    checker::{check_functions, intrinsic, Intrinsic},
    codegen::compile_functions,
    diagnostics::{Diagnostic, Diagnostics, Span},
    parse_source, CheckOptions, CompileMode,
};

/// A root source file and the modules declared by its sources.
pub struct Project {
    files: Vec<SourceFile>,
    diagnostics: Diagnostics,
    standard_modules: BTreeMap<String, usize>,
}

struct SourceFile {
    path: PathBuf,
    canonical: Option<PathBuf>,
    source: String,
    program: Program,
    parent: Option<usize>,
    children: BTreeMap<String, ChildModule>,
}

struct ChildModule {
    file: usize,
    public: bool,
}

impl Project {
    pub fn load(root: &Path) -> io::Result<Self> {
        let canonical = root.canonicalize()?;
        let source = fs::read_to_string(&canonical)?;
        let directory = root.parent().unwrap_or(Path::new(""));
        let mut project = Self {
            files: Vec::new(),
            diagnostics: Diagnostics::default(),
            standard_modules: BTreeMap::new(),
        };
        project.load_file(root.to_owned(), Some(canonical), source, directory, None);
        project.load_standard_modules();
        Ok(project)
    }

    fn load_file(
        &mut self,
        path: PathBuf,
        canonical: Option<PathBuf>,
        source: String,
        directory: &Path,
        parent: Option<usize>,
    ) -> usize {
        let file = self.files.len();
        let mut diagnostics = Diagnostics::default();
        let program = parse_source(&source, file, &mut diagnostics);
        let parsed = diagnostics.is_empty();
        self.diagnostics.items.extend(diagnostics.items);
        self.files.push(SourceFile {
            path,
            canonical,
            source,
            program,
            parent,
            children: BTreeMap::new(),
        });

        if parsed {
            self.load_children(file, directory);
        }
        file
    }

    fn load_children(&mut self, file: usize, directory: &Path) {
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
            let input = path.canonicalize().and_then(|canonical| {
                if self
                    .ancestors(file)
                    .any(|ancestor| self.files[ancestor].canonical.as_ref() == Some(&canonical))
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "module file refers to an ancestor source",
                    ));
                }
                let source = fs::read_to_string(&canonical)?;
                Ok((canonical, source))
            });
            match input {
                Ok((canonical, source)) => {
                    let child = self.load_file(path, Some(canonical), source, &stem, Some(file));
                    self.files[file].children.insert(
                        module.name,
                        ChildModule {
                            file: child,
                            public: module.public,
                        },
                    );
                }
                Err(error) => self.diagnostics.push(Diagnostic::error(
                    module.span,
                    "N001",
                    format!(
                        "cannot load module `{}` from `{}.ak`: {error}",
                        module.name, module.name
                    ),
                )),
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

    fn load_standard_modules(&mut self) {
        let mut requested = BTreeSet::new();
        for (file, source) in self.files.iter().enumerate() {
            for import in &source.program.imports {
                if let [_, name, ..] = import.modules.as_slice() {
                    if self.is_standard_import(file, import) {
                        requested.insert(name.clone());
                    }
                }
            }
        }
        for name in requested {
            let Some(module) = standard_module(&name) else {
                continue;
            };
            let path = Path::new("<stdlib>").join(&name).with_extension("ak");
            let file = self.load_file(path, None, module.source.into(), Path::new(""), None);
            self.standard_modules.insert(name, file);
        }
    }

    fn import_target(
        &self,
        caller: usize,
        import: &Import,
        functions: &Functions<'_>,
    ) -> Result<usize, String> {
        let (mut file, modules) = if self.is_standard_import(caller, import) {
            let [_, name, rest @ ..] = import.modules.as_slice() else {
                return Err("expected a standard library module after `std`".into());
            };
            let file = self
                .standard_modules
                .get(name)
                .copied()
                .ok_or_else(|| format!("unknown standard library module `{name}`"))?;
            (file, rest)
        } else {
            (
                if import.from_root { 0 } else { caller },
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
        let index = functions
            .find(file, &import.name)
            .ok_or_else(|| format!("unknown function `{}`", import.name))?;
        if !functions.definitions[index].public {
            return Err(format!("function `{}` is private", import.name));
        }
        Ok(index)
    }

    fn checked_functions(&self) -> Result<Functions<'_>, Diagnostics> {
        let mut diagnostics = self.diagnostics.clone();
        if !diagnostics.is_empty() {
            diagnostics.sort();
            return Err(diagnostics);
        }

        let mut functions = Functions::new(
            self.files
                .iter()
                .map(|file| (&file.program, file.canonical.is_none())),
            &mut diagnostics,
        );
        let declaration_errors = diagnostics.items.len();
        // Resolve against declarations before adding any imports to the scopes.
        let mut imports = Vec::new();
        for (file, source) in self.files.iter().enumerate() {
            for import in &source.program.imports {
                match self.import_target(file, import, &functions) {
                    Ok(index) => imports.push((file, import, index)),
                    Err(message) => {
                        diagnostics.push(Diagnostic::error(import.span, "N001", message))
                    }
                }
            }
        }
        for (file, import, index) in imports {
            if functions.intrinsic(file, &import.name).is_some()
                || functions.find(file, &import.name).is_some()
            {
                diagnostics.push(Diagnostic::error(
                    import.span,
                    "N001",
                    format!("duplicate function name `{}` in this module", import.name),
                ));
            } else {
                functions.scopes[file].insert(&import.name, index);
            }
        }
        if diagnostics.items.len() == declaration_errors {
            let mut options = CheckOptions::default();
            if self.standard_modules.contains_key("bytes")
                || self.standard_modules.contains_key("io")
            {
                options
                    .resource_types
                    .extend(["Allocator", "ByteBuffer"].map(String::from));
            }
            check_functions(&functions, &options, &mut diagnostics);
        }
        if diagnostics.is_empty() {
            Ok(functions)
        } else {
            diagnostics.sort();
            Err(diagnostics)
        }
    }

    pub fn check(&self) -> Diagnostics {
        self.checked_functions().err().unwrap_or_default()
    }

    pub fn compile(&self, mode: CompileMode) -> Result<String, Diagnostics> {
        compile_functions(&self.checked_functions()?, mode)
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

    /// C sources needed to link a native executable using the imported standard modules.
    pub fn native_sources(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        self.standard_modules
            .keys()
            .filter_map(|name| standard_module(name)?.native_source)
            .collect::<BTreeSet<_>>()
            .into_iter()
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
        Ok(diagnostics.report_sources(&sources))
    }
}

struct StandardModule {
    source: &'static str,
    native_source: Option<(&'static str, &'static str)>,
}

fn standard_module(name: &str) -> Option<StandardModule> {
    const RUNTIME: Option<(&str, &str)> = Some(("std-io.c", include_str!("../stdlib/io.c")));
    let (source, native_source) = match name {
        "ascii" => (include_str!("../stdlib/ascii.ak"), None),
        "io" => (include_str!("../stdlib/io.ak"), RUNTIME),
        "bytes" => (include_str!("../stdlib/bytes.ak"), RUNTIME),
        "mem" => (include_str!("../stdlib/mem.ak"), None),
        "num" => (include_str!("../stdlib/num.ak"), None),
        _ => return None,
    };
    Some(StandardModule {
        source,
        native_source,
    })
}

/// Function definitions and the call names available in each source module.
pub(crate) struct Functions<'a> {
    pub definitions: Vec<&'a Function>,
    scopes: Vec<BTreeMap<&'a str, usize>>,
    standard_start: usize,
}

impl<'a> Functions<'a> {
    fn new(
        programs: impl IntoIterator<Item = (&'a Program, bool)>,
        diagnostics: &mut Diagnostics,
    ) -> Self {
        let mut definitions = Vec::new();
        let mut scopes = Vec::new();
        let mut standard_start = None;
        for (program, standard) in programs {
            if standard {
                standard_start.get_or_insert(scopes.len());
            }
            let mut scope = BTreeMap::new();
            for function in &program.functions {
                let name = function.name.as_str();
                if scope.contains_key(name) || intrinsic(name, standard).is_some() {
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
        }
        let standard_start = standard_start.unwrap_or(scopes.len());
        Self {
            definitions,
            scopes,
            standard_start,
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
        Self::new([(program, false)], diagnostics)
    }

    pub fn find(&self, file: usize, name: &str) -> Option<usize> {
        self.scopes[file].get(name).copied()
    }

    pub fn intrinsic(&self, file: usize, name: &str) -> Option<Intrinsic> {
        intrinsic(name, self.is_standard(file))
    }

    pub fn is_standard(&self, file: usize) -> bool {
        file >= self.standard_start
    }
}
