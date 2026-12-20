use std::collections::{BTreeMap, BTreeSet};

use crate::{
    ast::*,
    diagnostics::{Diagnostic, Diagnostics, Span},
    generics::{bounds_of, implies_copy, numeric_bound},
    incremental::{key, Interfaces, Key, TaskKind},
    lexer::{integer_value, FLOAT_TYPES, INTEGER_TYPES},
    project::Functions,
    IncrementalCache,
};

mod aggregates;
mod byte_views;
mod calls;
mod concurrency;
mod expressions;
mod flow;
pub(crate) mod liveness;
mod slices;
pub(crate) mod traits;
use aggregates::PlaceKey;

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
    let [buffer, argument, context] = &function.params[..] else {
        return false;
    };
    let valid_lifetime = match &function.formals[..] {
        [] => buffer
            .ty
            .lifetime()
            .is_some_and(|lt| lt.starts_with("@param:")),
        [Formal::Lifetime(region)] => buffer.ty.lifetime() == Some(region.as_str()),
        _ => false,
    };
    valid_lifetime
        && function.body.is_some()
        && !function.kind.is_task()
        && function.effects.is_empty()
        && !function.params.iter().any(|p| p.comptime)
        && buffer.ty.is_mut_byte_slice()
        && argument.ty == plain("u32")
        && context.ty == plain("u64")
        && function.result == plain("u32")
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
    Param {
        name: String,
        path: Vec<PlaceKey>,
    },
    Local {
        loan: LoanId,
        binding: String,
        path: Vec<PlaceKey>,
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
    moved_parts: BTreeSet<Vec<PlaceKey>>,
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

enum BorrowKind<'a> {
    Named(&'a str),
    Temporary(&'a str),
    SliceRange {
        lifetime: &'a str,
        source: &'a Expr,
        start: &'a Expr,
        end: &'a Expr,
    },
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
    ty.name == "Native" && matches!(ty.args.as_slice(), [Type::Plain(_)])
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
            && ty
                .args
                .iter()
                .all(|arg| matches!(arg, Type::Plain(name) if copy(name)))
}

pub fn check(program: &Program, diagnostics: &mut Diagnostics) {
    check_with_options(program, &CheckOptions::default(), diagnostics);
}

pub fn check_with_options(
    program: &Program,
    options: &CheckOptions,
    diagnostics: &mut Diagnostics,
) {
    let mut functions = Functions::single(program, diagnostics);
    functions.usize_bits = options.usize_bits;
    check_functions(&functions, options, diagnostics, None);
}

// Function-local expression IDs and token offsets survive whitespace and comment edits.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(crate) struct InferredTypes {
    pub calls: BTreeMap<usize, Vec<Type>>,
    pub generic_callees: BTreeMap<usize, (Key, String)>,
    pub runtime_parameters: BTreeSet<String>,
    pub callee_parameters: BTreeMap<usize, BTreeSet<String>>,
    pub integers: BTreeMap<usize, String>,
    pub task_operations: BTreeSet<usize>,
    pub expression_types: BTreeMap<usize, Type>,
    pub array_index_limits: BTreeMap<usize, u32>,
    pub place_types: BTreeMap<usize, Type>,
    pub projection_bases: BTreeMap<usize, Type>,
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
            || matches!(decl.name.as_str(), "Self" | "Str" | "Native")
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
    if let Err(error) = crate::generics::prepare_layouts(functions) {
        diagnostics.push(*error);
        return Vec::new();
    }
    aggregates::validate_structs(functions, options, diagnostics);
    traits::validate_trait_impls(functions, options, diagnostics);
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
    if diagnostics.is_empty() {
        crate::generics::runtime_parameters(functions, &mut inferred_types);
        if let Err(diagnostic) = crate::generics::check_instances(functions, &inferred_types) {
            diagnostics.push(*diagnostic);
        }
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
            .compile_time_value_typed(
                self.function.span.file,
                &self.constants,
                &self.inferred_types.expression_types,
                condition,
            )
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
        self.lifetime_param(name)
            || env.regions.contains_key(name)
            || (name.starts_with("@param:")
                && self
                    .function
                    .params
                    .iter()
                    .any(|p| p.ty.lifetime() == Some(name)))
    }

    fn type_parameter_bounds(&self, name: &str) -> Option<&[String]> {
        bounds_of(&self.function.formals, name)
    }

    fn copy_type(&self, name: &str) -> bool {
        name == "unit"
            || scalar(name)
            || self.type_parameter_bounds(name).is_some_and(implies_copy)
            || matches!(self.resolve_type(&plain(name)), Type::Enum { id, .. } if !self.functions.enums[id].owns_resources())
    }

    fn copy_value_type(&self, name: &str) -> bool {
        name == "Str" || self.copy_type(name)
    }

    fn resource_type(&self, ty: &TypeName) -> bool {
        resource_type(self.options, ty, |arg| self.copy_type(arg))
    }

    fn check_type(&mut self, env: &Env, ty: &Type, span: Span) -> bool {
        if let Some(lifetime) = ty.lifetime() {
            if !self.visible_lifetime(env, lifetime) {
                if lifetime.is_empty() {
                    self.error(
                        span,
                        "B001",
                        "cannot infer a borrow lifetime without an origin",
                    );
                } else {
                    self.error(span, "B001", format!("unknown lifetime `'{lifetime}`"));
                }
                return false;
            }
        }
        if matches!(ty, Type::Struct { .. } | Type::Array { .. }) {
            if let Err(error) =
                crate::generics::check_complexity(self.functions, ty, &BTreeMap::new(), span)
            {
                self.diagnostics.push(*error);
                return false;
            }
        }
        let valid = match ty {
            Type::Plain(name) => {
                thread_entry_type(name)
                    || task_capability(name)
                    || self.copy_value_type(name)
                    || self.type_parameter_bounds(name).is_some()
                    || self
                        .functions
                        .find_enum(self.function.span.file, name)
                        .is_some()
                    || self
                        .functions
                        .find_struct(self.function.span.file, name)
                        .is_some_and(|_| {
                            let resolved = self.resolve_type(ty);
                            self.check_type(env, &resolved, span)
                        })
            }
            Type::Struct { id, args, .. } => {
                let declaration = self.functions.structs[*id];
                if declaration.formals.len() != args.len() {
                    self.error(
                        span,
                        "T001",
                        format!(
                            "type `{ty}` expects {} type argument(s)",
                            declaration.formals.len()
                        ),
                    );
                    false
                } else {
                    let mut valid = true;
                    for (formal, actual) in declaration.formals.iter().zip(args.iter()) {
                        if let Formal::Type { name, bounds } = formal {
                            valid &= self.check_type_argument(env, actual, bounds, span);
                            for bound in bounds {
                                if let Err(reason) =
                                    self.bounds().check(declaration.span.file, bound, actual)
                                {
                                    self.error(span, "T001", format!("type argument `{actual}` does not satisfy `{name}: {bound}`: {reason}"));
                                    valid = false;
                                }
                            }
                        }
                    }
                    valid
                }
            }
            Type::Enum { .. } => true,
            Type::Applied { .. } => {
                let resolved = self.resolve_type(ty);
                if matches!(resolved, Type::Struct { .. }) {
                    self.check_type(env, &resolved, span)
                } else {
                    false
                }
            }
            Type::Slice { element, .. } => self.check_type(env, element, span),
            Type::Array { element, .. } => self.check_type(env, element, span),
            Type::Task { .. } => false,
            Type::TaskStep { kind, output } => {
                (matches!(&**output, Type::Plain(name) if self.copy_type(name))
                    || matches!(self.resolve_type(output), Type::Enum { id, .. }
                        if !self.functions.enums[id].owns_resources()))
                    && !matches!(kind, TaskStepKind::Coroutine(item) if !task_scalar(item))
            }
            Type::Own(name) => self.resource_type(name),
            Type::Ref { target, .. } if self.resource_type(target) => true,
            Type::Ref { target, .. } => {
                let target_type = self
                    .functions
                    .resolve_type(self.function.span.file, &target.as_type());
                self.check_type(env, &target_type, span)
            }
        };
        if !valid {
            self.error(span, "N001", format!("unknown type {ty}"));
        }
        valid
    }

    fn bounds(&self) -> traits::Bounds<'_> {
        traits::Bounds {
            functions: self.functions,
            formals: &self.function.formals,
            file: self.function.span.file,
        }
    }

    fn satisfies_bound(&self, bound: &str, ty: &Type) -> bool {
        self.bounds()
            .check(self.function.span.file, bound, &self.resolve_type(ty))
            .is_ok()
    }

    fn check_type_argument(&mut self, env: &Env, ty: &Type, bounds: &[String], span: Span) -> bool {
        if !bounds.is_empty()
            && bounds.iter().all(|b| Capability::from_bound(b).is_some())
            && ty.as_name().is_some_and(|t| self.resource_type(&t))
        {
            return true;
        }
        if let Type::Array { element, .. } = ty {
            return self.check_type_argument(env, element, &[], span);
        }
        if !matches!(
            ty,
            Type::Plain(_) | Type::Struct { .. } | Type::Enum { .. } | Type::Own(_)
        ) {
            self.error(span, "T001", format!("unsupported type argument `{ty}`"));
            return false;
        }
        self.check_type(env, ty, span)
    }
}

