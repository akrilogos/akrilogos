use std::collections::{BTreeMap, BTreeSet};

use crate::{
    ast::*,
    diagnostics::{Diagnostic, Diagnostics, Span},
    incremental::{key, Interfaces, Key, TaskKind},
    lexer::{integer_value, FLOAT_TYPES, INTEGER_TYPES},
    project::Functions,
    IncrementalCache,
};

mod concurrency;
pub(crate) mod liveness;

use concurrency::{Capability, ThreadEntry};

use liveness::Liveness;

#[derive(Clone, Debug)]
pub struct CheckOptions {
    pub usize_bits: UsizeWidth,
    pub resource_types: BTreeSet<String>,
}

#[derive(Clone, Copy, Debug)]
pub enum UsizeWidth {
    Bits16,
    Bits32,
    Bits64,
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            usize_bits: match usize::BITS {
                16 => UsizeWidth::Bits16,
                32 => UsizeWidth::Bits32,
                _ => UsizeWidth::Bits64,
            },
            resource_types: BTreeSet::new(),
        }
    }
}

const EFFECTS: &[&str] = &[
    "allocate",
    "block",
    "foreign",
    "io",
    "nondeterministic",
    "release",
    "spawn",
    "sync",
];

pub(crate) fn thread_entry_type(name: &str) -> bool {
    name == "CBufferCallback" || ThreadEntry::named(name).is_some()
}

pub(crate) fn buffer_callback(function: &Function) -> bool {
    matches!((&function.formals[..], &function.params[..]),
        ([Formal::Lifetime(region)], [buffer, argument, context])
        if function.body.is_some() && !function.kind.is_task() && function.effects.is_empty()
        && !function.params.iter().any(|p| p.comptime)
        && matches!(&buffer.ty, Type::ByteView { lifetime } if lifetime == region)
        && argument.ty == plain("u32") && context.ty == plain("u64")
        && function.result == plain("u32"))
}

