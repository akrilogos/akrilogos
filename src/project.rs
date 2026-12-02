use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::{
    ast::{Function, Import, Program},
    checker::{check_functions, intrinsic},
    codegen::compile_functions,
    diagnostics::{Diagnostic, Diagnostics, Span},
    parse_source, CheckOptions, CompileMode,
};

/// A root source file and the modules declared by its sources.
pub struct Project {
    files: Vec<SourceFile>,
    diagnostics: Diagnostics,
}

struct SourceFile {
    path: PathBuf,
    canonical: PathBuf,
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
        };
        project.load_file(root.to_owned(), canonical, source, directory, None);
        Ok(project)
    }

    fn load_file(
        &mut self,
        path: PathBuf,
        canonical: PathBuf,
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
                    .any(|ancestor| self.files[ancestor].canonical == canonical)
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
                    let child = self.load_file(path, canonical, source, &stem, Some(file));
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

    fn import_target(
        &self,
        caller: usize,
        import: &Import,
        functions: &Functions<'_>,
    ) -> Result<usize, String> {
        let mut file = if import.from_root { 0 } else { caller };
        for name in &import.modules {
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
            self.files.iter().map(|file| &file.program),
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
            if intrinsic(&import.name).is_some() || functions.find(file, &import.name).is_some() {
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
            check_functions(&functions, &CheckOptions::default(), &mut diagnostics);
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
        !self.files[0].program.modules.is_empty()
    }

    pub fn contains_source(&self, canonical: &Path) -> bool {
        self.files.iter().any(|file| file.canonical == canonical)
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

/// Function definitions and the call names available in each source module.
pub(crate) struct Functions<'a> {
    pub definitions: Vec<&'a Function>,
    scopes: Vec<BTreeMap<&'a str, usize>>,
}

impl<'a> Functions<'a> {
    fn new(programs: impl IntoIterator<Item = &'a Program>, diagnostics: &mut Diagnostics) -> Self {
        let mut definitions = Vec::new();
        let mut scopes = Vec::new();
        for program in programs {
            let mut scope = BTreeMap::new();
            for function in &program.functions {
                let name = function.name.as_str();
                if scope.contains_key(name) || intrinsic(name).is_some() {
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
        Self {
            definitions,
            scopes,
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
        Self::new([program], diagnostics)
    }

    pub fn find(&self, file: usize, name: &str) -> Option<usize> {
        self.scopes[file].get(name).copied()
    }
}