type TypeArguments = BTreeMap<String, Option<(Type, Span)>>;

fn reference_target(ty: &Type) -> Option<TypeName> {
    match ty {
        Type::Plain(name) if thread_entry_type(name) => None,
        Type::Own(target) => Some(target.clone()),
        _ => ty.as_name(),
    }
}

fn type_argument_pairs<'a>(pattern: &'a Type, actual: &Type) -> Vec<(&'a str, Type)> {
    fn collect<'a>(pattern: &'a Type, actual: &Type, output: &mut Vec<(&'a str, Type)>) {
        let (patterns, arguments) = match (pattern, actual) {
            (Type::Plain(name), ty) => {
                output.push((name.as_str(), ty.clone()));
                return;
            }
            (
                Type::Applied { name, args },
                Type::Struct {
                    name: other,
                    args: actuals,
                    ..
                }
                | Type::Applied {
                    name: other,
                    args: actuals,
                },
            ) if name == other => (args, actuals),
            (
                Type::Struct { id, args, .. },
                Type::Struct {
                    id: other,
                    args: actuals,
                    ..
                },
            ) if id == other => (args, actuals),
            (Type::Array { element: a, .. }, Type::Array { element: b, .. })
            | (Type::TaskStep { output: a, .. }, Type::TaskStep { output: b, .. })
            | (Type::Slice { element: a, .. }, Type::Slice { element: b, .. }) => {
                return collect(a, b, output)
            }
            (Type::Own(a), Type::Own(b))
            | (Type::Ref { target: a, .. }, Type::Ref { target: b, .. }) => {
                if a.args.is_empty() {
                    output.push((&a.name, b.as_type()));
                    return;
                }
                if a.name != b.name {
                    return;
                }
                (&a.args, &b.args)
            }
            _ => return,
        };
        for (pattern, actual) in patterns.iter().zip(arguments) {
            collect(pattern, actual, output);
        }
    }
    let mut output = Vec::new();
    collect(pattern, actual, &mut output);
    output
}

fn infer_type_arguments(types: &mut TypeArguments, pattern: &Type, actual: &Type, span: Span) {
    for (param, actual) in type_argument_pairs(pattern, actual) {
        if let Some(argument) = types.get_mut(param) {
            argument.get_or_insert((actual, span));
        }
    }
}

fn substitute(ty: &Type, types: &TypeArguments, lifetimes: &BTreeMap<&str, &str>) -> Type {
    let mut ty = ty.replace_types(&|name| Some(types.get(name)?.as_ref()?.0.clone()));
    if let Type::Ref { lifetime, .. } | Type::Slice { lifetime, .. } = &mut ty {
        if let Some(actual) = lifetimes.get(lifetime.as_str()) {
            *lifetime = (*actual).to_owned();
        }
    }
    ty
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
                "f32" => "f32",
                "f64" => "f64",
                _ => return None,
            };
            (operator, operand)
        }
        _ => return None,
    };
    Some(Intrinsic { operand, operator })
}