fn worker_entry(function: &Function) -> Option<Type> {
    if buffer_callback(function) {
        return Some(plain("CBufferCallback"));
    }
    ThreadEntry::for_function(function).map(|entry| plain(entry.name))
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct LoanId(Span);

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Origin {
    Param(String),
    Local {
        loan: LoanId,
        binding: String,
        mutable: bool,
    },
}

#[derive(Clone)]
struct Value {
    ty: Type,
    origins: BTreeSet<Origin>,
    comptime: bool,
}

impl Value {
    fn new(ty: Type) -> Self {
        Self {
            ty,
            origins: BTreeSet::new(),
            comptime: false,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct Binding {
    declaration: Span,
    ty: Type,
    mutable: bool,
    comptime: bool,
    depth: usize,
    moved: bool,
    task_origin: Option<Span>,
    task_advanced: bool,
    task_may_advance: bool,
    origins: BTreeSet<Origin>,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Env {
    bindings: BTreeMap<String, Binding>,
    regions: BTreeMap<String, usize>,
    depth: usize,
    operand_origins: BTreeMap<Origin, Span>,
    owned_operands: usize,
    indexed_views: BTreeSet<String>,
}

#[derive(Default)]
struct Flow {
    next: Option<Env>,
    breaks: Option<Env>,
    continues: Option<Env>,
}

enum StatementFlow {
    Next,
    Branch(Flow),
}

enum BorrowLifetime<'a> {
    Named(&'a str),
    Temporary(&'a str),
}

fn plain(name: &str) -> Type {
    Type::Plain(name.into())
}

fn task_type(function: &Function, output: Type) -> Type {
    Type::Task {
        kind: function.kind.clone(),
        output: Box::new(output),
        effects: function.effects.clone(),
    }
}

fn task_scalar(name: &str) -> bool {
    name == "unit" || scalar(name)
}

fn scalar(name: &str) -> bool {
    name == "bool" || INTEGER_TYPES.contains(&name) || FLOAT_TYPES.contains(&name)
}

pub(crate) fn native_handle(ty: &TypeName) -> bool {
    ty.name == "Native" && ty.args.len() == 1
}

fn resource_type(options: &CheckOptions, ty: &TypeName, copy: impl Fn(&str) -> bool) -> bool {
    let arity = match ty.name.as_str() {
        "ArrayList" | "StringHashMap" | "HashSet" | "Deque" | "BinaryHeap" => 1,
        "HashMap" => 2,
        _ => 0,
    };
    native_handle(ty)
        || options.resource_types.contains(&ty.name)
            && ty.args.len() == arity
            && ty.args.iter().all(|arg| copy(arg))
}

pub fn check(program: &Program, diagnostics: &mut Diagnostics) {
    check_with_options(program, &CheckOptions::default(), diagnostics);
}

pub fn check_with_options(
    program: &Program,
    options: &CheckOptions,
    diagnostics: &mut Diagnostics,
) {
    let functions = Functions::single(program, diagnostics);
    check_functions(&functions, options, diagnostics, None);
}

// Token offsets within each function survive whitespace and comment edits.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct InferredTypes {
    pub calls: BTreeMap<usize, Vec<TypeName>>,
    pub integers: BTreeMap<usize, String>,
    pub task_operations: BTreeSet<usize>,
}

pub(crate) fn check_functions(
    functions: &Functions<'_>,
    options: &CheckOptions,
    diagnostics: &mut Diagnostics,
    mut incremental: Option<(&mut IncrementalCache, &[Option<Key>], Interfaces)>,
) -> Vec<InferredTypes> {
    let mut inferred_types = Vec::with_capacity(functions.definitions.len());
    for decl in &functions.enums {
        if scalar(&decl.name)
            || matches!(decl.name.as_str(), "Str" | "Native")
            || thread_entry_type(&decl.name)
            || task_capability(&decl.name)
            || options.resource_types.contains(&decl.name)
        {
            diagnostics.push(Diagnostic::error(
                decl.span,
                "N001",
                format!("type `{}` is already defined", decl.name),
            ));
        }
        let mut names = BTreeSet::new();
        for variant in &decl.variants {
            if !names.insert(&variant.name) {
                diagnostics.push(Diagnostic::error(
                    variant.span,
                    "N001",
                    format!("duplicate variant `{}`", variant.name),
                ));
            }
            if variant.payload.iter().any(|ty| match ty {
                Type::Plain(name) => !scalar(name),
                Type::Own(name) => {
                    !resource_type(options, name, |arg| arg == "unit" || scalar(arg))
                }
                _ => true,
            }) {
                diagnostics.push(Diagnostic::error(
                    variant.span,
                    "T001",
                    "enum payloads require a scalar or a concrete owned resource type",
                ));
            }
        }
    }
    let mut foreign_symbols = BTreeSet::new();
    let context = incremental
        .as_ref()
        .map(|_| key((options.usize_bits as u8, &options.resource_types)));
    for (index, &function) in functions.definitions.iter().enumerate() {
        if matches!(function.abi, Abi::C | Abi::System | Abi::SystemVararg)
            && !foreign_symbols.insert(&function.name)
        {
            diagnostics.push(Diagnostic::error(
                function.span,
                "C002",
                format!("duplicate C symbol `{}`", function.name),
            ));
        }
        let mut check = || {
            let before = diagnostics.items.len();
            let mut checker = FunctionCheck {
                function,
                functions,
                options,
                diagnostics,
                liveness: Liveness::default(),
                in_unsafe: false,
                inferred_types: InferredTypes::default(),
                iterations: Vec::new(),
                constants: BTreeMap::new(),
            };
            checker.run();
            (checker.inferred_types, before == diagnostics.items.len())
        };
        if let Some((cache, inputs, interfaces)) = &mut incremental {
            if let Some(body) = inputs[index] {
                let file = function.span.file;
                inferred_types.push(cache.task(
                    TaskKind::Check(index),
                    (functions.module_key(file), body, context),
                    functions,
                    interfaces,
                    check,
                ));
                continue;
            }
            cache.recomputed(TaskKind::Check(index));
            cache.trace_function_check(function, false, || "no function cache key".into());
        }
        inferred_types.push(check().0);
    }
    inferred_types
}

struct FunctionCheck<'a> {
    function: &'a Function,
    functions: &'a Functions<'a>,
    options: &'a CheckOptions,
    diagnostics: &'a mut Diagnostics,
    liveness: Liveness<'a>,
    in_unsafe: bool,
    inferred_types: InferredTypes,
    iterations: Vec<u32>,
    constants: BTreeMap<String, u64>,
}

impl FunctionCheck<'_> {
    fn constant_condition(&self, condition: &Expr) -> Option<bool> {
        self.functions
            .compile_time_value(self.function.span.file, &self.constants, condition)
            .map(|value| value != 0)
    }

    fn resolve_type(&self, ty: &Type) -> Type {
        self.functions.resolve_type(self.function.span.file, ty)
    }

    fn error(&mut self, span: Span, code: &'static str, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(span, code, message));
    }

    fn lifetime_param(&self, name: &str) -> bool {
        self.function
            .formals
            .iter()
            .any(|formal| matches!(formal, Formal::Lifetime(lifetime) if lifetime == name))
    }

    fn visible_lifetime(&self, env: &Env, name: &str) -> bool {
        self.lifetime_param(name) || env.regions.contains_key(name)
    }

    fn type_parameter_bound(&self, name: &str) -> Option<&str> {
        self.function
            .formals
            .iter()
            .find_map(|formal| match formal {
                Formal::Type {
                    name: parameter,
                    bound,
                } if parameter == name => Some(bound.as_str()),
                _ => None,
            })
    }

    fn copy_type(&self, name: &str) -> bool {
        name == "unit" || scalar(name) || self.type_parameter_bound(name) == Some("Copy")
    }

    fn copy_value_type(&self, name: &str) -> bool {
        name == "Str" || self.copy_type(name)
    }

    fn resource_type(&self, ty: &TypeName) -> bool {
        resource_type(self.options, ty, |arg| self.copy_type(arg))
    }

    fn concurrency_bound(&self, capability: Capability, actual: &TypeName) -> Result<(), String> {
        let name = &actual.name;
        let known = self.resource_type(actual)
            || (actual.args.is_empty()
                && (self.copy_value_type(name)
                    || thread_entry_type(name)
                    || task_capability(name)
                    || self.type_parameter_bound(name).is_some()
                    || self
                        .functions
                        .find_enum(self.function.span.file, name)
                        .is_some()));
        if !known {
            return Err(format!("unknown type `{actual}`"));
        }
        capability.check_target(self.functions, self.function, actual)
    }

    fn owns_resources(&self, ty: &Type) -> bool {
        match ty {
            Type::Own(_) => true,
            Type::Enum { id, .. } => self.functions.enums[*id].owns_resources(),
            _ => false,
        }
    }

    fn check_type(&mut self, env: &Env, ty: &Type, span: Span) -> bool {
        if let Some(lifetime) = ty.lifetime() {
            if !self.visible_lifetime(env, lifetime) {
                self.error(span, "B001", format!("unknown lifetime `'{lifetime}`"));
                return false;
            }
        }
        let valid = match ty {
            Type::Plain(name) => {
                thread_entry_type(name)
                    || task_capability(name)
                    || self.copy_value_type(name)
                    || self
                        .functions
                        .find_enum(self.function.span.file, name)
                        .is_some()
            }
            Type::Enum { .. } | Type::ByteView { .. } => true,
            Type::Task { .. } => false,
            Type::TaskStep { kind, output } => {
                (matches!(&**output, Type::Plain(name) if self.copy_type(name))
                    || matches!(self.resolve_type(output), Type::Enum { id, .. }
                        if !self.functions.enums[id].owns_resources()))
                    && !matches!(kind, TaskStepKind::Coroutine(item) if !task_scalar(item))
            }
            Type::Own(name) => self.resource_type(name),
            Type::Ref { target, .. } => {
                (target.args.is_empty()
                    && (self.copy_value_type(&target.name)
                        || self
                            .type_parameter_bound(&target.name)
                            .and_then(Capability::from_bound)
                            .is_some()))
                    || self.resource_type(target)
            }
        };
        if !valid {
            self.error(span, "N001", format!("unknown type {ty}"));
        }
        valid
    }

    fn run(&mut self) {
        let function = self.function;
        let mut env = Env::default();
        let mut lifetimes = BTreeSet::new();
        let mut types = BTreeSet::new();
        let start_errors = self.diagnostics.items.len();
        if function.kind.is_task() {
            let valid_type = |ty: &Type| {
                matches!(self.resolve_type(ty), Type::Enum { id, .. } if !self.functions.enums[id].owns_resources())
                    || matches!(ty, Type::Plain(name) if self.copy_type(name))
            };
            if function
                .formals
                .iter()
                .any(|formal| matches!(formal, Formal::Lifetime(_)))
                || function.params.iter().any(|param| {
                    param.comptime
                        || !(valid_type(&param.ty)
                            || matches!(&param.ty, Type::Plain(name) if task_capability(name)))
                })
                || !valid_type(&function.result)
                || matches!(&function.kind, FunctionKind::Coroutine(item, input) if !task_scalar(item) || !task_scalar(input))
            {
                self.error(
                    function.span,
                    "T005",
                    "task signatures require scalar, enum, or Copy type parameters and results, with a concrete scalar yield type",
                );
            }
        }
        for formal in &function.formals {
            match formal {
                Formal::Lifetime(name) if !lifetimes.insert(name) => self.error(
                    function.span,
                    "N001",
                    format!("duplicate lifetime `'{name}`"),
                ),
                Formal::Type { name, bound } => {
                    if scalar(name)
                        || matches!(name.as_str(), "Str" | "Native")
                        || thread_entry_type(name)
                        || task_capability(name)
                        || self.options.resource_types.contains(name)
                        || self.functions.find_enum(function.span.file, name).is_some()
                        || !types.insert(name)
                    {
                        self.error(function.span, "N001", format!("duplicate type `{name}`"));
                    }
                    if bound != "Copy" && Capability::from_bound(bound).is_none() {
                        self.error(
                            function.span,
                            "T001",
                            "expected a `Copy`, `Send`, or `Sync` bound",
                        );
                    }
                }
                _ => {}
            }
        }
        for param in &function.params {
            self.check_type(&env, &param.ty, param.span);
            if param.comptime && !matches!(&param.ty, Type::Plain(name) if scalar(name)) {
                self.error(
                    param.span,
                    "T002",
                    "comptime parameters require a scalar type",
                );
            }
            if env.bindings.contains_key(&param.name) {
                self.error(
                    param.span,
                    "N001",
                    format!("duplicate binding `{}`", param.name),
                );
                continue;
            }
            let ty = self.resolve_type(&param.ty);
            let mut value = Value::new(ty.clone());
            if param.ty.lifetime().is_some() {
                value.origins.insert(Origin::Param(param.name.clone()));
            }
            Self::bind(
                &mut env,
                &param.name,
                ty,
                false,
                param.comptime,
                Some(value),
                param.span,
            );
        }
        self.check_type(&env, &function.result, function.span);
        let origins_valid = match &function.result {
            Type::Ref {
                lifetime, mutable, ..
            } => {
                let mut after = 0;
                !function.origins.is_empty() && function.origins.iter().all(|origin| {
                    let Some(index) = function.params[after..].iter().position(|param| {
                        &param.name == origin && matches!(&param.ty, Type::Ref { lifetime: param_lifetime, mutable: param_mutable, .. } if param_lifetime == lifetime && param_mutable == mutable)
                    }) else { return false; };
                    after += index + 1;
                    true
                })
            }
            _ => function.origins.is_empty(),
        };
        if matches!(function.result, Type::ByteView { .. }) {
            self.error(
                function.span,
                "B001",
                "a function cannot return a byte view",
            );
        } else if !origins_valid {
            self.error(function.span, "B001", "invalid return reference origins");
        }
        if function
            .effects
            .iter()
            .any(|effect| !EFFECTS.contains(&effect.as_str()))
            || function.effects.windows(2).any(|pair| pair[0] >= pair[1])
        {
            self.error(
                function.span,
                "E001",
                "effects must be known, sorted, and unique",
            );
        }
        let Some(body) = &function.body else {
            self.check_foreign_signature();
            return;
        };
        if self.diagnostics.items.len() != start_errors {
            return;
        }
        self.liveness = Liveness::analyze(body, self.functions, function.span.file);
        let flow = self.block(body, env, 0, None, true);
        if let Some(env) = flow.next {
            let end = Self::block_end(body);
            self.check_exit(&env, 0, end, false);
            self.error(end, "T003", "function can exit without an explicit return");
        }
    }

    fn check_foreign_signature(&mut self) {
        fn c_scalar(ty: &Type) -> bool {
            matches!(ty, Type::Plain(name) if matches!(name.as_str(), "u32" | "u64" | "usize" | "f32" | "f64"))
        }

        let function = self.function;
        if matches!(function.abi, Abi::Builtin | Abi::System | Abi::SystemVararg) {
            if !self.functions.is_standard(function.span.file) {
                self.error(
                    function.span,
                    "C002",
                    "builtins and system declarations are private to the bundled standard library",
                );
            }
            if function.abi == Abi::Builtin {
                return;
            }
            if function.abi == Abi::SystemVararg && function.params.len() < 2 {
                self.error(
                    function.span,
                    "C002",
                    "a variadic system declaration requires fixed and trailing arguments",
                );
            }
        }
        if !function.effects.iter().any(|effect| effect == "foreign") {
            self.error(
                function.span,
                "E001",
                "a C declaration requires the `foreign` effect",
            );
        }
        if function.name.starts_with("ak_task_runtime_") {
            self.error(
                function.span,
                "C002",
                "C symbol prefix `ak_task_runtime_` is reserved",
            );
        }
        if function.name == "main" {
            self.error(
                function.span,
                "C002",
                "`main` is reserved for the native entry point",
            );
        }
        let standard = self.functions.is_standard(function.span.file);
        if !standard
            && function
                .formals
                .iter()
                .any(|formal| matches!(formal, Formal::Type { .. }))
        {
            self.error(
                function.span,
                "C002",
                "C declarations cannot have type parameters",
            );
        }
        // Standard resources retain their private slot ABI.
        for param in &function.params {
            let byte_ref = matches!(&param.ty, Type::Ref { mutable: false, target, .. } if target.name == "u8" && target.args.is_empty());
            let extension = function.abi == Abi::C
                && match &param.ty {
                    Type::Own(name) | Type::Ref { target: name, .. } => native_handle(name),
                    Type::ByteView { .. } => true,
                    Type::Plain(name) => matches!(name.as_str(), "Str" | "CBufferCallback"),
                    _ => false,
                };
            let resource = standard
                && match &param.ty {
                    Type::Own(name) | Type::Ref { target: name, .. } => self.resource_type(name),
                    Type::Plain(_)
                    | Type::Enum { .. }
                    | Type::ByteView { .. }
                    | Type::Task { .. }
                    | Type::TaskStep { .. } => false,
                };
            let scalar_output = (standard || function.abi == Abi::C)
                && matches!(&param.ty, Type::Ref { mutable: true, target, .. } if matches!(target.name.as_str(), "u32" | "u64") && target.args.is_empty());
            let thread_entry = standard
                && matches!(&param.ty, Type::Plain(name)
                    if ThreadEntry::named(name).is_some_and(|entry|
                        entry.native_functions.contains(&function.name.as_str())));
            if param.comptime
                || !(c_scalar(&param.ty)
                    || byte_ref
                    || extension
                    || resource
                    || scalar_output
                    || thread_entry)
            {
                self.error(
                    param.span,
                    "C002",
                    "unsupported C parameter (expected runtime scalar, byte reference, integer output, Str, mutable byte view, Native handle or CBufferCallback)",
                );
            }
        }
        let owned_result = matches!(&function.result, Type::Own(name) if (standard && self.resource_type(name)) || native_handle(name));
        if !(c_scalar(&function.result) || function.result == plain("unit") || owned_result) {
            self.error(
                function.span,
                "C002",
                "C results require u32, u64, usize, f32, f64, own Native[Tag], or unit",
            );
        }
    }

    fn bind(
        env: &mut Env,
        name: &str,
        ty: Type,
        mutable: bool,
        comptime: bool,
        value: Option<Value>,
        declaration: Span,
    ) {
        env.bindings.insert(
            name.into(),
            Binding {
                declaration,
                ty,
                mutable,
                comptime,
                depth: env.depth,
                moved: value.is_none(),
                task_origin: None,
                task_advanced: false,
                task_may_advance: false,
                origins: value.map_or_else(BTreeSet::new, |value| value.origins),
            },
        );
    }

    fn require(&mut self, value: &Value, expected: &Type, span: Span) -> bool {
        if &value.ty == expected {
            return true;
        }
        let rule = match (value.ty.lifetime(), expected.lifetime()) {
            (Some(actual), Some(expected)) if actual != expected => "B001",
            _ => "T001",
        };
        self.error(
            span,
            rule,
            format!("expected {expected}, found {}", value.ty),
        );
        false
    }

    fn block_end(block: &Block) -> Span {
        Span {
            start: block.span.end - 1,
            ..block.span
        }
    }

    fn check_return(
        &mut self,
        env: &mut Env,
        value: &Expr,
        span: Span,
        reachable: bool,
        allocation_failure: bool,
    ) {
        let expected = self.resolve_type(&self.function.result);
        if let Some(info) = self.expr_expected(env, value, reachable, Some(&expected)) {
            if matches!(info.ty, Type::ByteView { .. }) {
            self.error(value.span, "B001", "a byte view cannot be returned");
        } else if self.require(&info, &expected, value.span) && matches!(info.ty, Type::Ref { .. }) &&
            (info.origins.is_empty() || info.origins.iter().any(|origin| !matches!(origin, Origin::Param(name) if self.function.origins.contains(name)))) {
            self.error(value.span, "B001", "returned reference has an undeclared origin");
        }
        }
        if reachable {
            self.check_exit(env, 0, span, allocation_failure);
        }
    }

    fn check_exit(&mut self, env: &Env, depth: usize, span: Span, allocation_failure: bool) {
        for (name, binding) in &env.bindings {
            if binding.depth < depth {
                continue;
            }
            if let Some(origin) = binding.task_origin {
                if !allocation_failure && !binding.task_advanced {
                    let mut diagnostic = Diagnostic::error(
                        origin,
                        "T006",
                        format!(
                            "task `{name}` may exit its scope without being advanced or cancelled"
                        ),
                    );
                    diagnostic.add_related(span, "scope exits here");
                    self.diagnostics.push(diagnostic);
                }
            }
            if self.owns_resources(&binding.ty) && !binding.moved {
                let mut diagnostic = Diagnostic::error(
                    span,
                    "O003",
                    format!("resource `{name}` still held at scope exit"),
                );
                diagnostic.add_related(binding.declaration, "resource binding declared here");
                self.diagnostics.push(diagnostic);
            }
        }
    }

    fn leave(env: &mut Env, depth: usize, region: Option<&str>) {
        env.bindings.retain(|_, binding| binding.depth < depth);
        if let Some(region) = region {
            env.regions.remove(region);
        }
        env.depth -= 1;
    }

    fn merge(&mut self, slot: &mut Option<Env>, other: Option<Env>, span: Span, reachable: bool) {
        let Some(other) = other else {
            return;
        };
        let Some(current) = slot.as_mut() else {
            *slot = Some(other);
            return;
        };
        for (name, binding) in &mut current.bindings {
            let incoming = &other.bindings[name];
            if reachable && self.owns_resources(&binding.ty) && binding.moved != incoming.moved {
                self.error(
                    span,
                    "O004",
                    format!("incoming paths disagree on ownership of `{name}`"),
                );
            }
            binding.moved |= incoming.moved;
            binding.task_advanced &= incoming.task_advanced;
            binding.task_may_advance |= incoming.task_may_advance;
            binding.origins.extend(incoming.origins.iter().cloned());
        }
    }

    fn block(
        &mut self,
        block: &Block,
        mut env: Env,
        loop_depth: usize,
        region: Option<&str>,
        reachable: bool,
    ) -> Flow {
        env.depth += 1;
        let depth = env.depth;
        if let Some(region) = region {
            env.regions.insert(region.into(), depth);
        }
        let mut flow = Flow::default();
        let mut live = true;
        let end = Self::block_end(block);
        for statement in &block.statements {
            // Straight-line statements update the current environment in place.
            let StatementFlow::Branch(mut result) =
                self.statement(statement, &mut env, loop_depth, reachable && live)
            else {
                continue;
            };
            if live {
                for exit in [&mut result.breaks, &mut result.continues]
                    .into_iter()
                    .flatten()
                {
                    Self::leave(exit, depth, region);
                }
                self.merge(&mut flow.breaks, result.breaks, end, reachable);
                self.merge(&mut flow.continues, result.continues, end, reachable);
            }
            if let Some(next) = result.next {
                env = next;
            } else {
                live = false;
            }
        }
        if live {
            if reachable {
                self.check_exit(&env, depth, end, false);
            }
            Self::leave(&mut env, depth, region);
            flow.next = Some(env);
        }
        flow
    }

    fn statement(
        &mut self,
        stmt: &Stmt,
        env: &mut Env,
        loop_depth: usize,
        reachable: bool,
    ) -> StatementFlow {
        match stmt {
            Stmt::Bind {
                name,
                mutable,
                ty,
                value,
                span,
            } => {
                let annotation = ty
                    .as_ref()
                    .map(|ty| (self.check_type(env, ty, *span), self.resolve_type(ty)));
                let expected = annotation.as_ref().map(|(_, ty)| ty);
                let value_info = self.expr_expected(env, value, reachable, expected);
                let (ty, value_info) = if let Some((valid_type, ty)) = annotation {
                    let info =
                        value_info.filter(|info| valid_type && self.require(info, &ty, value.span));
                    (ty, info)
                } else {
                    let Some(info) = value_info else {
                        return StatementFlow::Next;
                    };
                    (info.ty.clone(), Some(info))
                };
                let task = matches!(ty, Type::Task { .. });
                if *mutable && task {
                    self.error(*span, "T005", "a task must be bound with `let`");
                }
                if env.bindings.contains_key(name) {
                    self.error(*span, "N001", format!("duplicate binding `{name}`"));
                } else if !task || name != "_" {
                    self.check_storage(env, &ty, env.depth, *span);
                    Self::bind(env, name, ty, *mutable, false, value_info, *span);
                    if task {
                        env.bindings.get_mut(name).unwrap().task_origin = Some(value.span);
                    }
                }
            }
            Stmt::Assign { place, value } => {
                let expected = env.bindings.get(&place.name).and_then(|binding| {
                    match (&binding.ty, place.deref) {
                        (Type::Ref { target, .. }, true) if target.args.is_empty() => {
                            Some(plain(&target.name))
                        }
                        (ty, false) => Some(ty.clone()),
                        _ => None,
                    }
                });
                let info = self.expr_expected(env, value, reachable, expected.as_ref());
                self.assign(env, place, info, value.span, reachable);
            }
            Stmt::Return(value, span) => {
                self.check_return(env, value, *span, reachable, false);
                return StatementFlow::Branch(Flow::default());
            }
            Stmt::Yield(value, span) => {
                let expected = match &self.function.kind {
                    FunctionKind::Coroutine(item, _) => plain(item),
                    FunctionKind::Async => plain("unit"),
                    FunctionKind::Sync => {
                        self.error(
                            *span,
                            "T005",
                            "`yield` requires an async or coroutine function",
                        );
                        return StatementFlow::Next;
                    }
                };
                if let Some(info) = self.expr_expected(env, value, reachable, Some(&expected)) {
                    self.require(&info, &expected, value.span);
                }
                self.check_suspension(env, *span, reachable);
            }
            Stmt::Expr(expr) => {
                let ty = plain("unit");
                if let Some(info) = self.expr_expected(env, expr, reachable, Some(&ty)) {
                    if matches!(info.ty, Type::Task { .. }) {
                        if reachable {
                            self.error(expr.span, "T006", "task is never advanced or cancelled");
                        }
                    } else {
                        self.require(&info, &ty, expr.span);
                    }
                }
            }
            Stmt::If { condition, yes, no } => {
                let ty = plain("bool");
                if let Some(info) = self.expr_expected(env, condition, reachable, Some(&ty)) {
                    self.require(&info, &ty, condition.span);
                }
                let selected = self.constant_condition(condition);
                let mut left = self.block(
                    yes,
                    env.clone(),
                    loop_depth,
                    None,
                    reachable && selected != Some(false),
                );
                let right = self.block(
                    no,
                    env.clone(),
                    loop_depth,
                    None,
                    reachable && selected != Some(true),
                );
                if let Some(take_left) = selected {
                    return StatementFlow::Branch(if take_left { left } else { right });
                }
                for (slot, other) in [
                    (&mut left.next, right.next),
                    (&mut left.breaks, right.breaks),
                    (&mut left.continues, right.continues),
                ] {
                    self.merge(slot, other, Self::block_end(no), reachable);
                }
                return StatementFlow::Branch(left);
            }
            Stmt::Match { value, arms, span } => {
                if let ExprKind::Call {
                    name,
                    actuals,
                    args,
                    ..
                } = &value.kind
                {
                    if matches!(ByteViewOp::named(name), Some(ByteViewOp::Split)) {
                        let source = self.split_source(env, actuals, args, value.span, reachable);
                        return StatementFlow::Branch(
                            self.split_arms(env, source, arms, *span, loop_depth, reachable),
                        );
                    }
                }
                let Some(info) = self.expr(env, value, reachable) else {
                    return StatementFlow::Next;
                };
                if let Type::TaskStep { kind, output } = info.ty {
                    let (name, item) = match &kind {
                        TaskStepKind::Poll => ("Poll", plain("unit")),
                        TaskStepKind::Coroutine(item) => ("CoroutineState", plain(item)),
                        TaskStepKind::Timeout => ("Timeout", plain("unit")),
                    };
                    let payload = |ty| (ty != plain("unit")).then_some(ty).into_iter().collect();
                    let mut payloads = [payload(item), payload(*output), Vec::new()].into_iter();
                    let variants: Vec<_> =
                        kind.variants().iter().copied().zip(&mut payloads).collect();
                    return StatementFlow::Branch(
                        self.match_arms(env, name, &variants, arms, *span, loop_depth, reachable),
                    );
                }
                let Type::Enum { id, .. } = info.ty else {
                    self.error(value.span, "T004", "match requires an enum value");
                    return StatementFlow::Next;
                };
                let decl = self.functions.enums[id];
                let variants: Vec<_> = decl
                    .variants
                    .iter()
                    .map(|variant| (variant.name.as_str(), variant.payload.clone()))
                    .collect();
                return StatementFlow::Branch(self.match_arms(
                    env, &decl.name, &variants, arms, *span, loop_depth, reachable,
                ));
            }
            Stmt::Unroll {
                name,
                range,
                body,
                span,
            } => {
                let mut next = Some(env.clone());
                let mut exit = None;
                let end = Self::block_end(body);
                let iterations = range.len();
                for iteration in 0..iterations.max(1) {
                    let Some(mut entry) = next.take() else { break };
                    if entry.bindings.contains_key(name) {
                        self.error(*span, "N001", format!("duplicate binding `{name}`"));
                        return StatementFlow::Next;
                    }
                    let ty = plain("u32");
                    entry.depth += 1;
                    Self::bind(
                        &mut entry,
                        name,
                        ty.clone(),
                        false,
                        true,
                        Some(Value::new(ty)),
                        *span,
                    );
                    entry.depth -= 1;
                    let attempt = range.start + iteration as u32;
                    self.constants.insert(name.clone(), u64::from(attempt));
                    self.iterations.push(attempt);
                    let mut flow = self.block(
                        body,
                        entry,
                        env.depth + 1,
                        None,
                        reachable && iterations != 0,
                    );
                    self.iterations.pop();
                    self.constants.remove(name);
                    if iterations == 0 {
                        return StatementFlow::Next;
                    }
                    self.merge(&mut exit, flow.breaks, end, reachable);
                    self.merge(&mut flow.next, flow.continues, end, reachable);
                    next = flow.next;
                }
                self.merge(&mut next, exit, end, reachable);
                return StatementFlow::Branch(Flow {
                    next,
                    ..Flow::default()
                });
            }
            Stmt::Loop(body) => {
                let mut entry = env.clone();
                loop {
                    let mut flow = self.block(body, entry.clone(), env.depth + 1, None, reachable);
                    let end = Self::block_end(body);
                    self.merge(&mut flow.next, flow.continues, end, reachable);
                    let mut header = Some(entry.clone());
                    self.merge(&mut header, flow.next, end, reachable);
                    let header = header.unwrap();
                    if header == entry || !reachable {
                        return StatementFlow::Branch(Flow {
                            next: flow.breaks,
                            ..Flow::default()
                        });
                    }
                    entry = header;
                }
            }
            Stmt::Region {
                lifetime,
                body,
                span,
            } => {
                let region = if self.visible_lifetime(env, lifetime) {
                    self.error(*span, "N001", format!("duplicate lifetime `'{lifetime}`"));
                    None
                } else {
                    Some(lifetime.as_str())
                };
                return StatementFlow::Branch(self.block(
                    body,
                    env.clone(),
                    loop_depth,
                    region,
                    reachable,
                ));
            }
            Stmt::Break(span) | Stmt::Continue(span) => {
                if loop_depth == 0 {
                    self.error(*span, "T003", "loop jump outside a loop");
                    return StatementFlow::Next;
                }
                if reachable {
                    self.check_exit(env, loop_depth, *span, false);
                }
                return StatementFlow::Branch(if matches!(stmt, Stmt::Break(_)) {
                    Flow {
                        breaks: Some(env.clone()),
                        ..Flow::default()
                    }
                } else {
                    Flow {
                        continues: Some(env.clone()),
                        ..Flow::default()
                    }
                });
            }
        }
        StatementFlow::Next
    }

    fn match_arms(
        &mut self,
        env: &Env,
        ty: &str,
        variants: &[(&str, Vec<Type>)],
        arms: &[MatchArm],
        span: Span,
        loop_depth: usize,
        reachable: bool,
    ) -> Flow {
        let mut seen = BTreeSet::new();
        let mut flow = Flow::default();
        for arm in arms {
            let mut branch = env.clone();
            if let Some((name, payload)) = variants.iter().find(|(name, _)| *name == arm.variant) {
                if !seen.insert(*name) {
                    self.error(
                        arm.span,
                        "T004",
                        format!("duplicate match arm `{ty}::{}`", arm.variant),
                    );
                }
                let bindings = arm.bindings.as_deref().unwrap_or_default();
                if bindings.len() != payload.len()
                    || (bindings.is_empty() && arm.bindings.is_some())
                {
                    self.error(arm.span, "T004", "pattern must match the variant payload");
                } else {
                    branch.depth += 1;
                    for (binding, ty) in bindings.iter().zip(payload) {
                        if branch.bindings.contains_key(binding) {
                            self.error(arm.span, "N001", format!("duplicate binding `{binding}`"));
                            continue;
                        }
                        Self::bind(
                            &mut branch,
                            binding,
                            ty.clone(),
                            false,
                            false,
                            Some(Value::new(ty.clone())),
                            arm.span,
                        );
                    }
                    branch.depth -= 1;
                }
            } else {
                self.error(
                    arm.span,
                    "T004",
                    format!("unknown variant `{ty}::{}`", arm.variant),
                );
            }
            self.merge_arm(&mut flow, arm, branch, loop_depth, reachable);
        }
        let missing: Vec<_> = variants
            .iter()
            .filter(|(name, _)| !seen.contains(name))
            .map(|(name, _)| format!("`{ty}::{name}`"))
            .collect();
        if !missing.is_empty() {
            self.error(
                span,
                "T004",
                format!("non-exhaustive match, missing {}", missing.join(", ")),
            );
        }
        flow
    }

    fn merge_arm(
        &mut self,
        flow: &mut Flow,
        arm: &MatchArm,
        branch: Env,
        loop_depth: usize,
        reachable: bool,
    ) {
        let result = self.block(&arm.body, branch, loop_depth, None, reachable);
        self.merge(&mut flow.next, result.next, arm.span, reachable);
        self.merge(&mut flow.breaks, result.breaks, arm.span, reachable);
        self.merge(&mut flow.continues, result.continues, arm.span, reachable);
    }

    fn split_arms(
        &mut self,
        env: &Env,
        source: Option<Value>,
        arms: &[MatchArm],
        span: Span,
        loop_depth: usize,
        reachable: bool,
    ) -> Flow {
        let mut seen = BTreeSet::new();
        let mut flow = Flow::default();
        for arm in arms {
            let mut branch = env.clone();
            match (arm.variant.as_str(), arm.bindings.as_deref()) {
                ("Split", Some([left, right])) if left != right => {
                    if let Some(source) = &source {
                        // The split consumes one permission and partitions it. Both
                        // children keep the root loan, including when a range is empty.
                        branch.depth += 1;
                        for name in [left, right] {
                            if branch.bindings.contains_key(name) {
                                self.error(
                                    arm.span,
                                    "T004",
                                    format!("duplicate split binding `{name}`"),
                                );
                            } else {
                                Self::bind(
                                    &mut branch,
                                    name,
                                    source.ty.clone(),
                                    false,
                                    false,
                                    Some(source.clone()),
                                    arm.span,
                                );
                            }
                        }
                        branch.depth -= 1;
                    }
                }
                ("OutOfBounds", None) => {}
                _ => {
                    self.error(
                        arm.span,
                        "T004",
                        "expected `.Split(left, right)` or `.OutOfBounds`",
                    );
                    continue;
                }
            }
            if !seen.insert(arm.variant.as_str()) {
                self.error(
                    arm.span,
                    "T004",
                    format!("duplicate split arm `{}`", arm.variant),
                );
            }
            if source.is_some() {
                self.merge_arm(&mut flow, arm, branch, loop_depth, reachable);
            }
        }
        for variant in ["Split", "OutOfBounds"] {
            if !seen.contains(variant) {
                self.error(
                    span,
                    "T004",
                    format!("non-exhaustive split, missing `{variant}`"),
                );
            }
        }
        flow
    }

    fn check_storage(&mut self, env: &Env, ty: &Type, depth: usize, span: Span) -> bool {
        if let Some(lifetime) = ty.lifetime() {
            if env
                .regions
                .get(lifetime)
                .is_some_and(|region| depth < *region)
            {
                self.error(span, "B001", "reference escapes its region");
                return false;
            }
        }
        true
    }

    fn binding(&mut self, env: &Env, name: &str, span: Span) -> Option<Binding> {
        if let Some(binding) = env.bindings.get(name) {
            return Some(binding.clone());
        }
        self.error(span, "N001", format!("unknown binding `{name}`"));
        None
    }

    fn access(
        &mut self,
        env: &Env,
        binding: &Binding,
        name: &str,
        span: Span,
        exclusive: bool,
        reachable: bool,
    ) -> bool {
        if !reachable {
            return true;
        }
        if binding.moved {
            let rule = match binding.ty {
                ref ty if self.owns_resources(ty) => "O001",
                _ if binding.ty.is_exclusive() => "B002",
                _ => return false,
            };
            self.error(span, rule, format!("binding `{name}` has been moved"));
            return false;
        }
        self.loan_access(env, name, span, exclusive, reachable)
    }

    fn loan_access(
        &mut self,
        env: &Env,
        name: &str,
        span: Span,
        exclusive: bool,
        reachable: bool,
    ) -> bool {
        if !reachable {
            return true;
        }
        let live_origins = self
            .liveness
            .before(span, &self.iterations)
            .filter_map(|(name, use_span)| Some((env.bindings.get(name)?, use_span)))
            .flat_map(|(binding, use_span)| {
                binding.origins.iter().map(move |origin| (origin, use_span))
            });
        let operands = env
            .operand_origins
            .iter()
            .map(|(origin, &span)| (origin, span));
        let mut diagnostic = None;
        for (origin, use_span) in live_origins.chain(operands) {
            let Origin::Local {
                loan: LoanId(issued_at),
                binding,
                mutable,
            } = origin
            else {
                continue;
            };
            if binding != name || !(*mutable || exclusive) {
                continue;
            }
            let diagnostic = diagnostic.get_or_insert_with(|| {
                Diagnostic::error(
                    span,
                    "B002",
                    format!("active borrow conflicts with access to `{name}`"),
                )
            });
            diagnostic.add_related(
                *issued_at,
                if *mutable {
                    "exclusive borrow starts here"
                } else {
                    "shared borrow starts here"
                },
            );
            diagnostic.add_related(use_span, "this use keeps the borrow active");
        }
        let Some(diagnostic) = diagnostic else {
            return true;
        };
        self.diagnostics.push(diagnostic);
        false
    }

    fn assign(
        &mut self,
        env: &mut Env,
        place: &Place,
        value: Option<Value>,
        value_span: Span,
        reachable: bool,
    ) {
        let Some(binding) = self.binding(env, &place.name, place.span) else {
            return;
        };
        if place.deref {
            if !self.access(env, &binding, &place.name, place.span, true, reachable) {
                return;
            }
            if let Type::Ref {
                mutable: true,
                target,
                ..
            } = &binding.ty
            {
                if target.args.is_empty() && self.copy_value_type(&target.name) {
                    if let Some(value) = &value {
                        self.require(value, &plain(&target.name), value_span);
                    }
                    return;
                }
            }
            self.error(
                place.span,
                "T001",
                "writing through a reference requires an exclusive reference to a copyable value",
            );
            return;
        }
        if !binding.mutable || binding.ty.is_exclusive() {
            self.error(
                place.span,
                "T001",
                format!("binding `{}` cannot be reassigned", place.name),
            );
            return;
        }
        if !self.loan_access(env, &place.name, place.span, true, reachable) {
            return;
        }
        if reachable && self.owns_resources(&binding.ty) && !binding.moved {
            self.error(
                place.span,
                "O002",
                format!("binding `{}` still holds a resource", place.name),
            );
            return;
        }
        if let Some(value) = value {
            if self.require(&value, &binding.ty, value_span)
                && self.check_storage(env, &binding.ty, binding.depth, place.span)
            {
                let binding = env.bindings.get_mut(&place.name).unwrap();
                binding.moved = false;
                binding.origins = value.origins;
            }
        }
    }

    fn check_suspension(&mut self, env: &Env, span: Span, reachable: bool) {
        if !reachable {
            return;
        }
        if env.owned_operands != 0
            || env
                .bindings
                .values()
                .any(|binding| !binding.moved && self.owns_resources(&binding.ty))
        {
            self.error(
                span,
                "O003",
                "release or move owned resources before suspending",
            );
        }
    }

    fn task_operand(
        &mut self,
        env: &mut Env,
        task: &Expr,
        reachable: bool,
        advance: bool,
    ) -> Option<Value> {
        match &task.kind {
            ExprKind::Copy(place) if !place.deref => {
                let binding = self.binding(env, &place.name, place.span)?;
                if advance && matches!(binding.ty, Type::Task { .. }) && reachable {
                    Self::record_task_advance(env.bindings.get_mut(&place.name).unwrap());
                }
                Some(Value::new(binding.ty))
            }
            ExprKind::Call { .. } => self.expr(env, task, reachable),
            _ => {
                self.error(
                    task.span,
                    "T005",
                    "expected a task binding or direct task call",
                );
                None
            }
        }
    }

    fn record_task_advance(binding: &mut Binding) {
        binding.task_advanced = true;
        binding.task_may_advance = true;
    }

    fn await_fresh_task(&mut self, env: &mut Env, task: &Expr, reachable: bool) {
        if reachable {
            if let ExprKind::Copy(place) = &task.kind {
                let binding = env.bindings.get_mut(&place.name).unwrap();
                if binding.task_may_advance {
                    self.error(
                        task.span,
                        "T005",
                        "await requires a task that has never been advanced or cancelled",
                    );
                }
                Self::record_task_advance(binding);
            }
        }
    }

    fn check_task_capability(&mut self, env: &mut Env, expr: &Expr, name: &str, reachable: bool) {
        let expected = plain(name);
        if let Some(value) = self.expr_expected(env, expr, reachable, Some(&expected)) {
            if value.ty != expected {
                self.error(
                    expr.span,
                    "E002",
                    format!("expected an explicit `{name}` capability"),
                );
            }
        }
    }

    fn check_task_effects(&mut self, effects: &[impl AsRef<str>], span: Span) {
        if effects.iter().any(|effect| {
            !self
                .function
                .effects
                .iter()
                .any(|declared| declared == effect.as_ref())
        }) {
            self.error(
                span,
                "E001",
                "task operation exceeds the caller's declared effects",
            );
        }
    }

    fn expr(&mut self, env: &mut Env, expr: &Expr, reachable: bool) -> Option<Value> {
        self.expr_expected(env, expr, reachable, None)
    }

    fn expr_expected(
        &mut self,
        env: &mut Env,
        expr: &Expr,
        reachable: bool,
        expected: Option<&Type>,
    ) -> Option<Value> {
        let span = expr.span;
        match &expr.kind {
            ExprKind::TaskFailure(_) => {
                self.error(span, "T005", "`return` is only allowed in the allocation failure arm of built-in `start_task`");
                None
            }
            ExprKind::Yield(value) => {
                let FunctionKind::Coroutine(item, input) = &self.function.kind else {
                    self.error(
                        span,
                        "T005",
                        "a yield expression requires a coroutine function",
                    );
                    return None;
                };
                let item = plain(item);
                let input = plain(input);
                let yielded = self.expr_expected(env, value, reachable, Some(&item))?;
                self.require(&yielded, &item, value.span);
                self.check_suspension(env, span, reachable);
                Some(Value::new(input))
            }
            ExprKind::Await(task) => {
                if self.function.kind != FunctionKind::Async {
                    self.error(span, "T005", "`.await` requires an async function");
                    return None;
                }
                if let ExprKind::Call {
                    name,
                    actuals,
                    args,
                    token_offset,
                } = &task.kind
                {
                    if matches!(name.as_str(), "join" | "race")
                        && actuals.is_empty()
                        && self.functions.find(self.function.span.file, name).is_none()
                    {
                        let [left, right] = args.as_slice() else {
                            self.error(task.span, "T005", format!("`{name}` requires two futures"));
                            return None;
                        };
                        if matches!((&left.kind, &right.kind),
                            (ExprKind::Copy(left), ExprKind::Copy(right)) if left.name == right.name)
                        {
                            self.error(
                                task.span,
                                "T005",
                                "cannot advance the same future twice in a combination",
                            );
                            return None;
                        }
                        let mut result = plain("unit");
                        for (index, operand) in args.iter().enumerate() {
                            let Type::Task {
                                kind: FunctionKind::Async,
                                output,
                                effects,
                            } = self.task_operand(env, operand, reachable, false)?.ty
                            else {
                                self.error(operand.span, "T005", "expected a future");
                                return None;
                            };
                            self.check_task_effects(&effects, operand.span);
                            if index == 0 && name == "race" {
                                result = *output;
                            } else {
                                self.require(&Value::new(*output), &result, operand.span);
                            }
                        }
                        for operand in args {
                            self.await_fresh_task(env, operand, reachable);
                        }
                        self.check_suspension(env, span, reachable);
                        self.inferred_types.task_operations.insert(*token_offset);
                        return Some(Value::new(result));
                    }
                    if name == "timeout"
                        && actuals.is_empty()
                        && self.functions.find(self.function.span.file, name).is_none()
                    {
                        let [clock, operand, duration] = args.as_slice() else {
                            self.error(
                                task.span,
                                "T005",
                                "`timeout` requires a clock, a future, and a millisecond duration",
                            );
                            return None;
                        };
                        self.check_task_capability(env, clock, TASK_CLOCK, reachable);
                        let Type::Task {
                            kind: FunctionKind::Async,
                            output,
                            effects,
                        } = self.task_operand(env, operand, reachable, false)?.ty
                        else {
                            self.error(operand.span, "T005", "expected a future");
                            return None;
                        };
                        let ty = plain("u64");
                        let value = self.expr_expected(env, duration, reachable, Some(&ty))?;
                        self.require(&value, &ty, duration.span);
                        self.check_task_effects(&effects, operand.span);
                        self.check_task_effects(&["nondeterministic"], span);
                        self.await_fresh_task(env, operand, reachable);
                        self.check_suspension(env, span, reachable);
                        self.inferred_types.task_operations.insert(*token_offset);
                        return Some(Value::new(Type::TaskStep {
                            kind: TaskStepKind::Timeout,
                            output,
                        }));
                    }
                    if name == "sleep_ms"
                        && actuals.is_empty()
                        && self.functions.find(self.function.span.file, name).is_none()
                    {
                        let [clock, duration] = args.as_slice() else {
                            self.error(
                                task.span,
                                "T005",
                                "`sleep_ms` requires a clock and a millisecond duration",
                            );
                            return None;
                        };
                        self.check_task_capability(env, clock, TASK_CLOCK, reachable);
                        let ty = plain("u64");
                        let value = self.expr_expected(env, duration, reachable, Some(&ty))?;
                        self.require(&value, &ty, duration.span);
                        self.check_task_effects(&["nondeterministic"], span);
                        self.check_suspension(env, span, reachable);
                        self.inferred_types.task_operations.insert(*token_offset);
                        return Some(Value::new(plain("unit")));
                    }
                }
                let result = match &task.kind {
                    ExprKind::Call { .. } => self.expr_expected(env, task, reachable, expected)?,
                    _ => self.task_operand(env, task, reachable, false)?,
                };
                let Type::Task {
                    kind: FunctionKind::Async,
                    output,
                    effects,
                } = result.ty
                else {
                    self.error(task.span, "T005", "`.await` requires a future");
                    return None;
                };
                self.check_task_effects(&effects, span);
                self.await_fresh_task(env, task, reachable);
                self.check_suspension(env, span, reachable);
                Some(Value::new(*output))
            }
            ExprKind::Unsafe(value) => {
                let enclosing = std::mem::replace(&mut self.in_unsafe, true);
                let result = self.expr_expected(env, value, reachable, expected);
                self.in_unsafe = enclosing;
                result
            }
            ExprKind::Not(value) => {
                let ty = plain("bool");
                let info = self.expr_expected(env, value, reachable, Some(&ty))?;
                self.require(&info, &ty, value.span).then(|| Value {
                    comptime: info.comptime,
                    ..Value::new(ty)
                })
            }
            ExprKind::IsVariant {
                value,
                variant,
                variant_span,
            } => {
                // A tag test on a binding does not transfer its payload.
                let binding = match &value.kind {
                    ExprKind::Copy(place) if !place.deref => env
                        .bindings
                        .get(&place.name)
                        .filter(|binding| matches!(binding.ty, Type::Enum { .. }))
                        .map(|binding| (place, binding.clone())),
                    _ => None,
                };
                let ty = if let Some((place, binding)) = binding {
                    if !self.access(env, &binding, &place.name, place.span, false, reachable) {
                        return None;
                    }
                    binding.ty
                } else {
                    let info = self.expr(env, value, reachable)?;
                    if self.owns_resources(&info.ty) {
                        self.error(
                            value.span,
                            "O003",
                            "a tag test cannot discard an owned value",
                        );
                        return None;
                    }
                    info.ty
                };
                let exists = match &ty {
                    Type::Enum { id, .. } => self.functions.enums[*id]
                        .variants
                        .iter()
                        .any(|item| item.name == *variant),
                    Type::TaskStep { kind, .. } => kind.variants().contains(&variant.as_str()),
                    _ => {
                        self.error(value.span, "T004", "`is` requires an enum value");
                        return None;
                    }
                };
                if !exists {
                    self.error(
                        *variant_span,
                        "T004",
                        format!("unknown variant `{variant}` for {ty}"),
                    );
                    return None;
                }
                Some(Value::new(plain("bool")))
            }
            ExprKind::Conditional {
                logical,
                condition,
                yes,
                no,
            } => {
                let bool_type = plain("bool");
                let condition_info =
                    self.expr_expected(env, condition, reachable, Some(&bool_type));
                if let Some(info) = &condition_info {
                    self.require(info, &bool_type, condition.span);
                }
                let mut yes_env = env.clone();
                let branch_type;
                let expected = match (*logical, expected) {
                    (true, _) => Some(&bool_type),
                    (false, Some(ty)) => Some(ty),
                    (false, None) => {
                        branch_type = self.type_hint(env, yes).or_else(|| self.type_hint(env, no));
                        branch_type.as_ref()
                    }
                };
                let selected = self.constant_condition(condition);
                let yes_info = self.expr_expected(
                    &mut yes_env,
                    yes,
                    reachable && selected != Some(false),
                    expected,
                );
                let no_info =
                    self.expr_expected(env, no, reachable && selected != Some(true), expected);
                match selected {
                    Some(true) => *env = yes_env,
                    Some(false) => {}
                    None => {
                        let mut joined = Some(yes_env);
                        self.merge(&mut joined, Some(std::mem::take(env)), span, reachable);
                        *env = joined.unwrap();
                    }
                }

                let (yes_info, no_info) = (yes_info?, no_info?);
                let comptime = condition_info.is_some_and(|info| info.comptime)
                    && yes_info.comptime
                    && no_info.comptime;
                if *logical {
                    let ty = plain("bool");
                    let yes_valid = self.require(&yes_info, &ty, yes.span);
                    let no_valid = self.require(&no_info, &ty, no.span);
                    return (yes_valid && no_valid).then(|| Value {
                        comptime,
                        ..Value::new(ty)
                    });
                }
                if !matches!(&yes_info.ty, Type::Plain(name) if scalar(name)) {
                    self.error(
                        yes.span,
                        "T001",
                        "if expression branches require scalar values",
                    );
                    return None;
                }
                self.require(&no_info, &yes_info.ty, no.span)
                    .then(|| Value {
                        comptime,
                        ..Value::new(yes_info.ty)
                    })
            }
            ExprKind::ThreadEntry(name) => {
                let Some(index) = self.functions.find(self.function.span.file, name) else {
                    self.error(span, "N001", format!("unknown function `{name}`"));
                    return None;
                };
                let function = self.functions.definitions[index];
                if let [param] = function.params.as_slice() {
                    for ty in [&param.ty, &function.result] {
                        if let Err(reason) =
                            Capability::Send.check_type(self.functions, function, ty)
                        {
                            let mut diagnostic = Diagnostic::error(
                                span,
                                "T001",
                                format!("thread entry requires Send: {reason}"),
                            );
                            diagnostic.add_related(param.span, "worker parameter declared here");
                            self.diagnostics.push(diagnostic);
                            return None;
                        }
                    }
                }
                let Some(ty) = worker_entry(function) else {
                    self.error(span, "T001", "invalid thread entry signature or effects");
                    return None;
                };
                Some(Value::new(ty))
            }
            ExprKind::Unit => Some(Value::new(plain("unit"))),
            ExprKind::StringLiteral(_) => Some(Value::new(plain("Str"))),
            ExprKind::Bool(_) => Some(Value {
                comptime: true,
                ..Value::new(plain("bool"))
            }),
            ExprKind::Integer {
                digits,
                ty,
                token_offset,
            } => {
                let inferred = match expected {
                    Some(Type::Plain(name)) if INTEGER_TYPES.contains(&name.as_str()) => name,
                    _ => "u32",
                };
                let name = ty.as_deref().unwrap_or(inferred);
                let max = match name {
                    "u8" => u64::from(u8::MAX),
                    "u16" => u64::from(u16::MAX),
                    "u32" => u64::from(u32::MAX),
                    "usize" => match self.options.usize_bits {
                        UsizeWidth::Bits16 => u64::from(u16::MAX),
                        UsizeWidth::Bits32 => u64::from(u32::MAX),
                        UsizeWidth::Bits64 => u64::MAX,
                    },
                    _ => u64::MAX,
                };
                if !integer_value(digits).is_ok_and(|number| number <= max) {
                    self.error(
                        span,
                        "T001",
                        format!("integer literal out of range for `{name}`"),
                    );
                    return None;
                }
                if ty.is_none() {
                    self.inferred_types
                        .integers
                        .insert(*token_offset, name.into());
                }
                Some(Value {
                    comptime: true,
                    ..Value::new(plain(name))
                })
            }
            ExprKind::Float { number, ty } => {
                if finite_float_bits(number, ty).is_none() {
                    self.error(
                        span,
                        "T001",
                        format!("float literal out of range for `{ty}`"),
                    );
                    return None;
                }
                Some(Value {
                    comptime: true,
                    ..Value::new(plain(ty))
                })
            }
            ExprKind::Copy(place) => {
                let binding = self.binding(env, &place.name, place.span)?;
                if !self.access(env, &binding, &place.name, place.span, false, reachable) {
                    return None;
                }
                if place.deref {
                    if let Type::Ref { target, .. } = &binding.ty {
                        if target.args.is_empty() && self.copy_value_type(&target.name) {
                            return Some(Value::new(plain(&target.name)));
                        }
                    }
                    self.error(
                        place.span,
                        "T001",
                        "dereference requires a reference to a copyable value",
                    );
                    return None;
                }
                match binding.ty {
                    Type::Task { .. } => {
                        self.error(
                            span,
                            "T005",
                            "use `poll` or `resume` to advance a task binding",
                        );
                        None
                    }
                    ref ty if self.owns_resources(ty) => {
                        self.error(span, "O001", "cannot copy a value that owns resources");
                        None
                    }
                    ty if ty.is_exclusive() => {
                        self.error(
                            span,
                            "B002",
                            format!("cannot copy exclusive value of type {ty}"),
                        );
                        None
                    }
                    ty => Some(Value {
                        ty,
                        origins: binding.origins,
                        comptime: binding.comptime,
                    }),
                }
            }
            ExprKind::Move(name) => {
                let binding = self.binding(env, name, span)?;
                if env.indexed_views.contains(name) {
                    self.error(
                        span,
                        "B002",
                        format!("cannot move `{name}` during an indexed operation on it"),
                    );
                    return None;
                }
                if !self.owns_resources(&binding.ty) && !binding.ty.is_exclusive() {
                    self.error(
                        span,
                        "T001",
                        "move requires an owned resource or exclusive value",
                    );
                    return None;
                }
                if !self.access(env, &binding, name, span, true, reachable) {
                    return None;
                }
                env.bindings.get_mut(name).unwrap().moved = true;
                Some(Value {
                    origins: binding.origins,
                    ..Value::new(binding.ty)
                })
            }
            ExprKind::Borrow {
                mutable,
                lifetime,
                name,
            } => self.borrow(
                env,
                name,
                *mutable,
                BorrowLifetime::Named(lifetime),
                span,
                reachable,
            ),
            ExprKind::TemporaryBorrow { .. } => {
                self.error(
                    span,
                    "B001",
                    "temporary borrow requires a call argument with an inferred lifetime",
                );
                None
            }
            ExprKind::Call { .. } => self.call(env, expr, reachable, expected, false),
            ExprKind::ViewPlace(_) => unreachable!("view places are checked by their operation"),
            ExprKind::Variant {
                ty,
                variant,
                payload,
            } => {
                let Some(id) = self.functions.find_enum(self.function.span.file, ty) else {
                    self.error(span, "N001", format!("unknown enum `{ty}`"));
                    return None;
                };
                let decl = self.functions.enums[id];
                let Some(variant_decl) = decl.variants.iter().find(|item| item.name == *variant)
                else {
                    self.error(span, "N001", format!("unknown variant `{ty}::{variant}`"));
                    return None;
                };
                let mut valid = payload.len() == variant_decl.payload.len();
                if !valid {
                    self.error(span, "T001", "constructor must match the variant payload");
                }
                let enclosing_owned = env.owned_operands;
                for (index, expr) in payload.iter().enumerate() {
                    let expected = variant_decl.payload.get(index);
                    if let Some(info) = self.expr_expected(env, expr, reachable, expected) {
                        env.owned_operands += usize::from(self.owns_resources(&info.ty));
                        if let Some(expected) = expected {
                            valid &= self.require(&info, expected, expr.span);
                        }
                    } else {
                        valid = false;
                    }
                }
                env.owned_operands = enclosing_owned;
                if !valid {
                    return None;
                }
                Some(Value::new(Type::Enum {
                    id,
                    name: ty.clone(),
                }))
            }
        }
    }

    fn borrow(
        &mut self,
        env: &Env,
        name: &str,
        mutable: bool,
        lifetime: BorrowLifetime<'_>,
        span: Span,
        reachable: bool,
    ) -> Option<Value> {
        let binding = self.binding(env, name, span)?;
        let temporary = matches!(lifetime, BorrowLifetime::Temporary(_));
        let lifetime = match lifetime {
            BorrowLifetime::Named(lifetime)
                if !env
                    .regions
                    .get(lifetime)
                    .is_some_and(|depth| binding.depth < *depth) =>
            {
                self.error(
                    span,
                    "B001",
                    "borrow requires a local region entered after the binding was declared",
                );
                return None;
            }
            BorrowLifetime::Named(lifetime) | BorrowLifetime::Temporary(lifetime) => lifetime,
        };
        if temporary {
            if let Type::Ref {
                mutable: exclusive,
                target,
                ..
            } = &binding.ty
            {
                if mutable && !exclusive {
                    self.error(
                        span,
                        "B002",
                        "exclusive reborrow requires an exclusive reference",
                    );
                    return None;
                }
                if !self.access(env, &binding, name, span, mutable, reachable) {
                    return None;
                }
                let mut origins = binding.origins;
                origins.insert(Origin::Local {
                    loan: LoanId(span),
                    binding: name.into(),
                    mutable,
                });
                return Some(Value {
                    origins,
                    ..Value::new(Type::Ref {
                        lifetime: lifetime.into(),
                        mutable,
                        target: target.clone(),
                    })
                });
            }
        }
        let Some(target) = reference_target(&binding.ty) else {
            let (code, message) = match &binding.ty {
                Type::Plain(_) => ("T001", "borrowing thread entries is unsupported"),
                Type::Enum { .. } => ("T001", "borrowing enum values is unsupported"),
                _ => ("B001", "reborrowing is unsupported"),
            };
            self.error(span, code, message);
            return None;
        };
        if mutable && !binding.mutable {
            self.error(span, "T001", "mutable borrow requires a `var` binding");
            return None;
        }
        if !self.access(env, &binding, name, span, mutable, reachable) {
            return None;
        }
        let ty = Type::Ref {
            lifetime: lifetime.into(),
            mutable,
            target,
        };
        Some(Value {
            origins: BTreeSet::from([Origin::Local {
                loan: LoanId(span),
                binding: name.into(),
                mutable,
            }]),
            ..Value::new(ty)
        })
    }

    // Read types without evaluating expressions or changing loan and move state.
    // An unsuffixed integer contributes no type until it receives a context or defaults.
    fn type_hint(&self, env: &Env, expr: &Expr) -> Option<Type> {
        match &expr.kind {
            ExprKind::Unsafe(value) => self.type_hint(env, value),
            ExprKind::Await(task) => match self.type_hint(env, task)? {
                Type::Task {
                    kind: FunctionKind::Async,
                    output,
                    ..
                } => Some(*output),
                _ => None,
            },
            ExprKind::Integer { ty, .. } => ty.as_deref().map(plain),
            ExprKind::Float { ty, .. } => Some(plain(ty)),
            ExprKind::Unit => Some(plain("unit")),
            ExprKind::Bool(_) | ExprKind::Not(_) | ExprKind::IsVariant { .. } => {
                Some(plain("bool"))
            }
            ExprKind::StringLiteral(_) => Some(plain("Str")),
            ExprKind::ThreadEntry(name) => {
                let index = self.functions.find(self.function.span.file, name)?;
                worker_entry(self.functions.definitions[index])
            }
            ExprKind::Copy(place) => {
                let ty = &env.bindings.get(&place.name)?.ty;
                match (place.deref, ty) {
                    (true, Type::Ref { target, .. }) if target.args.is_empty() => {
                        Some(plain(&target.name))
                    }
                    (true, _) => None,
                    (false, _) => Some(ty.clone()),
                }
            }
            ExprKind::Move(name) => Some(env.bindings.get(name)?.ty.clone()),
            ExprKind::Borrow {
                name,
                mutable,
                lifetime,
            } => Some(Type::Ref {
                lifetime: lifetime.clone(),
                mutable: *mutable,
                target: reference_target(&env.bindings.get(name)?.ty)?,
            }),
            ExprKind::Conditional {
                logical, yes, no, ..
            } => {
                if *logical {
                    Some(plain("bool"))
                } else {
                    self.type_hint(env, yes).or_else(|| self.type_hint(env, no))
                }
            }
            ExprKind::Call {
                name,
                actuals,
                args,
                ..
            } => {
                let file = self.function.span.file;
                match ByteViewOp::named(name) {
                    Some(ByteViewOp::Len) => return Some(plain("u32")),
                    Some(ByteViewOp::Store) => return Some(plain("bool")),
                    Some(_) => return None,
                    None => {}
                }
                if let Some(conversion) = self.functions.scalar_bits(file, name) {
                    let [Actual::Type(ty)] = actuals.as_slice() else {
                        return None;
                    };
                    return Some(plain(conversion.types(ty).1));
                }
                if let Some(operation) = self.functions.intrinsic(file, name) {
                    return Some(plain(operation.result()));
                }
                let Some(id) = self.functions.find(file, name) else {
                    return match (name.as_str(), actuals.as_slice(), args.as_slice()) {
                        ("start_task", [], [_, task, _]) => self.type_hint(env, task),
                        ("is_complete", [], _) => Some(plain("bool")),
                        _ => None,
                    };
                };
                let callee = self.functions.definitions[id];
                let types = self.call_type_hints(env, callee, actuals, args, None);
                if callee.kind.is_task() {
                    return Some(task_type(
                        callee,
                        self.context_type(callee, &callee.result, &types)?,
                    ));
                }
                self.context_type(callee, &callee.result, &types)
            }
            _ => None,
        }
    }

    fn context_type(&self, callee: &Function, ty: &Type, types: &TypeArguments) -> Option<Type> {
        if type_argument_pairs(ty, ty).any(|(name, _)| types.get(name).is_some_and(Option::is_none))
        {
            return None;
        }
        let ty = self.functions.resolve_type(callee.span.file, ty);
        Some(substitute(&ty, types, &BTreeMap::new()))
    }

    fn call_type_hints(
        &self,
        env: &Env,
        callee: &Function,
        actuals: &[Actual],
        args: &[Expr],
        expected: Option<(&Type, Span)>,
    ) -> TypeArguments {
        let mut types: TypeArguments = callee
            .formals
            .iter()
            .filter_map(|formal| match formal {
                Formal::Type { name, .. } => Some((name.clone(), None)),
                Formal::Lifetime(_) => None,
            })
            .collect();
        if types.is_empty() {
            return types;
        }
        if actuals.is_empty() {
            for (param, arg) in callee.params.iter().zip(args) {
                let hint = match (&arg.kind, &param.ty) {
                    (ExprKind::TemporaryBorrow { name, mutable }, Type::Ref { lifetime, .. }) => {
                        env.bindings.get(name).and_then(|binding| {
                            Some(Type::Ref {
                                lifetime: lifetime.clone(),
                                mutable: *mutable,
                                target: reference_target(&binding.ty)?,
                            })
                        })
                    }
                    _ => self.type_hint(env, arg),
                };
                if let Some(hint) = hint {
                    infer_type_arguments(&mut types, &param.ty, &hint, arg.span);
                }
            }
            if let Some((expected, span)) = expected {
                infer_type_arguments(&mut types, &callee.result, expected, span);
            }
        } else {
            for (formal, actual) in callee.formals.iter().zip(actuals) {
                if let (Formal::Type { name, .. }, Actual::Type(ty)) = (formal, actual) {
                    types.insert(name.clone(), Some((bare_type_name(ty), callee.span)));
                }
            }
        }
        types
    }

    fn report_type_argument_conflict(
        &mut self,
        types: &TypeArguments,
        pattern: &Type,
        actual: &Type,
        span: Span,
    ) -> bool {
        let mut conflict = false;
        for (name, actual) in type_argument_pairs(pattern, actual) {
            if let Some(Some((expected, source))) = types.get(name) {
                if *expected != actual {
                    conflict = true;
                    let mut diagnostic = Diagnostic::error(
                        span,
                        "T001",
                        format!("conflicting types for generic parameter `{name}`: expected {expected}, found {actual}"),
                    );
                    diagnostic.add_related(*source, "generic argument inferred here");
                    self.diagnostics.push(diagnostic);
                }
            }
        }
        conflict
    }

    fn call(
        &mut self,
        env: &mut Env,
        expr: &Expr,
        reachable: bool,
        expected: Option<&Type>,
        start_task: bool,
    ) -> Option<Value> {
        let ExprKind::Call {
            name,
            actuals,
            args,
            token_offset,
        } = &expr.kind
        else {
            unreachable!("expected a call expression");
        };
        let span = expr.span;
        if let Some(operation) = ByteViewOp::named(name) {
            return self.byte_view_call(env, operation, actuals, args, span, reachable);
        }
        let file = self.function.span.file;
        let conversion = self.functions.scalar_bits(file, name);
        let operation = self.functions.intrinsic(file, name);
        let callee = if conversion.is_none() && operation.is_none() {
            self.functions
                .find(file, name)
                .map(|index| self.functions.definitions[index])
        } else {
            None
        };
        if callee.is_none() && actuals.is_empty() {
            match name.as_str() {
                "start_task" => {
                    let [allocator, task, failure] = args.as_slice() else {
                        self.error(
                            span,
                            "T005",
                            "expected start_task(allocator, task_call, return failure)",
                        );
                        return None;
                    };
                    let ExprKind::TaskFailure(failure) = &failure.kind else {
                        self.error(
                            failure.span,
                            "T005",
                            "write `return` before the allocation failure value",
                        );
                        return None;
                    };
                    if !matches!(&task.kind, ExprKind::Call { name, .. }
                        if self.functions.find(file, name).is_some_and(|id|
                            self.functions.definitions[id].kind.is_task()))
                    {
                        self.error(
                            task.span,
                            "T005",
                            "expected a direct async or coroutine call",
                        );
                        return None;
                    }
                    self.check_task_capability(env, allocator, TASK_ALLOCATOR, reachable);
                    self.check_task_effects(&["allocate", "release"], span);
                    let task = self.call(env, task, reachable, expected, true)?;
                    let mut failure_env = env.clone();
                    self.check_return(&mut failure_env, failure, failure.span, reachable, true);
                    if reachable && env.owned_operands != 0 {
                        self.error(
                            failure.span,
                            "O003",
                            "an owned argument would be lost on allocation failure",
                        );
                    }
                    self.inferred_types.task_operations.insert(*token_offset);
                    return Some(task);
                }
                "poll" | "resume" => {
                    let Some(task) = args.first() else {
                        self.error(span, "T005", format!("`{name}` requires a task operand"));
                        return None;
                    };
                    let Type::Task {
                        kind,
                        output,
                        effects,
                    } = self.task_operand(env, task, reachable, true)?.ty
                    else {
                        self.error(task.span, "T005", "expected a task");
                        return None;
                    };
                    if (name == "poll") != (kind == FunctionKind::Async) {
                        self.error(
                            task.span,
                            "T005",
                            "use `poll` for a future and `resume` for a coroutine",
                        );
                        return None;
                    }
                    let kind = match kind {
                        FunctionKind::Coroutine(item, input) => {
                            match (&args[1..], input.as_str()) {
                                ([], "unit") => {}
                                ([value], _) => {
                                    let expected = plain(&input);
                                    let value_info =
                                        self.expr_expected(env, value, reachable, Some(&expected))?;
                                    self.require(&value_info, &expected, value.span);
                                }
                                _ => self.error(
                                    span,
                                    "T005",
                                    "`resume` requires one value of the coroutine's resume type",
                                ),
                            }
                            TaskStepKind::Coroutine(item)
                        }
                        _ => {
                            if args.len() != 1 {
                                self.error(span, "T005", "`poll` requires one task operand");
                            }
                            TaskStepKind::Poll
                        }
                    };
                    self.check_task_effects(&effects, span);
                    self.inferred_types.task_operations.insert(*token_offset);
                    return Some(Value::new(Type::TaskStep { kind, output }));
                }
                "cancel" => {
                    let [task] = args.as_slice() else {
                        self.error(span, "T005", "`cancel` requires one task binding");
                        return None;
                    };
                    if !matches!(&task.kind, ExprKind::Copy(place) if !place.deref)
                        || !matches!(
                            self.task_operand(env, task, reachable, true)?.ty,
                            Type::Task { .. }
                        )
                    {
                        self.error(task.span, "T005", "`cancel` requires a task binding");
                        return None;
                    }
                    self.inferred_types.task_operations.insert(*token_offset);
                    return Some(Value::new(plain("unit")));
                }
                "is_complete" => {
                    let [task] = args.as_slice() else {
                        self.error(span, "T005", "`is_complete` requires one task binding");
                        return None;
                    };
                    if !matches!(&task.kind, ExprKind::Copy(place) if !place.deref)
                        || !matches!(
                            self.task_operand(env, task, reachable, false)?.ty,
                            Type::Task { .. }
                        )
                    {
                        self.error(task.span, "T005", "`is_complete` requires a task binding");
                        return None;
                    }
                    self.inferred_types.task_operations.insert(*token_offset);
                    return Some(Value::new(plain("bool")));
                }
                _ => {}
            }
        }
        let mut types = callee.map_or_else(TypeArguments::new, |callee| {
            self.call_type_hints(env, callee, actuals, args, expected.map(|ty| (ty, span)))
        });
        // Earlier argument values remain in use while later arguments evaluate.
        let enclosing_origins = env.operand_origins.clone();
        let enclosing_owned = env.owned_operands;
        let mut values = Vec::with_capacity(args.len());
        let mut temporary_lifetimes = BTreeMap::new();
        for (index, arg) in args.iter().enumerate() {
            let expected = if let (Some(conversion), [Actual::Type(ty)]) =
                (conversion.as_ref(), actuals.as_slice())
            {
                Some(plain(conversion.types(ty).0))
            } else if let Some(operation) = &operation {
                Some(plain(operation.operand))
            } else {
                callee.and_then(|callee| {
                    let param = callee.params.get(index)?;
                    self.context_type(callee, &param.ty, &types)
                })
            };
            let value = if let ExprKind::TemporaryBorrow { mutable, name } = &arg.kind {
                match callee.and_then(|callee| callee.params.get(index)) {
                    Some(Param {
                        ty: Type::Ref { lifetime, .. },
                        ..
                    }) if actuals.is_empty() => {
                        let temporary = temporary_lifetimes
                            .entry(lifetime.as_str())
                            .or_insert_with(|| format!("@{token_offset}:{lifetime}"));
                        self.borrow(
                            env,
                            name,
                            *mutable,
                            BorrowLifetime::Temporary(temporary),
                            arg.span,
                            reachable,
                        )
                    }
                    _ => self.expr_expected(env, arg, reachable, expected.as_ref()),
                }
            } else {
                self.expr_expected(env, arg, reachable, expected.as_ref())
            };
            if let Some(value) = &value {
                env.owned_operands += usize::from(self.owns_resources(&value.ty));
                env.operand_origins.extend(
                    value
                        .origins
                        .iter()
                        .cloned()
                        .map(|origin| (origin, arg.span)),
                );
            }
            values.push(value);
        }
        env.operand_origins = enclosing_origins;
        env.owned_operands = enclosing_owned;
        if let Some(conversion) = conversion {
            let ([Actual::Type(ty)], [arg]) = (actuals.as_slice(), args.as_slice()) else {
                self.error(span, "T001", "incorrect scalar conversion arguments");
                return None;
            };
            if !self.copy_type(ty) {
                self.error(
                    span,
                    "T001",
                    "scalar conversion requires a runtime Copy value",
                );
                return None;
            }
            let (input, output) = conversion.types(ty);
            return self
                .require(values[0].as_ref()?, &plain(input), arg.span)
                .then(|| Value::new(plain(output)));
        }
        if let Some(operation) = operation {
            if !actuals.is_empty() || args.len() != 2 {
                self.error(span, "T001", "incorrect intrinsic arguments");
            }
            for (arg, value) in args.iter().zip(&values) {
                if let Some(value) = value {
                    self.require(value, &plain(operation.operand), arg.span);
                }
            }
            return Some(Value {
                comptime: operation.comptime_u32()
                    && values
                        .iter()
                        .all(|value| value.as_ref().is_some_and(|info| info.comptime)),
                ..Value::new(plain(operation.result()))
            });
        }
        let Some(callee) = callee else {
            self.error(span, "N001", format!("unknown function `{name}`"));
            return None;
        };
        if callee.kind.is_task() && !start_task {
            self.error(
                span,
                "T005",
                "construct a task with start_task(allocator, task_call, failure)",
            );
            return None;
        }
        if callee.body.is_none() && !self.in_unsafe {
            let mut diagnostic = Diagnostic::error(
                span,
                "C003",
                format!("call to foreign function `{name}` requires an `unsafe` expression"),
            );
            diagnostic.add_related(callee.span, "foreign function declared here");
            self.diagnostics.push(diagnostic);
        }
        if !callee.kind.is_task()
            && callee
                .effects
                .iter()
                .any(|effect| !self.function.effects.contains(effect))
        {
            self.error(
                span,
                "E001",
                format!("effects of `{name}` exceed the caller's declared effects"),
            );
        }
        if args.len() != callee.params.len()
            || (!actuals.is_empty() && actuals.len() != callee.formals.len())
        {
            self.error(
                span,
                "T001",
                format!("incorrect number of arguments for `{name}`"),
            );
            return None;
        }
        // A named reference cannot supply the lifetime of a temporary argument.
        let mut lifetimes: BTreeMap<_, _> = temporary_lifetimes
            .iter()
            .map(|(&formal, lifetime)| (formal, lifetime.as_str()))
            .collect();
        let inferring = actuals.is_empty() && !callee.formals.is_empty();
        if inferring {
            if values.iter().any(Option::is_none) {
                return None;
            }
            for ((param, arg), value) in callee.params.iter().zip(args).zip(values.iter().flatten())
            {
                if let (Some(formal), Some(actual)) = (param.ty.lifetime(), value.ty.lifetime()) {
                    lifetimes.entry(formal).or_insert(actual);
                }
                infer_type_arguments(&mut types, &param.ty, &value.ty, arg.span);
            }
            lifetimes.retain(|name, _| {
                callee.formals.iter().any(
                    |formal| matches!(formal, Formal::Lifetime(formal_name) if formal_name == name),
                )
            });
            for formal in &callee.formals {
                let (name, inferred) = match formal {
                    Formal::Type { name, .. } => (name.as_str(), types[name].is_some()),
                    Formal::Lifetime(name) => (
                        name.as_str(),
                        lifetimes.get(name.as_str()).is_some_and(|lifetime| {
                            temporary_lifetimes.contains_key(name.as_str())
                                || self.visible_lifetime(env, lifetime)
                        }),
                    ),
                };
                if !inferred {
                    self.error(span, "T001", format!("cannot infer generic argument for `{name}`; supply the generic arguments explicitly"));
                    return None;
                }
            }
        }
        for (formal, actual) in callee.formals.iter().zip(actuals) {
            match (formal, actual) {
                (Formal::Type { .. }, Actual::Type(_)) => {}
                (Formal::Lifetime(name), Actual::Lifetime(lifetime)) => {
                    if !self.visible_lifetime(env, lifetime) {
                        self.error(span, "B001", format!("unknown lifetime `'{lifetime}`"));
                        return None;
                    }
                    lifetimes.insert(name.as_str(), lifetime.as_str());
                }
                _ => {
                    self.error(span, "T001", "generic argument does not satisfy its formal");
                    return None;
                }
            }
        }
        for formal in &callee.formals {
            let Formal::Type { name, bound } = formal else {
                continue;
            };
            let (actual, source) = types[name].as_ref().expect("known type argument");
            let result = match Capability::from_bound(bound) {
                Some(capability) => self.concurrency_bound(capability, actual),
                None if actual.args.is_empty() && self.copy_type(&actual.name) => Ok(()),
                None => Err(format!("type `{actual}` does not satisfy {bound}")),
            };
            if let Err(reason) = result {
                self.error(
                    if inferring { *source } else { span },
                    "T001",
                    format!("generic argument `{name}` requires {bound}: {reason}"),
                );
                return None;
            }
        }
        if callee
            .result
            .lifetime()
            .is_some_and(|name| temporary_lifetimes.contains_key(name))
        {
            self.error(
                span,
                "B001",
                "a call cannot return a temporary borrow; use a named region",
            );
            return None;
        }
        let mut valid = true;
        let mut origins = BTreeSet::new();
        for ((param, arg), value) in callee.params.iter().zip(args).zip(&values) {
            if param.comptime && value.as_ref().is_some_and(|info| !info.comptime) {
                self.error(
                    arg.span,
                    "T002",
                    "argument does not satisfy the comptime parameter contract",
                );
                valid = false;
            }
            if let Some(info) = value {
                let expected = substitute(
                    &self.functions.resolve_type(callee.span.file, &param.ty),
                    &types,
                    &lifetimes,
                );
                if param
                    .ty
                    .lifetime()
                    .is_some_and(|name| temporary_lifetimes.contains_key(name))
                    && info.ty.lifetime() != expected.lifetime()
                    && info.ty.lifetime().is_some()
                {
                    self.error(arg.span, "B001", "arguments sharing a lifetime with a temporary borrow must also be temporary borrows");
                    valid = false;
                } else if inferring
                    && info.ty.lifetime() == expected.lifetime()
                    && self.report_type_argument_conflict(&types, &param.ty, &info.ty, arg.span)
                {
                    valid = false;
                } else {
                    valid &= self.require(info, &expected, arg.span);
                }
                if callee.origins.contains(&param.name) {
                    origins.extend(info.origins.iter().cloned());
                }
            } else {
                valid = false;
            }
        }
        if valid {
            let arguments: Vec<_> = callee
                .formals
                .iter()
                .filter_map(|formal| match formal {
                    Formal::Type { name, .. } => Some(types[name].as_ref().unwrap().0.clone()),
                    _ => None,
                })
                .collect();
            if !arguments.is_empty() {
                self.inferred_types.calls.insert(*token_offset, arguments);
            }
        }
        valid.then(|| {
            let output = substitute(
                &self
                    .functions
                    .resolve_type(callee.span.file, &callee.result),
                &types,
                &lifetimes,
            );
            if callee.kind.is_task() {
                Value::new(task_type(callee, output))
            } else {
                Value {
                    origins,
                    ..Value::new(output)
                }
            }
        })
    }

    fn byte_view_call(
        &mut self,
        env: &mut Env,
        operation: ByteViewOp,
        actuals: &[Actual],
        args: &[Expr],
        span: Span,
        reachable: bool,
    ) -> Option<Value> {
        match operation {
            ByteViewOp::Create => {
                let ([Actual::Lifetime(lifetime)], [arg]) = (actuals, args) else {
                    self.error(
                        span,
                        "T001",
                        "`view_bytes_mut` requires a lifetime and one argument",
                    );
                    return None;
                };
                if !self.visible_lifetime(env, lifetime) {
                    self.error(span, "B001", format!("unknown lifetime `'{lifetime}`"));
                    return None;
                }
                if !self
                    .function
                    .effects
                    .iter()
                    .any(|effect| effect == "foreign")
                {
                    self.error(
                        span,
                        "E001",
                        "`view_bytes_mut` requires the `foreign` effect",
                    );
                }
                let value = self.view_operand(
                    env,
                    arg,
                    &Type::Ref {
                        lifetime: lifetime.clone(),
                        mutable: true,
                        target: TypeName {
                            name: "ByteBuffer".into(),
                            args: Vec::new(),
                        },
                    },
                    reachable,
                )?;
                Some(Value {
                    origins: value.origins,
                    ..Value::new(Type::ByteView {
                        lifetime: lifetime.clone(),
                    })
                })
            }
            ByteViewOp::Split => {
                self.error(span, "T004", "`split_bytes_mut` requires a match");
                None
            }
            _ => {
                let (operands, result): (&[_], _) = match operation {
                    ByteViewOp::Len => (&[], plain("u32")),
                    ByteViewOp::Load => {
                        let (id, decl) = self.functions.byte_load();
                        (
                            &["u32"],
                            Type::Enum {
                                id,
                                name: decl.name.clone(),
                            },
                        )
                    }
                    ByteViewOp::Store => (&["u32", "u8"], plain("bool")),
                    _ => unreachable!(),
                };
                let Some((place, args)) = args.split_first() else {
                    self.error(span, "T001", "expected a named byte view");
                    return None;
                };
                let ExprKind::ViewPlace(name) = &place.kind else {
                    self.error(place.span, "T001", "expected a named byte view");
                    return None;
                };
                if !actuals.is_empty() || args.len() != operands.len() {
                    self.error(span, "T001", "incorrect byte view operation arguments");
                    return None;
                }
                let binding = self.binding(env, name, place.span)?;
                if !matches!(binding.ty, Type::ByteView { .. }) {
                    self.error(place.span, "T001", "expected a byte view");
                    return None;
                }
                if !self.access(env, &binding, name, place.span, false, reachable) {
                    return None;
                }
                let enclosing_origins = env.operand_origins.clone();
                env.operand_origins.extend(
                    binding
                        .origins
                        .into_iter()
                        .map(|origin| (origin, place.span)),
                );
                let newly_indexed = env.indexed_views.insert(name.clone());
                let mut valid = true;
                for (arg, operand) in args.iter().zip(operands) {
                    valid &= self
                        .view_operand(env, arg, &plain(operand), reachable)
                        .is_some();
                }
                if newly_indexed {
                    env.indexed_views.remove(name);
                }
                env.operand_origins = enclosing_origins;
                valid.then(|| Value::new(result))
            }
        }
    }

    fn split_source(
        &mut self,
        env: &mut Env,
        actuals: &[Actual],
        args: &[Expr],
        span: Span,
        reachable: bool,
    ) -> Option<Value> {
        let ([], [source, at]) = (actuals, args) else {
            self.error(
                span,
                "T001",
                "`split_bytes_mut` requires a moved view and a position",
            );
            return None;
        };
        if !matches!(source.kind, ExprKind::Move(_)) {
            self.error(
                source.span,
                "T001",
                "split source must be a moved byte view",
            );
            return None;
        }
        let value = self.expr(env, source, reachable)?;
        if !matches!(value.ty, Type::ByteView { .. }) {
            self.error(
                source.span,
                "T001",
                "split source must be a moved byte view",
            );
            return None;
        }
        let enclosing_origins = env.operand_origins.clone();
        env.operand_origins.extend(
            value
                .origins
                .iter()
                .cloned()
                .map(|origin| (origin, source.span)),
        );
        let position = self.view_operand(env, at, &plain("u32"), reachable);
        env.operand_origins = enclosing_origins;
        position.map(|_| value)
    }

    fn view_operand(
        &mut self,
        env: &mut Env,
        arg: &Expr,
        ty: &Type,
        reachable: bool,
    ) -> Option<Value> {
        let value = self.expr_expected(env, arg, reachable, Some(ty))?;
        self.require(&value, ty, arg.span).then_some(value)
    }
}

type TypeArguments = BTreeMap<String, Option<(TypeName, Span)>>;

fn bare_type_name(name: &str) -> TypeName {
    TypeName {
        name: name.into(),
        args: Vec::new(),
    }
}

fn reference_target(ty: &Type) -> Option<TypeName> {
    match ty {
        Type::Plain(name) if !thread_entry_type(name) => Some(TypeName {
            name: name.clone(),
            args: Vec::new(),
        }),
        Type::Own(target) => Some(target.clone()),
        _ => None,
    }
}

fn type_argument_pairs<'a>(
    pattern: &'a Type,
    actual: &'a Type,
) -> impl Iterator<Item = (&'a str, TypeName)> {
    let (mut pattern, mut actual) = (pattern, actual);
    while let (Type::TaskStep { output: left, .. }, Type::TaskStep { output: right, .. }) =
        (pattern, actual)
    {
        pattern = left;
        actual = right;
    }
    let pair = match (pattern, actual) {
        (Type::Plain(pattern), Type::Plain(actual)) => {
            Some((pattern.as_str(), bare_type_name(actual)))
        }
        (
            Type::Ref {
                target: pattern,
                mutable: expected_mutable,
                ..
            },
            Type::Ref {
                target: actual,
                mutable,
                ..
            },
        ) if expected_mutable == mutable && pattern.args.is_empty() => {
            Some((pattern.name.as_str(), actual.clone()))
        }
        _ => None,
    };
    let targets = match (pattern, actual) {
        (Type::Own(pattern), Type::Own(actual)) if pattern.name == actual.name => {
            Some((pattern, actual))
        }
        (
            Type::Ref {
                target: pattern,
                mutable: expected_mutable,
                ..
            },
            Type::Ref {
                target: actual,
                mutable,
                ..
            },
        ) if expected_mutable == mutable && pattern.name == actual.name => Some((pattern, actual)),
        _ => None,
    };
    pair.into_iter()
        .chain(targets.into_iter().flat_map(|(pattern, actual)| {
            pattern
                .args
                .iter()
                .zip(&actual.args)
                .map(|(param, actual)| (param.as_str(), bare_type_name(actual)))
        }))
}

fn infer_type_arguments(types: &mut TypeArguments, pattern: &Type, actual: &Type, span: Span) {
    for (param, actual) in type_argument_pairs(pattern, actual) {
        if let Some(argument) = types.get_mut(param) {
            argument.get_or_insert((actual, span));
        }
    }
}

fn substitute(ty: &Type, types: &TypeArguments, lifetimes: &BTreeMap<&str, &str>) -> Type {
    let actual = |name: &str| {
        types
            .get(name)
            .and_then(Option::as_ref)
            .map_or_else(|| bare_type_name(name), |(ty, _)| ty.clone())
    };
    let apply = |target: &TypeName| {
        if target.args.is_empty() {
            actual(&target.name)
        } else {
            TypeName {
                name: target.name.clone(),
                args: target.args.iter().map(|arg| actual(arg).name).collect(),
            }
        }
    };
    match ty {
        Type::Plain(name) => Type::Plain(actual(name).name),
        Type::Ref {
            lifetime,
            mutable,
            target,
        } => Type::Ref {
            lifetime: lifetimes
                .get(lifetime.as_str())
                .copied()
                .unwrap_or(lifetime)
                .into(),
            mutable: *mutable,
            target: apply(target),
        },
        Type::Own(target) => Type::Own(apply(target)),
        Type::ByteView { lifetime } => Type::ByteView {
            lifetime: lifetimes
                .get(lifetime.as_str())
                .copied()
                .unwrap_or(lifetime)
                .into(),
        },
        Type::TaskStep { kind, output } => Type::TaskStep {
            kind: kind.clone(),
            output: Box::new(substitute(output, types, lifetimes)),
        },
        Type::Enum { .. } | Type::Task { .. } => ty.clone(),
    }
}

pub(crate) enum ScalarBits {
    Pack,
    Unpack,
}

impl ScalarBits {
    pub fn types<'a>(&self, ty: &'a str) -> (&'a str, &'a str) {
        match self {
            Self::Pack => (ty, "u64"),
            Self::Unpack => ("u64", ty),
        }
    }
}

pub(crate) struct Intrinsic {
    pub operand: &'static str,
    pub operator: ScalarOperator,
}

#[derive(Clone, Copy)]
pub(crate) enum ScalarOperator {
    Less,
    Equal,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    BitAnd,
}

impl Intrinsic {
    pub(crate) fn comptime_u32(&self) -> bool {
        self.operand == "u32" && matches!(self.operator, ScalarOperator::Less | ScalarOperator::Add)
    }

    pub fn result(&self) -> &'static str {
        match self.operator {
            ScalarOperator::Less | ScalarOperator::Equal => "bool",
            _ => self.operand,
        }
    }
}

pub(crate) fn intrinsic(name: &str, standard: bool) -> Option<Intrinsic> {
    let (operator, operand) = match name {
        "less_u32" => (ScalarOperator::Less, "u32"),
        "add_wrapping_u32" => (ScalarOperator::Add, "u32"),
        _ if standard => {
            let (operator, operand) = name.strip_prefix("primitive_")?.split_once('_')?;
            let operator = match operator {
                "lt" => ScalarOperator::Less,
                "eq" => ScalarOperator::Equal,
                "add" => ScalarOperator::Add,
                "sub" => ScalarOperator::Subtract,
                "mul" => ScalarOperator::Multiply,
                "div" => ScalarOperator::Divide,
                "rem" => ScalarOperator::Remainder,
                "and" => ScalarOperator::BitAnd,
                _ => return None,
            };
            let operand = match operand {
                "u8" => "u8",
                "u16" => "u16",
                "u32" => "u32",
                "u64" => "u64",
                "usize" => "usize",
                "f32" if matches!(operator, ScalarOperator::Less | ScalarOperator::Equal) => "f32",
                "f64" if matches!(operator, ScalarOperator::Less | ScalarOperator::Equal) => "f64",
                _ => return None,
            };
            (operator, operand)
        }
        _ => return None,
    };
    Some(Intrinsic { operand, operator })
}
