use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::{self, Write},
};

use serde::{Deserialize, Serialize};
mod builtins;

use builtins::Runtime;

use crate::{
    ast::*,
    checker::{check_functions, CheckOptions, ScalarBits, ScalarOperator},
    diagnostics::{Diagnostic, Diagnostics, Span},
    incremental::{Interfaces, Key, TaskKind},
    lexer::{integer_value, FLOAT_TYPES, INTEGER_TYPES},
    parse_source,
    project::Functions,
    IncrementalCache,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompileMode {
    /// Require an entry point suitable for native linking.
    Executable,
    /// Emit a module, adding a native entry point if the source defines one.
    Module,
}

/// Check a single source file and lower it to LLVM IR for the host pointer width.
pub fn compile_source(source: &str, mode: CompileMode) -> Result<String, Diagnostics> {
    let mut diagnostics = Diagnostics::default();
    let program = parse_source(source, 0, &mut diagnostics);
    if diagnostics.is_empty() {
        let mut functions = Functions::single(&program, &mut diagnostics);
        functions.inferred_types =
            check_functions(&functions, &CheckOptions::default(), &mut diagnostics, None);
        if diagnostics.is_empty() {
            return compile_functions(&functions, mode);
        }
    }
    diagnostics.sort();
    Err(diagnostics)
}

pub(crate) fn compile_functions(
    functions: &Functions<'_>,
    mode: CompileMode,
) -> Result<String, Diagnostics> {
    compile_module(functions, mode, None)
}

pub(crate) fn compile_functions_incremental(
    functions: &Functions<'_>,
    mode: CompileMode,
    cache: &mut IncrementalCache,
    inputs: &[Option<Key>],
) -> Result<String, Diagnostics> {
    compile_module(
        functions,
        mode,
        Some((cache, inputs, Interfaces::new(functions))),
    )
}

fn compile_module(
    functions: &Functions<'_>,
    mode: CompileMode,
    mut incremental: Option<(&mut IncrementalCache, &[Option<Key>], Interfaces)>,
) -> Result<String, Diagnostics> {
    let main = functions
        .definitions
        .iter()
        .copied()
        .enumerate()
        .find(|(_, function)| function.span.file == 0 && function.name == "main");
    let entry = main.filter(|(_, function)| {
        let mut capabilities = BTreeSet::new();
        function.body.is_some()
            && !matches!(function.kind, FunctionKind::Coroutine(..))
            && (function.kind != FunctionKind::Async
                || function
                    .params
                    .iter()
                    .all(|param| matches!(&param.ty, Type::Plain(name) if task_capability(name))))
            && function.formals.is_empty()
            && function.params.iter().all(|param| {
                !param.comptime
                    && entry_capability(&param.ty).is_some_and(|name| capabilities.insert(name))
            })
            && matches!(&function.result, Type::Plain(name) if name == "unit" || name == "u32")
    });
    if mode == CompileMode::Executable && entry.is_none() {
        return Err(Diagnostics {
            items: vec![Diagnostic::error(
                main.map_or(Span::new(0, 0), |(_, function)| function.span),
                "C001",
                "an executable requires `main` returning `unit` or `u32`, with at most one parameter of each supported entry capability",
            )],
        });
    }

    let mut module = Module::new(functions);
    let mut ir = String::from("source_filename = \"akrilogos\"\n");
    if functions.target.triple != "unsupported-host" {
        writeln!(ir, "target triple = \"{}\"", functions.target.triple).unwrap();
    }
    ir.push('\n');
    for (index, function) in functions.definitions.iter().enumerate() {
        if function.abi == Abi::Builtin {
            continue;
        }
        if function.body.is_none() {
            if functions.target.triple == "unsupported-host" {
                return Err(Diagnostics {
                    items: vec![Diagnostic::error(
                        function.span,
                        "C002",
                        "unsupported target for C ABI imports",
                    )],
                });
            }
            let result = foreign_result(&function.result);
            let params = foreign_parameters(function);
            let symbol = native_symbol(function, functions.target);
            let abi = if function.abi == Abi::C { "ccc " } else { "" };
            writeln!(ir, "declare {abi}{result} @{symbol}({params})").unwrap();
        } else if (mode == CompileMode::Module || entry.is_some_and(|(root, _)| index == root))
            && type_arguments(function).next().is_none()
            && !function.params.iter().any(|param| param.comptime)
        {
            module.intern(Instance {
                function: index,
                types: Vec::new(),
                constants: Vec::new(),
            });
        }
    }
    if let Some((_, main)) = entry {
        for param in &main.params {
            if let Some(stream) = Runtime::entry_stream(&param.ty) {
                module.runtime.insert(stream);
            }
        }
    }
    let mut flush = None;
    let mut index = 0;
    // Count the final worklist, including instances discovered through cached fragments.
    let mut specialization_counts = BTreeMap::new();
    loop {
        // Only programs with reachable stdout access need the exit flush.
        // Wait until cached fragments have also contributed their globals.
        if index == module.instances.len()
            && entry.is_some()
            && flush.is_none()
            && module.runtime.contains(&Runtime::Stdout)
        {
            flush = functions
                .definitions
                .iter()
                .position(|f| functions.is_standard(f.span.file) && f.name == "flush_stdout")
                .map(|function| {
                    module.intern(Instance {
                        function,
                        types: vec![],
                        constants: vec![],
                    })
                });
        }
        let Some(instance) = module.instances.get(index).cloned() else {
            break;
        };
        if !instance.constants.is_empty() {
            let count = specialization_counts.entry(instance.function).or_insert(0);
            *count += 1;
            if *count > 1024 {
                let function = functions.definitions[instance.function];
                return Err(Diagnostics {
                    items: vec![Diagnostic::error(
                        function.span,
                        "T002",
                        format!(
                            "more than 1024 compile-time specializations of `{}`",
                            function.name
                        ),
                    )],
                });
            }
        }
        if let Some((cache, inputs, interfaces)) = &mut incremental {
            if let Some(body) = inputs[instance.function] {
                let file = functions.definitions[instance.function].span.file;
                let fragment = cache.task(
                    TaskKind::Generate,
                    (
                        functions.target.triple,
                        functions.module_key(file),
                        body,
                        &instance.types,
                        &instance.constants,
                        &functions.inferred_types[instance.function],
                    ),
                    functions,
                    interfaces,
                    || (Fragment::generate(functions, &instance), true),
                );
                fragment.append(&mut module, index, &mut ir);
                index += 1;
                continue;
            }
            cache.recomputed(TaskKind::Generate);
        }
        FunctionIr::new(&mut module, &instance).emit(index, &mut ir);
        index += 1;
    }
    if module
        .instances
        .iter()
        .any(|instance| functions.definitions[instance.function].kind.is_task())
    {
        let size = scalar_type("usize");
        writeln!(ir, "declare ptr @ak_task_runtime_alloc(ptr, {size})").unwrap();
        writeln!(ir, "declare void @ak_task_runtime_free(ptr, ptr)").unwrap();
        writeln!(ir, "declare i64 @ak_task_runtime_deadline(ptr, i64)").unwrap();
        writeln!(
            ir,
            "declare zeroext i1 @ak_task_runtime_wait_until(ptr, ptr, i64)"
        )
        .unwrap();
        writeln!(ir, "declare void @ak_task_runtime_wait(ptr, i64)").unwrap();
    }
    ir.push_str(&module.string_globals);

    if let Some((function, entry)) = entry {
        let index = module.ids[&Instance {
            function,
            types: Vec::new(),
            constants: Vec::new(),
        }];
        for param in &entry.params {
            if matches!(&param.ty, Type::Plain(name) if task_capability(name)) {
                let symbol = entry_capability(&param.ty).unwrap();
                writeln!(ir, "declare ptr @{symbol}()").unwrap();
            }
        }
        writeln!(ir, "define i32 @main() {{\nentry:").unwrap();
        let mut args = Vec::new();
        let mut clock = "null".to_string();
        for (param_index, param) in entry.params.iter().enumerate() {
            let symbol = entry_capability(&param.ty).unwrap();
            if matches!(param.ty, Type::Own(_)) {
                args.push(format!("ptr @{symbol}"));
                continue;
            }
            writeln!(ir, "  %stream{param_index} = call ccc ptr @{symbol}()").unwrap();
            if param.ty == Type::Plain(TASK_CLOCK.into()) {
                clock = format!("%stream{param_index}");
            }
            args.push(format!("ptr %stream{param_index}"));
        }
        let args = args.join(", ");
        let cleanup = flush
            .map(|id| format!("  call i1 @ak.{id}()\n"))
            .unwrap_or_default();
        if entry.kind == FunctionKind::Async {
            writeln!(ir, "  %frame = alloca %ak.{index}.frame").unwrap();
            let init_args = if args.is_empty() {
                String::new()
            } else {
                format!(", {args}")
            };
            writeln!(
                ir,
                "  call void @ak.{index}.init(ptr %frame, ptr null{init_args})"
            )
            .unwrap();
            writeln!(ir, "  %wake = alloca i64").unwrap();
            writeln!(
                ir,
                "  br label %poll
poll:"
            )
            .unwrap();
            let step_type = task_step_type(functions, entry, &BTreeMap::new());
            writeln!(ir, "  store i64 -1, ptr %wake").unwrap();
            writeln!(
                ir,
                "  %step = call {step_type} @ak.{index}(ptr %frame, ptr %wake, i8 0)"
            )
            .unwrap();
            writeln!(ir, "  %tag = extractvalue {step_type} %step, 0").unwrap();
            writeln!(ir, "  %ready = icmp eq i32 %tag, 1").unwrap();
            writeln!(
                ir,
                "  br i1 %ready, label %ready_exit, label %check_wake
check_wake:
  %deadline = load i64, ptr %wake
  %immediate = icmp eq i64 %deadline, 0
  br i1 %immediate, label %poll, label %wait
wait:
  call void @ak_task_runtime_wait(ptr {clock}, i64 %deadline)
  br label %poll
ready_exit:"
            )
            .unwrap();
            if entry.result == Type::Plain("unit".into()) {
                writeln!(ir, "{cleanup}  ret i32 0").unwrap();
            } else {
                writeln!(
                    ir,
                    "  %result = extractvalue {step_type} %step, 2
{cleanup}  ret i32 %result"
                )
                .unwrap();
            }
        } else if entry.result == Type::Plain("unit".into()) {
            writeln!(ir, "  call i8 @ak.{index}({args})\n{cleanup}  ret i32 0").unwrap();
        } else {
            writeln!(
                ir,
                "  %status = call i32 @ak.{index}({args})\n{cleanup}  ret i32 %status"
            )
            .unwrap();
        }
        writeln!(ir, "}}").unwrap();
    }
    builtins::emit_globals(&module, &mut ir);
    if module.frame_layouts.is_empty() {
        return Ok(ir);
    }
    let mut output = String::new();
    // LLVM must see the complete frame types before the first alloca or GEP.
    let (header, definitions) = ir.split_once("\n\n").unwrap();
    writeln!(output, "{header}\n").unwrap();
    output.push_str(&module.frame_layouts);
    output.push_str(definitions);
    Ok(output)
}

fn entry_capability(ty: &Type) -> Option<&'static str> {
    match ty {
        Type::Plain(name) if name == TASK_ALLOCATOR => Some("ak_task_runtime_entry_allocator"),
        Type::Plain(name) if name == TASK_CLOCK => Some("ak_task_runtime_entry_clock"),
        _ => Runtime::entry_stream(ty).map(Runtime::symbol),
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Instance {
    function: usize,
    types: Vec<&'static str>,
    constants: Vec<u64>,
}

struct Module<'a> {
    functions: &'a Functions<'a>,
    ids: BTreeMap<Instance, usize>,
    instances: Vec<Instance>,
    strings: BTreeMap<String, usize>,
    string_globals: String,
    frame_layouts: String,
    runtime: BTreeSet<Runtime>,
}

impl<'a> Module<'a> {
    fn new(functions: &'a Functions<'a>) -> Self {
        Self {
            functions,
            ids: BTreeMap::new(),
            instances: Vec::new(),
            strings: BTreeMap::new(),
            string_globals: String::new(),
            frame_layouts: String::new(),
            runtime: BTreeSet::new(),
        }
    }

    fn intern(&mut self, instance: Instance) -> usize {
        // Reserve the symbol before emitting the body so recursion reuses it.
        let next = self.instances.len();
        let id = *self.ids.entry(instance.clone()).or_insert(next);
        if id == next {
            self.instances.push(instance);
        }
        id
    }

    fn intern_string(&mut self, text: &str) -> Value {
        let next = self.strings.len();
        let id = *self.strings.entry(text.to_owned()).or_insert(next);
        if id == next {
            let size_type = scalar_type("usize");
            let len = text.len();
            // The native adapter reads the length followed by the UTF-8 bytes.
            writeln!(
                self.string_globals,
                "@ak.str.{id} = private unnamed_addr constant {{ {size_type}, [{len} x i8] }} {{"
            )
            .unwrap();
            write!(self.string_globals, "  {size_type} {len}, [{len} x i8] c\"").unwrap();
            for byte in text.bytes() {
                write!(self.string_globals, "\\{byte:02X}").unwrap();
            }
            writeln!(self.string_globals, "\"\n}}\n").unwrap();
        }
        Value::new("ptr", format!("@ak.str.{id}"))
    }
}

// Persist fragment-local symbol numbers so cache hits keep the same ordering
// and reachability as an uninterrupted code generation pass.
#[derive(Deserialize, Serialize)]
pub(crate) struct Fragment {
    ir: String,
    frame_layout: String,
    callees: Vec<StoredInstance>,
    strings: Vec<String>,
    runtime: BTreeSet<Runtime>,
}

#[derive(Deserialize, Serialize)]
struct StoredInstance {
    module: Key,
    name: String,
    types: Vec<String>,
    constants: Vec<u64>,
}

impl Fragment {
    fn generate(functions: &Functions<'_>, instance: &Instance) -> Self {
        let mut module = Module::new(functions);
        module.intern(instance.clone());
        let mut ir = String::new();
        FunctionIr::new(&mut module, instance).emit(0, &mut ir);
        let callees = module
            .instances
            .into_iter()
            .skip(1)
            .map(|callee| {
                let function = functions.definitions[callee.function];
                StoredInstance {
                    module: functions.module_key(function.span.file),
                    name: function.name.clone(),
                    types: callee.types.into_iter().map(String::from).collect(),
                    constants: callee.constants,
                }
            })
            .collect();
        let mut strings = module.strings.into_iter().collect::<Vec<_>>();
        strings.sort_unstable_by_key(|(_, id)| *id);
        Self {
            ir,
            frame_layout: module.frame_layouts,
            callees,
            strings: strings.into_iter().map(|(text, _)| text).collect(),
            runtime: module.runtime,
        }
    }

    fn append(&self, module: &mut Module<'_>, index: usize, output: &mut String) {
        let mut symbols = vec![index];
        symbols.extend(self.callees.iter().map(|callee| {
            let file = module.functions.file_for_key(&callee.module).unwrap();
            let function = module
                .functions
                .lookup_function(file, &callee.name)
                .unwrap();
            module.intern(Instance {
                function,
                types: callee.types.iter().map(|ty| instance_type(ty)).collect(),
                constants: callee.constants.clone(),
            })
        }));
        let strings = self
            .strings
            .iter()
            .map(|text| module.intern_string(text))
            .collect::<Vec<_>>();
        module.runtime.extend(&self.runtime);

        Self::remap(
            &self.frame_layout,
            &symbols,
            &strings,
            &mut module.frame_layouts,
        );
        Self::remap(&self.ir, &symbols, &strings, output);
    }

    fn remap(mut remaining: &str, symbols: &[usize], strings: &[Value], output: &mut String) {
        // All @ak.* and %ak.* references are emitted by this backend.
        // Foreign identifiers cannot contain dots and literal bytes live in globals.
        while let Some((before, symbol)) = remaining.split_once("ak.") {
            output.push_str(before);
            let (is_string, number) = match symbol.strip_prefix("str.") {
                Some(number) => (true, number),
                None => (false, symbol),
            };
            let end = number
                .find(|ch: char| !ch.is_ascii_digit())
                .unwrap_or(number.len());
            let id: usize = number[..end].parse().unwrap();
            if is_string {
                output.push_str(strings[id].operand.strip_prefix('@').unwrap());
            } else {
                write!(output, "ak.{}", symbols[id]).unwrap();
            }
            remaining = &number[end..];
        }
        output.push_str(remaining);
    }
}

fn instance_type(ty: &str) -> &'static str {
    ["unit", "bool"]
        .into_iter()
        .chain(INTEGER_TYPES.iter().copied())
        .chain(FLOAT_TYPES.iter().copied())
        .find(|name| *name == ty)
        .expect("instantiated type satisfies Copy")
}

type IrType = &'static str;

const TAGGED_VALUE: IrType = "{ i32, i64 }";
const TASK_FINISHED: i32 = -1;
const BYTE_VIEW: IrType = "{ ptr, i32 }";

#[derive(Clone, Copy, PartialEq, Eq)]
enum ValueType {
    Simple(IrType),
    EnumPayload(usize),
    OwnedEnumPayload { scalars: usize, resources: usize },
    TaskStep { item: IrType, output: TaskOutput },
}

impl From<IrType> for ValueType {
    fn from(ty: IrType) -> Self {
        Self::Simple(ty)
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Simple(ty) => formatter.write_str(ty),
            Self::EnumPayload(count) => write!(formatter, "{{ i32, [{count} x i64] }}"),
            Self::OwnedEnumPayload { scalars, resources } => {
                write!(
                    formatter,
                    "{{ i32, [{scalars} x i64], [{resources} x ptr] }}"
                )
            }
            Self::TaskStep { item, output } => write!(formatter, "{{ i32, {item}, {output} }}"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TaskOutput {
    Scalar(IrType),
    Enum(usize, usize),
}

impl TaskOutput {
    fn value_type(self) -> ValueType {
        match self {
            Self::Scalar(ty) => ty.into(),
            Self::Enum(_, fields) => enum_layout(fields),
        }
    }
}

impl fmt::Display for TaskOutput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.value_type().fmt(formatter)
    }
}

fn task_input_type(kind: &FunctionKind) -> IrType {
    match kind {
        FunctionKind::Coroutine(_, input) => scalar_type(input),
        _ => scalar_type("unit"),
    }
}

fn task_step_type(
    functions: &Functions<'_>,
    function: &Function,
    types: &BTreeMap<&str, &str>,
) -> ValueType {
    task_step_layout(
        functions,
        function.span.file,
        types,
        &match &function.kind {
            FunctionKind::Async => TaskStepKind::Poll,
            FunctionKind::Coroutine(item, _) => TaskStepKind::Coroutine(item.clone()),
            FunctionKind::Sync => unreachable!(),
        },
        &function.result,
    )
}

fn task_step_layout(
    functions: &Functions<'_>,
    file: usize,
    types: &BTreeMap<&str, &str>,
    kind: &TaskStepKind,
    output: &Type,
) -> ValueType {
    let item = match kind {
        TaskStepKind::Poll | TaskStepKind::Timeout => scalar_type("unit"),
        TaskStepKind::Coroutine(ty) => scalar_type(ty),
    };
    let Type::Plain(name) = output else {
        unreachable!("checked task result is a scalar or enum")
    };
    let output = match functions.find_enum(file, name) {
        Some(id) => TaskOutput::Enum(id, max_enum_fields(functions.enums[id])),
        None => TaskOutput::Scalar(scalar_type(resolve_type(types, name))),
    };
    ValueType::TaskStep { item, output }
}

fn max_enum_fields(decl: &EnumDecl) -> usize {
    decl.variants
        .iter()
        .map(|variant| variant.payload.len())
        .max()
        .unwrap()
}

fn enum_type(decl: &EnumDecl) -> ValueType {
    if decl.owns_resources() {
        let mut scalars = 0;
        let mut resources = 0;
        for variant in &decl.variants {
            let owned = variant
                .payload
                .iter()
                .filter(|ty| matches!(ty, Type::Own(_)))
                .count();
            scalars = scalars.max(variant.payload.len() - owned);
            resources = resources.max(owned);
        }
        ValueType::OwnedEnumPayload { scalars, resources }
    } else {
        enum_layout(max_enum_fields(decl))
    }
}

fn enum_layout(fields: usize) -> ValueType {
    match fields {
        0 => "i32".into(),
        1 => TAGGED_VALUE.into(),
        count => ValueType::EnumPayload(count),
    }
}

fn enum_field_indices(ty: ValueType, fields: &[Type]) -> impl Iterator<Item = String> + '_ {
    let mut scalar_index = 0;
    let mut resource_index = 0;
    fields.iter().map(move |field| {
        let owned = matches!(field, Type::Own(_));
        let index = if owned {
            &mut resource_index
        } else {
            &mut scalar_index
        };
        let field = match ty {
            ValueType::OwnedEnumPayload { .. } if owned => format!("2, {index}"),
            ValueType::EnumPayload(_) | ValueType::OwnedEnumPayload { .. } => {
                format!("1, {index}")
            }
            _ => "1".into(),
        };
        *index += 1;
        field
    })
}

fn scalar_type(name: &str) -> IrType {
    match name {
        "Str" => "ptr",
        "bool" => "i1",
        "unit" | "u8" => "i8",
        "u16" => "i16",
        "u32" => "i32",
        "u64" => "i64",
        "f32" => "float",
        "f64" => "double",
        "usize" => match usize::BITS {
            16 => "i16",
            32 => "i32",
            64 => "i64",
            _ => unreachable!("unsupported host pointer width"),
        },
        _ => unreachable!("unresolved scalar type {name}"),
    }
}

fn resolve_type<'a>(types: &BTreeMap<&'a str, &'a str>, name: &'a str) -> &'a str {
    types.get(name).copied().unwrap_or(name)
}

fn ir_type(types: &BTreeMap<&str, &str>, ty: &Type) -> IrType {
    match ty {
        Type::Plain(name) if crate::checker::thread_entry_type(name) || task_capability(name) => {
            "ptr"
        }
        Type::Plain(name) => scalar_type(resolve_type(types, name)),
        Type::Ref { .. } | Type::Own(_) | Type::Task { .. } => "ptr",
        Type::ByteView { .. } => BYTE_VIEW,
        Type::Enum { .. } | Type::TaskStep { .. } => {
            unreachable!("aggregate layout requires type information")
        }
    }
}

fn function_type(
    functions: &Functions<'_>,
    file: usize,
    types: &BTreeMap<&str, &str>,
    ty: &Type,
) -> ValueType {
    if let Type::TaskStep { kind, output } = ty {
        return task_step_layout(functions, file, types, kind, output);
    }
    if let Type::Plain(name) = ty {
        if let Some(id) = functions.find_enum(file, name) {
            return enum_type(functions.enums[id]);
        }
    }
    ir_type(types, ty).into()
}

fn native_symbol(function: &Function, target: crate::Target) -> &str {
    if function.abi == Abi::System && target.triple == "x86_64-apple-darwin" {
        // The 64-bit inode layouts on Intel Darwin have versioned symbols.
        return match function.name.as_str() {
            "stat" => "stat$INODE64",
            "lstat" => "lstat$INODE64",
            "fstat" => "fstat$INODE64",
            "opendir" => "opendir$INODE64",
            "readdir" => "readdir$INODE64",
            other => other,
        };
    }
    &function.name
}

// Darwin arm64 passes variadic arguments on the stack. The trusted
// declaration types the final argument for the checker and call site,
// while LLVM needs the same variadic prototype on declaration and call.
fn foreign_parameters(function: &Function) -> String {
    let mut params = function
        .params
        .iter()
        .map(|param| match &param.ty {
            Type::ByteView { .. } if function.abi == Abi::C => "ptr, i32",
            Type::Plain(name) if function.abi == Abi::C && name == "Str" => "ptr, i64",
            _ => ir_type(&BTreeMap::new(), &param.ty),
        })
        .collect::<Vec<_>>();
    if function.abi == Abi::SystemVararg {
        *params.last_mut().expect("trailing system argument") = "...";
    }
    params.join(", ")
}

fn foreign_result(ty: &Type) -> IrType {
    if matches!(ty, Type::Plain(name) if name == "unit") {
        "void"
    } else {
        ir_type(&BTreeMap::new(), ty)
    }
}

fn type_arguments(function: &Function) -> impl Iterator<Item = &str> {
    function.formals.iter().filter_map(|formal| match formal {
        Formal::Type { name, bound } if bound == "Copy" => Some(name.as_str()),
        _ => None,
    })
}

#[derive(Clone)]
struct Value {
    ty: ValueType,
    operand: String,
    kind: ValueKind,
}

#[derive(Clone, Copy)]
enum ValueKind {
    Plain,
    Enum(usize),
    Reference(ValueType),
    Task(usize),
    TaskStep(&'static [&'static str]),
}

impl Value {
    fn new(ty: impl Into<ValueType>, operand: String) -> Self {
        Self {
            ty: ty.into(),
            operand,
            kind: ValueKind::Plain,
        }
    }

    fn with_kind(mut self, kind: ValueKind) -> Self {
        self.kind = kind;
        self
    }

    fn constant(ty: impl Into<ValueType>, number: u64) -> Self {
        let ty = ty.into();
        let operand = if let Some(bits) = float_integer_type(ty) {
            format!("bitcast ({bits} {number} to {ty})")
        } else {
            number.to_string()
        };
        Self::new(ty, operand)
    }
}

fn task_id(task: &Value) -> usize {
    let ValueKind::Task(id) = task.kind else {
        unreachable!("checked operation requires a task")
    };
    id
}

fn float_integer_type(ty: ValueType) -> Option<IrType> {
    match ty {
        ValueType::Simple("float") => Some("i32"),
        ValueType::Simple("double") => Some("i64"),
        _ => None,
    }
}

fn collect_borrowed_names<'a>(block: &'a Block, names: &mut BTreeSet<&'a str>) {
    fn visit_expr<'a>(expr: &'a Expr, names: &mut BTreeSet<&'a str>) {
        match &expr.kind {
            ExprKind::Unsafe(value)
            | ExprKind::Not(value)
            | ExprKind::IsVariant { value, .. }
            | ExprKind::Await(value)
            | ExprKind::Yield(value)
            | ExprKind::TaskFailure(value) => visit_expr(value, names),
            ExprKind::Conditional {
                condition, yes, no, ..
            } => {
                visit_expr(condition, names);
                visit_expr(yes, names);
                visit_expr(no, names);
            }
            ExprKind::Borrow { name, .. } | ExprKind::TemporaryBorrow { name, .. } => {
                names.insert(name);
            }
            ExprKind::Call { args, .. } | ExprKind::Variant { payload: args, .. } => {
                for arg in args {
                    visit_expr(arg, names);
                }
            }
            _ => {}
        }
    }

    for stmt in &block.statements {
        match stmt {
            Stmt::Bind { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return(value, _)
            | Stmt::Yield(value, _)
            | Stmt::Expr(value) => visit_expr(value, names),
            Stmt::If { condition, yes, no } => {
                visit_expr(condition, names);
                collect_borrowed_names(yes, names);
                collect_borrowed_names(no, names);
            }
            Stmt::Match { value, arms, .. } => {
                visit_expr(value, names);
                for arm in arms {
                    collect_borrowed_names(&arm.body, names);
                }
            }
            Stmt::Loop(body) | Stmt::Region { body, .. } | Stmt::Unroll { body, .. } => {
                collect_borrowed_names(body, names);
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
        }
    }
}

#[derive(Clone)]
struct Local {
    ty: ValueType,
    storage: Storage,
    kind: ValueKind,
}

#[derive(Clone)]
enum Storage {
    Value(String),
    Stack(String),
}

impl Storage {
    fn address(&self) -> &str {
        match self {
            Self::Stack(address) => address,
            Self::Value(_) => unreachable!("addressable locals must have a stack slot"),
        }
    }
}

struct LoopTargets {
    header: usize,
    exit: usize,
    has_break: bool,
    has_continue: bool,
    cleanup_depth: usize,
}

struct TaskFrame {
    id: usize,
    fields: Vec<String>,
    resume_labels: Vec<usize>,
    children: Vec<(usize, usize)>,
}

struct FunctionIr<'a, 'm> {
    module: &'m mut Module<'a>,
    function: &'a Function,
    inferred_types: &'a crate::checker::InferredTypes,
    types: BTreeMap<&'a str, &'a str>,
    constants: BTreeMap<&'a str, u64>,
    cleanups: Vec<Vec<(String, usize)>>,
    scopes: Vec<BTreeMap<&'a str, Local>>,
    suspended_locals: BTreeSet<&'a str>,
    borrowed_names: BTreeSet<&'a str>,
    loops: Vec<LoopTargets>,
    allocas: String,
    body: String,
    next_value: usize,
    next_label: usize,
    current_label: usize,
    task: Option<TaskFrame>,
    poll_wake: Option<&'static str>,
}

impl<'a, 'm> FunctionIr<'a, 'm> {
    fn new(module: &'m mut Module<'a>, instance: &Instance) -> Self {
        let function = module.functions.definitions[instance.function];
        let inferred_types = &module.functions.inferred_types[instance.function];
        Self {
            module,
            function,
            inferred_types,
            types: type_arguments(function)
                .zip(instance.types.iter().copied())
                .collect(),
            constants: function
                .params
                .iter()
                .filter(|param| param.comptime)
                .map(|param| param.name.as_str())
                .zip(instance.constants.iter().copied())
                .collect(),
            cleanups: Vec::new(),
            scopes: vec![BTreeMap::new()],
            suspended_locals: BTreeSet::new(),
            borrowed_names: BTreeSet::new(),
            loops: Vec::new(),
            allocas: String::new(),
            body: String::new(),
            next_value: 0,
            next_label: 0,
            current_label: 0,
            task: None,
            poll_wake: None,
        }
    }

    fn emit(mut self, id: usize, ir: &mut String) {
        if self.function.kind.is_task() {
            self.emit_task(id, ir);
            return;
        }
        let result = self.local_type(&self.function.result);
        let body = self.function.body.as_ref().unwrap();
        // A borrow also makes same-named locals in disjoint scopes addressable.
        collect_borrowed_names(body, &mut self.borrowed_names);
        let mut params = Vec::new();
        for param in &self.function.params {
            let ty = self.local_type(&param.ty);
            let value = if param.comptime {
                Value::constant(ty, self.constants[param.name.as_str()])
            } else {
                let operand = format!("%arg{}", params.len());
                params.push(format!("{ty} {operand}"));
                Value::new(ty, operand)
            };
            let kind = self.value_kind(self.function.span.file, &self.types, &param.ty);
            self.bind_local(&param.name, value.with_kind(kind), false);
        }
        assert!(
            !self.block(body),
            "checked function must terminate its blocks"
        );
        writeln!(
            ir,
            "define internal {result} @ak.{id}({}) {{",
            params.join(", ")
        )
        .unwrap();
        writeln!(ir, "entry:").unwrap();
        ir.push_str(&self.allocas);
        ir.push_str(&self.body);
        writeln!(ir, "}}\n").unwrap();
        // Keep aggregate passing internal. The C entry uses only scalars.
        if crate::checker::buffer_callback(self.function) {
            writeln!(ir, "define internal ccc i32 @ak.{id}.callback(ptr %data, i32 %len, i32 %argument, i64 %context) {{
  %base = insertvalue {BYTE_VIEW} poison, ptr %data, 0
  %view = insertvalue {BYTE_VIEW} %base, i32 %len, 1
  %status = call i32 @ak.{id}({BYTE_VIEW} %view, i32 %argument, i64 %context)
  ret i32 %status
}}").unwrap();
        }
    }

    fn emit_task(mut self, id: usize, ir: &mut String) {
        let body = self.function.body.as_ref().unwrap();
        self.suspended_locals = crate::checker::liveness::Liveness::analyze(
            body,
            self.module.functions,
            self.function.span.file,
        )
        .across_suspensions();
        collect_borrowed_names(body, &mut self.borrowed_names);
        let entry = self.fresh_label();
        self.task = Some(TaskFrame {
            id,
            fields: vec!["i32".into(), "ptr".into()],
            resume_labels: vec![entry],
            children: Vec::new(),
        });
        let mut initialize = String::new();
        let mut arguments = Vec::new();
        for (index, param) in self.function.params.iter().enumerate() {
            let ty = self.local_type(&param.ty);
            let slot = self.frame_slot(ty.to_string());
            writeln!(
                initialize,
                "  %arg_slot{index} = getelementptr %ak.{id}.frame, ptr %frame, i32 0, i32 {}
  store {ty} %arg{index}, ptr %arg_slot{index}",
                index + 2
            )
            .unwrap();
            arguments.push(format!(", {ty} %arg{index}"));
            let kind = self.value_kind(self.function.span.file, &self.types, &param.ty);
            self.scopes[0].insert(
                &param.name,
                Local {
                    ty,
                    storage: Storage::Stack(slot),
                    kind,
                },
            );
        }
        self.label(entry);
        assert!(!self.block(self.function.body.as_ref().unwrap()));
        let frame = self.task.unwrap();
        writeln!(
            self.module.frame_layouts,
            "%ak.{id}.frame = type {{ {} }}",
            frame.fields.join(", ")
        )
        .unwrap();
        for &(field, _) in &frame.children {
            writeln!(
                initialize,
                "  %child_slot{field} = getelementptr %ak.{id}.frame, ptr %frame, i32 0, i32 {field}
  store ptr null, ptr %child_slot{field}"
            )
            .unwrap();
        }
        let size = scalar_type("usize");
        writeln!(
            ir,
            "define internal void @ak.{id}.init(ptr %frame, ptr %allocator{args}) {{
entry:
  store i32 0, ptr %frame
  %allocator_slot = getelementptr %ak.{id}.frame, ptr %frame, i32 0, i32 1
  store ptr %allocator, ptr %allocator_slot
{initialize}  ret void
}}
define internal ptr @ak.{id}.new(ptr %allocator{args}) {{
entry:
  %end = getelementptr %ak.{id}.frame, ptr null, i32 1
  %size = ptrtoint ptr %end to {size}
  %frame = call ptr @ak_task_runtime_alloc(ptr %allocator, {size} %size)
  %failed = icmp eq ptr %frame, null
  br i1 %failed, label %done, label %initialize
initialize:
  call void @ak.{id}.init(ptr %frame, ptr %allocator{args})
  br label %done
done:
  ret ptr %frame
}}",
            args = arguments.concat(),
        )
        .unwrap();
        // Both normal returns and cancellation clean up children before
        // marking a frame finished. A terminal frame only needs deallocation.
        writeln!(
            ir,
            "define internal void @ak.{id}.cancel(ptr %frame) {{
entry:
  %state = load i32, ptr %frame
  %finished = icmp eq i32 %state, {TASK_FINISHED}
  br i1 %finished, label %done, label %cleanup
cleanup:"
        )
        .unwrap();
        for &(field, child) in frame.children.iter().rev() {
            writeln!(
                ir,
                "  %slot{field} = getelementptr %ak.{id}.frame, ptr %frame, i32 0, i32 {field}
  %child{field} = load ptr, ptr %slot{field}
  %has_child{field} = icmp ne ptr %child{field}, null
  br i1 %has_child{field}, label %drop{field}, label %next{field}
drop{field}:
  call void @ak.{child}.drop(ptr %child{field})
  br label %next{field}
next{field}:"
            )
            .unwrap();
        }
        writeln!(
            ir,
            "  store i32 {TASK_FINISHED}, ptr %frame
  br label %done
done:
  ret void
}}
define internal void @ak.{id}.drop(ptr nonnull %frame) {{
entry:
  call void @ak.{id}.cancel(ptr %frame)
  %allocator_slot = getelementptr %ak.{id}.frame, ptr %frame, i32 0, i32 1
  %allocator = load ptr, ptr %allocator_slot
  call void @ak_task_runtime_free(ptr %allocator, ptr %frame)
  ret void
}}"
        )
        .unwrap();

        let input = task_input_type(&self.function.kind);
        let step_type = task_step_type(self.module.functions, self.function, &self.types);
        let wake_attribute = if self.function.kind == FunctionKind::Async {
            " nonnull"
        } else {
            ""
        };
        writeln!(
            ir,
            "define internal {step_type} @ak.{id}(ptr %frame, ptr{wake_attribute} %wake, {input} %input) {{
entry:"
        )
        .unwrap();
        ir.push_str(&self.allocas);
        writeln!(
            ir,
            "  %state = load i32, ptr %frame
  switch i32 %state, label %finished ["
        )
        .unwrap();
        for (state, label) in frame.resume_labels.iter().enumerate() {
            writeln!(ir, "    i32 {state}, label %bb{label}").unwrap();
        }
        writeln!(
            ir,
            "  ]
finished:
  %terminal = insertvalue {step_type} zeroinitializer, i32 2, 0
  ret {step_type} %terminal"
        )
        .unwrap();
        ir.push_str(&self.body);
        writeln!(
            ir,
            "}}
"
        )
        .unwrap();
    }

    fn frame_slot(&mut self, ty: String) -> String {
        let slot = self.fresh_value();
        let frame = self.task.as_mut().unwrap();
        writeln!(
            self.allocas,
            "  {slot} = getelementptr %ak.{}.frame, ptr %frame, i32 0, i32 {}",
            frame.id,
            frame.fields.len()
        )
        .unwrap();
        frame.fields.push(ty);
        slot
    }

    fn task_return(&mut self, ready: bool, value: Value) {
        let ty = task_step_type(self.module.functions, self.function, &self.types);
        let tag = u32::from(ready);
        let tagged = self.instruction(
            ty,
            format_args!("insertvalue {ty} zeroinitializer, i32 {tag}, 0"),
        );
        let field = if ready { 2 } else { 1 };
        let result = self.instruction(
            ty,
            format_args!(
                "insertvalue {ty} {}, {} {}, {field}",
                tagged.operand, value.ty, value.operand
            ),
        );
        writeln!(self.body, "  ret {ty} {}", result.operand).unwrap();
    }

    fn suspend(&mut self, label: usize, value: Value) {
        let frame = self.task.as_mut().unwrap();
        let state = frame.resume_labels.len();
        frame.resume_labels.push(label);
        writeln!(self.body, "  store i32 {state}, ptr %frame").unwrap();
        self.task_return(false, value);
    }

    fn value_kind(&self, file: usize, types: &BTreeMap<&str, &str>, ty: &Type) -> ValueKind {
        match ty {
            Type::Plain(name) => self
                .module
                .functions
                .find_enum(file, name)
                .map_or(ValueKind::Plain, ValueKind::Enum),
            Type::TaskStep { kind, .. } => ValueKind::TaskStep(kind.variants()),
            Type::Ref { target, .. } => {
                let name = resolve_type(types, &target.name);
                if target.args.is_empty()
                    && (matches!(name, "Str" | "unit" | "bool")
                        || INTEGER_TYPES.contains(&name)
                        || FLOAT_TYPES.contains(&name))
                {
                    ValueKind::Reference(scalar_type(name).into())
                } else {
                    ValueKind::Reference("ptr".into())
                }
            }
            _ => ValueKind::Plain,
        }
    }

    fn local_type(&self, ty: &Type) -> ValueType {
        function_type(
            self.module.functions,
            self.function.span.file,
            &self.types,
            ty,
        )
    }

    fn bind_local(&mut self, name: &'a str, value: Value, mutable: bool) {
        let borrowed = self.borrowed_names.contains(name);
        let storage = if self.task.is_some()
            && (mutable || borrowed || self.suspended_locals.contains(name))
        {
            let address = self.frame_slot(value.ty.to_string());
            self.store(&address, &value);
            Storage::Stack(address)
        } else if mutable || borrowed {
            let address = self.fresh_value();
            // Reserve stack slots in the entry block, including locals used in loops.
            writeln!(self.allocas, "  {address} = alloca {}", value.ty).unwrap();
            self.store(&address, &value);
            Storage::Stack(address)
        } else {
            Storage::Value(value.operand)
        };
        self.scopes.last_mut().unwrap().insert(
            name,
            Local {
                ty: value.ty,
                storage,
                kind: value.kind,
            },
        );
    }

    fn binding(&self, name: &str) -> &Local {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .unwrap()
    }

    fn read_local(&mut self, name: &str) -> Value {
        let local = self.binding(name).clone();
        match local.storage {
            Storage::Value(operand) => Value::new(local.ty, operand),
            Storage::Stack(address) => self.load(local.ty, &address),
        }
        .with_kind(local.kind)
    }

    fn dereference(&mut self, name: &str) -> (ValueType, String) {
        let ValueKind::Reference(ty) = self.binding(name).kind else {
            unreachable!("checked dereference requires a scalar reference")
        };
        (ty, self.read_local(name).operand)
    }

    fn fresh_value(&mut self) -> String {
        let id = self.next_value;
        self.next_value += 1;
        format!("%v{id}")
    }

    fn instruction(
        &mut self,
        ty: impl Into<ValueType>,
        instruction: std::fmt::Arguments<'_>,
    ) -> Value {
        let operand = self.fresh_value();
        writeln!(self.body, "  {operand} = {instruction}").unwrap();
        Value::new(ty, operand)
    }

    fn cast(&mut self, value: Value, output: IrType, opcode: &str) -> Value {
        if value.ty == output.into() {
            return value;
        }
        self.instruction(
            output,
            format_args!("{opcode} {} {} to {output}", value.ty, value.operand),
        )
    }

    fn pack_scalar(&mut self, mut value: Value) -> Value {
        if let Some(bits) = float_integer_type(value.ty) {
            value = self.cast(value, bits, "bitcast");
        }
        self.cast(value, "i64", "zext")
    }

    fn unpack_scalar(&mut self, value: Value, output: IrType) -> Value {
        if let Some(bits) = float_integer_type(output.into()) {
            let value = self.cast(value, bits, "trunc");
            return self.cast(value, output, "bitcast");
        }
        self.cast(value, output, "trunc")
    }

    fn load(&mut self, ty: impl Into<ValueType>, address: &str) -> Value {
        let ty = ty.into();
        self.instruction(ty, format_args!("load {ty}, ptr {address}"))
    }

    fn store(&mut self, address: &str, value: &Value) {
        writeln!(
            self.body,
            "  store {} {}, ptr {address}",
            value.ty, value.operand
        )
        .unwrap();
    }

    fn fresh_label(&mut self) -> usize {
        let label = self.next_label;
        self.next_label += 1;
        label
    }

    fn label(&mut self, label: usize) {
        self.current_label = label;
        writeln!(self.body, "bb{label}:").unwrap();
    }

    fn jump(&mut self, label: usize) {
        writeln!(self.body, "  br label %bb{label}").unwrap();
    }

    fn branch(&mut self, condition: &Value, yes: usize, no: usize) {
        writeln!(
            self.body,
            "  br i1 {}, label %bb{yes}, label %bb{no}",
            condition.operand
        )
        .unwrap();
    }

    fn drop_task_slot(&mut self, slot: &str, id: usize) {
        let task = self.load("ptr", slot);
        let live = self.instruction("i1", format_args!("icmp ne ptr {}, null", task.operand));
        let drop = self.fresh_label();
        let next = self.fresh_label();
        self.branch(&live, drop, next);
        self.label(drop);
        writeln!(self.body, "  call void @ak.{id}.drop(ptr {})", task.operand).unwrap();
        self.store(slot, &Value::new("ptr", "null".into()));
        self.jump(next);
        self.label(next);
    }

    fn cleanup_from(&mut self, depth: usize) {
        for scope in (depth..self.cleanups.len()).rev() {
            for index in (0..self.cleanups[scope].len()).rev() {
                let (slot, id) = self.cleanups[scope][index].clone();
                self.drop_task_slot(&slot, id);
            }
        }
    }

    /// Return whether control falls through to the next statement.
    fn block(&mut self, block: &'a Block) -> bool {
        self.scopes.push(BTreeMap::new());
        self.cleanups.push(Vec::new());
        let falls_through = block.statements.iter().all(|stmt| self.statement(stmt));
        if falls_through {
            self.cleanup_from(self.cleanups.len() - 1);
        }
        self.cleanups.pop();
        self.scopes.pop();
        falls_through
    }

    fn emit_return(&mut self, value: Value) {
        self.cleanup_from(0);
        if self.task.is_some() {
            writeln!(self.body, "  store i32 {TASK_FINISHED}, ptr %frame").unwrap();
            self.task_return(true, value);
        } else {
            writeln!(self.body, "  ret {} {}", value.ty, value.operand).unwrap();
        }
    }

    fn statement(&mut self, stmt: &'a Stmt) -> bool {
        match stmt {
            Stmt::Bind {
                name,
                value,
                mutable,
                ..
            } => {
                let value = self.expr(value);
                if *name == "_" && matches!(value.kind, ValueKind::Task(_)) {
                    let (slot, id) = self.cleanups.last_mut().unwrap().pop().unwrap();
                    self.drop_task_slot(&slot, id);
                } else {
                    self.bind_local(name, value, *mutable);
                }
            }
            Stmt::Assign { place, value } => {
                let value = self.expr(value);
                let address = if place.deref {
                    self.dereference(&place.name).1
                } else {
                    self.binding(&place.name).storage.address().to_owned()
                };
                self.store(&address, &value);
            }
            Stmt::Return(expr, _) => {
                let value = self.expr(expr);
                self.emit_return(value);
                return false;
            }
            Stmt::Yield(expr, _) => {
                let value = self.expr(expr);
                let resume = self.fresh_label();
                if self.function.kind == FunctionKind::Async {
                    // Async steps always receive a driver or explicit-poll wake slot.
                    writeln!(self.body, "  store i64 0, ptr %wake").unwrap();
                }
                self.suspend(resume, value);
                self.label(resume);
            }
            Stmt::Expr(expr) => {
                self.expr(expr);
            }
            Stmt::If { condition, yes, no } => {
                if let Some(condition) = self.compile_time_value(condition) {
                    return self.block(if condition != 0 { yes } else { no });
                }
                let condition = self.expr(condition);
                let yes_label = self.fresh_label();
                let no_label = self.fresh_label();
                let join = self.fresh_label();
                self.branch(&condition, yes_label, no_label);
                self.label(yes_label);
                let yes_falls_through = self.block(yes);
                if yes_falls_through {
                    self.jump(join);
                }
                self.label(no_label);
                let no_falls_through = self.block(no);
                if no_falls_through {
                    self.jump(join);
                }
                if yes_falls_through || no_falls_through {
                    self.label(join);
                } else {
                    return false;
                }
            }
            Stmt::Match { value, arms, .. } => {
                if let ExprKind::Call { name, args, .. } = &value.kind {
                    if matches!(ByteViewOp::named(name), Some(ByteViewOp::Split)) {
                        return self.split_match(args, arms);
                    }
                }
                let value = self.expr(value);
                if let ValueKind::TaskStep(variants) = value.kind {
                    return self.match_arms(value, arms, |name| {
                        (
                            variants
                                .iter()
                                .position(|variant| *variant == name)
                                .unwrap(),
                            &[] as &[Type],
                        )
                    });
                }
                let ValueKind::Enum(id) = value.kind else {
                    unreachable!()
                };
                let decl = self.module.functions.enums[id];
                return self.match_arms(value, arms, |name| {
                    let index = variant_index(decl, name);
                    (index, &decl.variants[index].payload)
                });
            }
            Stmt::Unroll {
                name, range, body, ..
            } => {
                if range.is_empty() {
                    return true;
                }
                let exit = self.fresh_label();
                let mut has_exit = false;
                for attempt in range.clone() {
                    let next = self.fresh_label();
                    self.loops.push(LoopTargets {
                        header: next,
                        exit,
                        has_break: false,
                        has_continue: false,
                        cleanup_depth: self.cleanups.len(),
                    });
                    self.scopes.push(BTreeMap::new());
                    self.bind_local(name, Value::constant("i32", u64::from(attempt)), false);
                    self.constants.insert(name, u64::from(attempt));
                    let falls_through = self.block(body);
                    self.constants.remove(name.as_str());
                    self.scopes.pop();
                    let targets = self.loops.pop().unwrap();
                    has_exit |= targets.has_break;
                    if targets.has_continue {
                        if falls_through {
                            self.jump(next);
                        }
                        self.label(next);
                    } else if !falls_through {
                        if has_exit {
                            self.label(exit);
                        }
                        return has_exit;
                    }
                }
                if has_exit {
                    self.jump(exit);
                    self.label(exit);
                }
            }
            Stmt::Loop(body) => {
                let header = self.fresh_label();
                let exit = self.fresh_label();
                self.loops.push(LoopTargets {
                    header,
                    exit,
                    has_break: false,
                    has_continue: false,
                    cleanup_depth: self.cleanups.len(),
                });
                self.jump(header);
                self.label(header);
                if self.block(body) {
                    self.jump(header);
                }
                if self.loops.pop().unwrap().has_break {
                    self.label(exit);
                } else {
                    return false;
                }
            }
            Stmt::Region { body, .. } => return self.block(body),
            Stmt::Break(_) => {
                let targets = self.loops.last_mut().unwrap();
                targets.has_break = true;
                let (exit, cleanup_depth) = (targets.exit, targets.cleanup_depth);
                self.cleanup_from(cleanup_depth);
                self.jump(exit);
                return false;
            }
            Stmt::Continue(_) => {
                let targets = self.loops.last_mut().unwrap();
                targets.has_continue = true;
                let (header, cleanup_depth) = (targets.header, targets.cleanup_depth);
                self.cleanup_from(cleanup_depth);
                self.jump(header);
                return false;
            }
        }
        true
    }

    fn match_arms<'p>(
        &mut self,
        value: Value,
        arms: &'a [MatchArm],
        variant: impl Fn(&str) -> (usize, &'p [Type]),
    ) -> bool {
        let tag = self.enum_tag(&value);
        let invalid = self.fresh_label();
        let join = self.fresh_label();
        writeln!(self.body, "  switch i32 {tag}, label %bb{invalid} [").unwrap();
        let mut branches = Vec::new();
        for arm in arms {
            let label = self.fresh_label();
            let (index, payload) = variant(&arm.variant);
            writeln!(self.body, "    i32 {index}, label %bb{label}").unwrap();
            branches.push((arm, label, index, payload));
        }
        writeln!(self.body, "  ]").unwrap();
        self.label(invalid);
        writeln!(self.body, "  unreachable").unwrap();
        let mut falls_through = false;
        for (arm, label, variant, payload) in branches {
            self.label(label);
            self.scopes.push(BTreeMap::new());
            if let Some(bindings) = &arm.bindings {
                if matches!(value.ty, ValueType::TaskStep { .. }) {
                    let field = self.task_payload(&value, variant);
                    self.bind_local(&bindings[0], field, false);
                } else {
                    let fields = enum_field_indices(value.ty, payload);
                    for ((binding, ty), field) in bindings.iter().zip(payload).zip(fields) {
                        let owned = matches!(ty, Type::Own(_));
                        let payload = self.instruction(
                            if owned { "ptr" } else { "i64" },
                            format_args!("extractvalue {} {}, {field}", value.ty, value.operand),
                        );
                        let payload = match ty {
                            Type::Plain(name) => self.unpack_scalar(payload, scalar_type(name)),
                            Type::Own(_) => payload,
                            _ => unreachable!("checked enum payload type"),
                        };
                        self.bind_local(binding, payload, false);
                    }
                }
            }
            if self.block(&arm.body) {
                self.jump(join);
                falls_through = true;
            }
            self.scopes.pop();
        }
        if falls_through {
            self.label(join);
        }
        falls_through
    }

    fn enum_tag(&mut self, value: &Value) -> String {
        if value.ty != "i32".into() {
            self.instruction(
                "i32",
                format_args!("extractvalue {} {}, 0", value.ty, value.operand),
            )
            .operand
        } else {
            value.operand.clone()
        }
    }

    fn split_match(&mut self, args: &'a [Expr], arms: &'a [MatchArm]) -> bool {
        let source = self.expr(&args[0]);
        let saved = self.spill_before_suspend(&source, &args[1..]);
        let at = self.expr(&args[1]);
        let source = self.reload_spill(source, saved);
        let (data, length) = self.view_parts(&source);
        let valid = self.instruction(
            "i1",
            format_args!("icmp ule i32 {}, {}", at.operand, length.operand),
        );
        let success = self.fresh_label();
        let failure = self.fresh_label();
        let join = self.fresh_label();
        self.branch(&valid, success, failure);

        self.label(success);
        let right_length = self.instruction(
            "i32",
            format_args!("sub i32 {}, {}", length.operand, at.operand),
        );
        let nonempty = self.instruction(
            "i1",
            format_args!("icmp ne i32 {}, 0", right_length.operand),
        );
        let offset = self.fresh_label();
        let ranges = self.fresh_label();
        self.branch(&nonempty, offset, ranges);
        self.label(offset);
        let right_data = self.byte_address(&data, &at);
        self.jump(ranges);
        self.label(ranges);
        let right_data = self.instruction(
            "ptr",
            format_args!("phi ptr [ null, %bb{success} ], [ {right_data}, %bb{offset} ]"),
        );
        let left = self.make_view(data, at);
        let right = self.make_view(right_data, right_length);
        let success_arm = arms.iter().find(|arm| arm.variant == "Split").unwrap();
        let [left_name, right_name] = success_arm.bindings.as_deref().unwrap() else {
            unreachable!()
        };
        self.scopes.push(BTreeMap::new());
        self.bind_local(left_name, left, false);
        self.bind_local(right_name, right, false);
        let yes = self.block(&success_arm.body);
        self.scopes.pop();
        if yes {
            self.jump(join);
        }

        self.label(failure);
        let failure_arm = arms
            .iter()
            .find(|arm| arm.variant == "OutOfBounds")
            .unwrap();
        let no = self.block(&failure_arm.body);
        if no {
            self.jump(join);
        }
        if yes || no {
            self.label(join);
        }
        yes || no
    }

    fn make_view(&mut self, data: Value, length: Value) -> Value {
        let view = self.instruction(
            BYTE_VIEW,
            format_args!("insertvalue {BYTE_VIEW} poison, ptr {}, 0", data.operand),
        );
        self.instruction(
            BYTE_VIEW,
            format_args!(
                "insertvalue {BYTE_VIEW} {}, i32 {}, 1",
                view.operand, length.operand
            ),
        )
    }

    fn view_parts(&mut self, view: &Value) -> (Value, Value) {
        let data = self.instruction(
            "ptr",
            format_args!("extractvalue {BYTE_VIEW} {}, 0", view.operand),
        );
        let length = self.instruction(
            "i32",
            format_args!("extractvalue {BYTE_VIEW} {}, 1", view.operand),
        );
        (data, length)
    }

    fn byte_address(&mut self, data: &Value, index: &Value) -> String {
        let offset = self.cast(index.clone(), scalar_type("usize"), "zext");
        self.instruction(
            "ptr",
            format_args!(
                "getelementptr inbounds i8, ptr {}, {} {}",
                data.operand, offset.ty, offset.operand
            ),
        )
        .operand
    }

    fn poll_wake(&mut self) -> &'static str {
        if self.function.kind == FunctionKind::Async {
            return "%wake";
        }
        if let Some(wake) = self.poll_wake {
            return wake;
        }

        // When there is no caller wake slot, the deadline only needs to be
        // initialized once per invocation because the caller never reads it.
        writeln!(
            self.allocas,
            "  %wake_scratch = alloca i64
  store i64 -1, ptr %wake_scratch"
        )
        .unwrap();
        let wake = if self.task.is_some() {
            writeln!(
                self.allocas,
                "  %wake_missing = icmp eq ptr %wake, null
  %poll_wake = select i1 %wake_missing, ptr %wake_scratch, ptr %wake"
            )
            .unwrap();
            "%poll_wake"
        } else {
            "%wake_scratch"
        };
        self.poll_wake = Some(wake);
        wake
    }

    fn step(&mut self, task: &Value, wake: &str, input: &Value) -> Value {
        let id = task_id(task);
        let instance = &self.module.instances[id];
        let function = self.module.functions.definitions[instance.function];
        let types = type_arguments(function)
            .zip(instance.types.iter().copied())
            .collect();
        let ty = task_step_type(self.module.functions, function, &types);
        self.instruction(
            ty,
            format_args!(
                "call {ty} @ak.{id}(ptr {}, ptr {wake}, {} {})",
                task.operand, input.ty, input.operand
            ),
        )
    }

    fn task_payload(&mut self, step: &Value, tag: usize) -> Value {
        let ValueType::TaskStep { item, output } = step.ty else {
            unreachable!()
        };
        let (ty, kind) = match (tag, output) {
            (0, _) => (item.into(), ValueKind::Plain),
            (_, TaskOutput::Enum(id, _)) => (output.value_type(), ValueKind::Enum(id)),
            (_, TaskOutput::Scalar(ty)) => (ty.into(), ValueKind::Plain),
        };
        let field = tag + 1;
        self.instruction(
            ty,
            format_args!("extractvalue {} {}, {field}", step.ty, step.operand),
        )
        .with_kind(kind)
    }

    fn spill_before_suspend(&mut self, value: &Value, later: &[Expr]) -> Option<String> {
        if !later.iter().any(Expr::can_suspend) || !value.operand.starts_with('%') {
            return None;
        }
        let slot = self.frame_slot(value.ty.to_string());
        self.store(&slot, value);
        Some(slot)
    }

    fn reload_spill(&mut self, value: Value, slot: Option<String>) -> Value {
        match slot {
            Some(slot) => self.load(value.ty, &slot).with_kind(value.kind),
            None => value,
        }
    }

    fn timer_slot(&mut self, clock: Value, duration: &'a Expr) -> (String, String) {
        let saved = self.spill_before_suspend(&clock, std::slice::from_ref(duration));
        let duration = self.expr(duration);
        let clock = self.reload_spill(clock, saved);
        let deadline = self.instruction(
            "i64",
            format_args!(
                "call i64 @ak_task_runtime_deadline(ptr {}, i64 {})",
                clock.operand, duration.operand
            ),
        );
        let slot = self.frame_slot("i64".into());
        self.store(&slot, &deadline);
        let clock_slot = self.frame_slot("ptr".into());
        self.store(&clock_slot, &clock);
        (clock_slot, slot)
    }

    fn timer_elapsed(&mut self, timer: &(String, String)) -> Value {
        let clock = self.load("ptr", &timer.0);
        let deadline = self.load("i64", &timer.1);
        self.instruction(
            "i1",
            format_args!(
                "call zeroext i1 @ak_task_runtime_wait_until(ptr {}, ptr %wake, i64 {})",
                clock.operand, deadline.operand
            ),
        )
    }

    fn await_timer(&mut self, args: &'a [Expr]) -> Value {
        let clock = self.expr(&args[0]);
        let slot = self.timer_slot(clock, &args[1]);
        let poll = self.fresh_label();
        let pending = self.fresh_label();
        let ready = self.fresh_label();
        self.jump(poll);
        self.label(poll);
        let elapsed = self.timer_elapsed(&slot);
        self.branch(&elapsed, ready, pending);
        self.label(pending);
        self.suspend(poll, Value::constant("i8", 0));
        self.label(ready);
        Value::constant("i8", 0)
    }

    fn cancel_task(&mut self, task: &Value) {
        let id = task_id(task);
        writeln!(
            self.body,
            "  call void @ak.{id}.cancel(ptr {})",
            task.operand
        )
        .unwrap();
    }

    fn task_complete(&mut self, task: &Value) -> Value {
        let state = self.load("i32", &task.operand);
        self.instruction(
            "i1",
            format_args!("icmp eq i32 {}, {TASK_FINISHED}", state.operand),
        )
    }

    fn await_pair(&mut self, args: &'a [Expr], race: bool) -> Value {
        let left = self.expr(&args[0]);
        let saved = self.spill_before_suspend(&left, &args[1..]);
        let right = self.expr(&args[1]);
        let left = self.reload_spill(left, saved);
        let left_slot = self.frame_slot("ptr".into());
        let right_slot = self.frame_slot("ptr".into());
        self.store(&left_slot, &left);
        self.store(&right_slot, &right);
        // Join tracks readiness separately from the task state so a completed
        // handle passed to join still traps on its first poll.
        let done = if race {
            None
        } else {
            let left = self.frame_slot("i1".into());
            let right = self.frame_slot("i1".into());
            self.store(&left, &Value::constant("i1", 0));
            self.store(&right, &Value::constant("i1", 0));
            Some((left, right))
        };

        let poll = self.fresh_label();
        let pending = self.fresh_label();
        let ready = self.fresh_label();
        self.jump(poll);
        self.label(poll);
        let left = self.load("ptr", &left_slot).with_kind(left.kind);
        let right = self.load("ptr", &right_slot).with_kind(right.kind);
        let input = Value::constant("i8", 0);
        if let Some((left_done, right_done)) = done {
            for (task, slot) in [(&left, &left_done), (&right, &right_done)] {
                let advance = self.fresh_label();
                let next = self.fresh_label();
                let already_ready = self.load("i1", slot);
                self.branch(&already_ready, next, advance);
                self.label(advance);
                self.step(task, "%wake", &input);
                let complete = self.task_complete(task);
                self.store(slot, &complete);
                self.jump(next);
                self.label(next);
            }
            let left = self.load("i1", &left_done);
            let right = self.load("i1", &right_done);
            let both = self.instruction(
                "i1",
                format_args!("and i1 {}, {}", left.operand, right.operand),
            );
            self.branch(&both, ready, pending);
            self.label(pending);
            self.suspend(poll, Value::constant("i8", 0));
            self.label(ready);
            return Value::constant("i8", 0);
        }

        let left_ready = self.fresh_label();
        let poll_right = self.fresh_label();
        let right_ready = self.fresh_label();
        let left_step = self.step(&left, "%wake", &input);
        let complete = self.task_complete(&left);
        self.branch(&complete, left_ready, poll_right);
        self.label(left_ready);
        self.cancel_task(&right);
        let left_result = self.task_payload(&left_step, 1);
        self.jump(ready);

        self.label(poll_right);
        let right_step = self.step(&right, "%wake", &input);
        let complete = self.task_complete(&right);
        self.branch(&complete, right_ready, pending);
        self.label(right_ready);
        self.cancel_task(&left);
        let right_result = self.task_payload(&right_step, 1);
        self.jump(ready);
        self.label(pending);
        self.suspend(poll, Value::constant("i8", 0));

        self.label(ready);
        self.instruction(
            left_result.ty,
            format_args!(
                "phi {} [ {}, %bb{left_ready} ], [ {}, %bb{right_ready} ]",
                left_result.ty, left_result.operand, right_result.operand
            ),
        )
        .with_kind(left_result.kind)
    }

    fn await_timeout(&mut self, args: &'a [Expr]) -> Value {
        let clock = self.expr(&args[0]);
        let saved_clock = self.spill_before_suspend(&clock, &args[1..2]);
        let task = self.expr(&args[1]);
        let saved = self.spill_before_suspend(&task, &args[2..]);
        let clock = self.reload_spill(clock, saved_clock);
        let deadline = self.timer_slot(clock, &args[2]);
        let task = self.reload_spill(task, saved);
        let slot = self.frame_slot("ptr".into());
        self.store(&slot, &task);

        let poll = self.fresh_label();
        let check_timer = self.fresh_label();
        let expired = self.fresh_label();
        let pending = self.fresh_label();
        let ready = self.fresh_label();
        let end = self.fresh_label();
        self.jump(poll);
        self.label(poll);
        let task = self.load("ptr", &slot).with_kind(task.kind);
        let step = self.step(&task, "%wake", &Value::constant("i8", 0));
        let complete = self.task_complete(&task);
        self.branch(&complete, ready, check_timer);

        self.label(check_timer);
        let elapsed = self.timer_elapsed(&deadline);
        self.branch(&elapsed, expired, pending);
        self.label(pending);
        self.suspend(poll, Value::constant("i8", 0));

        self.label(expired);
        self.cancel_task(&task);
        self.jump(end);
        self.label(ready);
        self.jump(end);
        self.label(end);
        self.instruction(
            step.ty,
            format_args!(
                "phi {} [ {}, %bb{ready} ], [ zeroinitializer, %bb{expired} ]",
                step.ty, step.operand
            ),
        )
        .with_kind(ValueKind::TaskStep(TaskStepKind::Timeout.variants()))
    }

    fn await_task(&mut self, expr: &'a Expr) -> Value {
        let mut constructed_here = false;
        if let ExprKind::Call {
            name,
            args,
            token_offset,
            ..
        } = &expr.kind
        {
            if self.inferred_types.task_operations.contains(token_offset) {
                match name.as_str() {
                    "sleep_ms" => return self.await_timer(args),
                    "join" | "race" => return self.await_pair(args, name == "race"),
                    "timeout" => return self.await_timeout(args),
                    "start_task" => constructed_here = true,
                    _ => {}
                }
            }
        }
        let task = self.expr(expr);
        let slot = if constructed_here {
            self.cleanups.last().unwrap().last().unwrap().0.clone()
        } else {
            let slot = self.frame_slot("ptr".into());
            self.store(&slot, &task);
            slot
        };
        let poll = self.fresh_label();
        let pending = self.fresh_label();
        let ready = self.fresh_label();
        self.jump(poll);
        self.label(poll);
        let task = self.load("ptr", &slot).with_kind(task.kind);
        let step = self.step(&task, "%wake", &Value::constant("i8", 0));
        let tag = self.enum_tag(&step);
        let completed = self.instruction("i1", format_args!("icmp eq i32 {tag}, 1"));
        self.branch(&completed, ready, pending);
        self.label(pending);
        self.suspend(poll, Value::constant("i8", 0));
        self.label(ready);
        self.task_payload(&step, 1)
    }

    fn expr(&mut self, expr: &'a Expr) -> Value {
        match &expr.kind {
            ExprKind::Yield(value) => {
                let value = self.expr(value);
                let resume = self.fresh_label();
                self.suspend(resume, value);
                self.label(resume);
                Value::new(task_input_type(&self.function.kind), "%input".into())
            }
            ExprKind::Await(task) => self.await_task(task),
            ExprKind::Unsafe(value) | ExprKind::TaskFailure(value) => self.expr(value),
            ExprKind::Not(value) => {
                let value = self.expr(value);
                self.instruction("i1", format_args!("xor i1 {}, true", value.operand))
            }
            ExprKind::IsVariant { value, variant, .. } => {
                let value = self.expr(value);
                let index = match value.kind {
                    ValueKind::Enum(id) => variant_index(self.module.functions.enums[id], variant),
                    ValueKind::TaskStep(variants) => {
                        variants.iter().position(|name| name == variant).unwrap()
                    }
                    _ => unreachable!("checked variant test requires an enum"),
                };
                let tag = self.enum_tag(&value);
                self.instruction("i1", format_args!("icmp eq i32 {tag}, {index}"))
            }
            ExprKind::Conditional {
                condition, yes, no, ..
            } => {
                if let Some(condition) = self.compile_time_value(condition) {
                    return self.expr(if condition != 0 { yes } else { no });
                }
                let condition = self.expr(condition);
                let yes_label = self.fresh_label();
                let no_label = self.fresh_label();
                let join = self.fresh_label();
                self.branch(&condition, yes_label, no_label);

                self.label(yes_label);
                let yes = self.expr(yes);
                let yes_end = self.current_label;
                self.jump(join);

                self.label(no_label);
                let no = self.expr(no);
                let no_end = self.current_label;
                self.jump(join);

                self.label(join);
                self.instruction(
                    yes.ty,
                    format_args!(
                        "phi {} [ {}, %bb{yes_end} ], [ {}, %bb{no_end} ]",
                        yes.ty, yes.operand, no.operand
                    ),
                )
            }
            ExprKind::ThreadEntry(name) => {
                let function = self
                    .module
                    .functions
                    .find(self.function.span.file, name)
                    .unwrap();
                let id = self.module.intern(Instance {
                    function,
                    types: Vec::new(),
                    constants: Vec::new(),
                });
                let suffix =
                    if crate::checker::buffer_callback(self.module.functions.definitions[function])
                    {
                        ".callback"
                    } else {
                        ""
                    };
                Value::new("ptr", format!("@ak.{id}{suffix}"))
            }
            ExprKind::Copy(place) if place.deref => {
                let (ty, address) = self.dereference(&place.name);
                self.load(ty, &address)
            }
            ExprKind::Copy(Place { name, .. }) | ExprKind::Move(name) => self.read_local(name),
            ExprKind::ViewPlace(_) => unreachable!("view places are lowered by their operation"),
            ExprKind::TemporaryBorrow { name, .. }
                if matches!(self.binding(name).kind, ValueKind::Reference(_)) =>
            {
                self.read_local(name)
            }
            ExprKind::Borrow { name, .. } | ExprKind::TemporaryBorrow { name, .. } => {
                let local = self.binding(name);
                Value::new("ptr", local.storage.address().to_owned())
                    .with_kind(ValueKind::Reference(local.ty))
            }
            ExprKind::Call {
                name,
                actuals,
                args,
                token_offset,
            } => self.call(name, actuals, args, *token_offset, None),
            ExprKind::Variant {
                ty,
                variant,
                payload,
            } => {
                let functions = self.module.functions;
                let id = functions.find_enum(self.function.span.file, ty).unwrap();
                let decl = functions.enums[id];
                let index = variant_index(decl, variant);
                let kind = ValueKind::Enum(id);
                let ty = enum_type(decl);
                let operand = match ty {
                    ValueType::Simple("i32") => index.to_string(),
                    ValueType::Simple(TAGGED_VALUE) => format!("{{ i32 {index}, i64 0 }}"),
                    ValueType::EnumPayload(count) => {
                        format!("{{ i32 {index}, [{count} x i64] zeroinitializer }}")
                    }
                    ValueType::OwnedEnumPayload { scalars, resources } => {
                        format!("{{ i32 {index}, [{scalars} x i64] zeroinitializer, [{resources} x ptr] zeroinitializer }}")
                    }
                    _ => unreachable!("checked enum layout"),
                };
                let mut value = Value::new(ty, operand);
                let fields = &decl.variants[index].payload;
                let indices = enum_field_indices(ty, fields);
                for ((expr, field_type), field) in payload.iter().zip(fields).zip(indices) {
                    let owned = matches!(field_type, Type::Own(_));
                    let saved = self.spill_before_suspend(&value, std::slice::from_ref(expr));
                    let payload = self.expr(expr);
                    value = self.reload_spill(value, saved);
                    let payload = if owned {
                        payload
                    } else {
                        self.pack_scalar(payload)
                    };
                    value = self.instruction(
                        ty,
                        format_args!(
                            "insertvalue {ty} {}, {} {}, {field}",
                            value.operand, payload.ty, payload.operand
                        ),
                    );
                }
                value.with_kind(kind)
            }
            ExprKind::Integer {
                digits,
                ty,
                token_offset,
            } => {
                let ty = ty
                    .as_deref()
                    .unwrap_or_else(|| &self.inferred_types.integers[token_offset]);
                Value::constant(scalar_type(ty), integer_value(digits).unwrap())
            }
            ExprKind::Float { number, ty } => {
                Value::constant(scalar_type(ty), finite_float_bits(number, ty).unwrap())
            }
            ExprKind::StringLiteral(text) => self.module.intern_string(text),
            ExprKind::Bool(value) => Value::constant("i1", u64::from(*value)),
            ExprKind::Unit => Value::constant("i8", 0),
        }
    }

    fn compile_time_value(&self, expr: &Expr) -> Option<u64> {
        self.module
            .functions
            .compile_time_value(self.function.span.file, &self.constants, expr)
    }

    fn call(
        &mut self,
        name: &str,
        actuals: &'a [Actual],
        args: &'a [Expr],
        token_offset: usize,
        construction: Option<(&'a Expr, &'a Expr)>,
    ) -> Value {
        if name == "start_task" && self.inferred_types.task_operations.contains(&token_offset) {
            let ExprKind::Call {
                name,
                actuals,
                args: task_args,
                token_offset,
            } = &args[1].kind
            else {
                unreachable!("checked task construction")
            };
            return self.call(
                name,
                actuals,
                task_args,
                *token_offset,
                Some((&args[0], &args[2])),
            );
        }
        if matches!(name, "poll" | "resume")
            && self.inferred_types.task_operations.contains(&token_offset)
        {
            let task = self.expr(&args[0]);
            let saved = self.spill_before_suspend(&task, &args[1..]);
            let input = args
                .get(1)
                .map_or_else(|| Value::constant("i8", 0), |input| self.expr(input));
            let task = self.reload_spill(task, saved);
            let wake = if name == "poll" {
                self.poll_wake()
            } else if self.task.is_some() {
                "%wake"
            } else {
                "null"
            };
            let kind = if name == "poll" {
                TaskStepKind::Poll
            } else {
                let id = task_id(&task);
                let instance = &self.module.instances[id];
                let FunctionKind::Coroutine(item, _) =
                    &self.module.functions.definitions[instance.function].kind
                else {
                    unreachable!("checked resume requires a coroutine")
                };
                TaskStepKind::Coroutine(item.clone())
            };
            return self
                .step(&task, wake, &input)
                .with_kind(ValueKind::TaskStep(kind.variants()));
        }
        if name == "cancel" && self.inferred_types.task_operations.contains(&token_offset) {
            let task = self.expr(&args[0]);
            self.cancel_task(&task);
            return Value::constant("i8", 0);
        }
        if name == "is_complete" && self.inferred_types.task_operations.contains(&token_offset) {
            let task = self.expr(&args[0]);
            return self.task_complete(&task);
        }
        if let Some(operation) = ByteViewOp::named(name) {
            return self.byte_view_call(operation, args);
        }
        if let Some(conversion) = self
            .module
            .functions
            .scalar_bits(self.function.span.file, name)
        {
            let [Actual::Type(ty)] = actuals else {
                unreachable!()
            };
            let value = self.expr(&args[0]);
            match conversion {
                ScalarBits::Pack => return self.pack_scalar(value),
                ScalarBits::Unpack => {
                    return self.unpack_scalar(value, scalar_type(resolve_type(&self.types, ty)));
                }
            }
        }
        if let Some(operation) = self
            .module
            .functions
            .intrinsic(self.function.span.file, name)
        {
            let left = self.expr(&args[0]);
            let saved = self.spill_before_suspend(&left, &args[1..]);
            let right = self.expr(&args[1]);
            let left = self.reload_spill(left, saved);
            let opcode = match operation.operator {
                ScalarOperator::Less if float_integer_type(left.ty).is_some() => "fcmp olt",
                ScalarOperator::Equal if float_integer_type(left.ty).is_some() => "fcmp oeq",
                ScalarOperator::Less => "icmp ult",
                ScalarOperator::Equal => "icmp eq",
                ScalarOperator::Add => "add",
                ScalarOperator::Subtract => "sub",
                ScalarOperator::Multiply => "mul",
                ScalarOperator::Divide => "udiv",
                ScalarOperator::Remainder => "urem",
                ScalarOperator::BitAnd => "and",
            };
            return self.instruction(
                scalar_type(operation.result()),
                format_args!("{opcode} {} {}, {}", left.ty, left.operand, right.operand),
            );
        }

        let index = self
            .module
            .functions
            .find(self.function.span.file, name)
            .unwrap();
        let callee = self.module.functions.definitions[index];
        let arguments = self
            .inferred_types
            .calls
            .get(&token_offset)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let type_map: BTreeMap<_, _> = callee
            .formals
            .iter()
            .filter_map(|formal| match formal {
                Formal::Type { name, .. } => Some(name.as_str()),
                Formal::Lifetime(_) => None,
            })
            .zip(
                arguments
                    .iter()
                    .map(|ty| resolve_type(&self.types, &ty.name)),
            )
            .collect();
        // Sharing bounds erase from instances, but returned references still
        // need their concrete target type at each call site.
        let types = type_arguments(callee)
            .map(|name| instance_type(type_map[name]))
            .collect();
        let result = function_type(
            self.module.functions,
            callee.span.file,
            &type_map,
            &callee.result,
        );
        let kind = self.value_kind(callee.span.file, &type_map, &callee.result);
        let allocator = construction.map(|(allocator, _)| {
            let allocator = self.expr(allocator);
            let saved = self.spill_before_suspend(&allocator, args);
            (allocator, saved)
        });
        let mut constants = Vec::new();
        let mut evaluated = Vec::new();
        // Evaluate left to right and save live operands before a later await.
        for (index, (param, arg)) in callee.params.iter().zip(args).enumerate() {
            if param.comptime {
                constants.push(
                    self.compile_time_value(arg)
                        .expect("checked comptime argument"),
                );
            } else {
                let value = self.expr(arg);
                let saved = self.spill_before_suspend(&value, &args[index + 1..]);
                evaluated.push((param, value, saved));
            }
        }
        if callee.abi == Abi::Builtin {
            let args: Vec<_> = evaluated
                .into_iter()
                .map(|(_, value, saved)| self.reload_spill(value, saved))
                .collect();
            return self.builtin(callee, &args).with_kind(kind);
        }
        let mut runtime = Vec::new();
        for (param, value, saved) in evaluated {
            let value = self.reload_spill(value, saved);
            if callee.abi == Abi::C {
                match &param.ty {
                    Type::ByteView { .. } => {
                        let (data, len) = self.view_parts(&value);
                        runtime.push(format!("ptr {}, i32 {}", data.operand, len.operand));
                        continue;
                    }
                    Type::Plain(name) if name == "Str" => {
                        let len = self.load("i64", &value.operand);
                        let data = self.instruction(
                            "ptr",
                            format_args!("getelementptr i64, ptr {}, i32 1", value.operand),
                        );
                        runtime.push(format!("ptr {}, i64 {}", data.operand, len.operand));
                        continue;
                    }
                    Type::Ref { target, .. } if crate::checker::native_handle(target) => {
                        let handle = self.load("ptr", &value.operand);
                        runtime.push(format!("ptr {}", handle.operand));
                        continue;
                    }
                    _ => {}
                }
            }
            runtime.push(format!("{} {}", value.ty, value.operand));
        }
        if callee.body.is_none() {
            let abi_result = foreign_result(&callee.result);
            let symbol = native_symbol(callee, self.module.functions.target);
            let variadic = if callee.abi == Abi::SystemVararg {
                format!(" ({})", foreign_parameters(callee))
            } else {
                String::new()
            };
            let call = format!(
                "call ccc {abi_result}{variadic} @{symbol}({})",
                runtime.join(", ")
            );
            if abi_result == "void" {
                writeln!(self.body, "  {call}").unwrap();
                return Value::constant(result, 0);
            }
            return self
                .instruction(result, format_args!("{call}"))
                .with_kind(kind);
        }
        let id = self.module.intern(Instance {
            function: index,
            types,
            constants,
        });
        if callee.kind.is_task() {
            let (allocator, saved) = allocator.expect("checked task construction");
            let allocator = self.reload_spill(allocator, saved);
            runtime.insert(0, format!("ptr {}", allocator.operand));
            let slot = if let Some(frame) = &mut self.task {
                frame.children.push((frame.fields.len(), id));
                self.frame_slot("ptr".into())
            } else {
                let slot = self.fresh_value();
                writeln!(
                    self.allocas,
                    "  {slot} = alloca ptr
  store ptr null, ptr {slot}"
                )
                .unwrap();
                slot
            };
            // Each construction site owns a slot. Loop backedges clean up
            // their scopes before the same site can run again.
            let task = self
                .instruction(
                    "ptr",
                    format_args!("call ptr @ak.{id}.new({})", runtime.join(", ")),
                )
                .with_kind(ValueKind::Task(id));
            let failed = self.instruction("i1", format_args!("icmp eq ptr {}, null", task.operand));
            let on_failure = self.fresh_label();
            let on_success = self.fresh_label();
            self.branch(&failed, on_failure, on_success);
            self.label(on_failure);
            let scope = self.cleanups.last().unwrap().len();
            let failure = self.expr(construction.unwrap().1);
            self.emit_return(failure);
            self.cleanups.last_mut().unwrap().truncate(scope);
            self.label(on_success);
            self.store(&slot, &task);
            self.cleanups.last_mut().unwrap().push((slot, id));
            return task;
        }
        self.instruction(
            result,
            format_args!("call {result} @ak.{id}({})", runtime.join(", ")),
        )
        .with_kind(kind)
    }

    fn byte_view_call(&mut self, operation: ByteViewOp, args: &'a [Expr]) -> Value {
        if matches!(operation, ByteViewOp::Create) {
            self.module.runtime.insert(Runtime::View);
            let buffer = self.expr(&args[0]);
            return self.instruction(
                BYTE_VIEW,
                format_args!("call {BYTE_VIEW} @__akrt.view(ptr {})", buffer.operand),
            );
        }
        let ExprKind::ViewPlace(name) = &args[0].kind else {
            unreachable!()
        };
        let view = self.read_local(name);
        if matches!(operation, ByteViewOp::Len) {
            return self.view_parts(&view).1;
        }
        let saved_view = self.spill_before_suspend(&view, &args[1..]);
        let index = self.expr(&args[1]);
        let saved_index = self.spill_before_suspend(&index, &args[2..]);
        let byte = args.get(2).map(|arg| self.expr(arg));
        let index = self.reload_spill(index, saved_index);
        let view = self.reload_spill(view, saved_view);
        let (data, length) = self.view_parts(&view);
        let valid = self.instruction(
            "i1",
            format_args!("icmp ult i32 {}, {}", index.operand, length.operand),
        );
        let inside = self.fresh_label();
        let outside = self.fresh_label();
        let join = self.fresh_label();
        self.branch(&valid, inside, outside);
        self.label(inside);
        let address = self.byte_address(&data, &index);
        if let Some(byte) = byte {
            self.store(&address, &byte);
            self.jump(join);
            self.label(outside);
            self.jump(join);
            self.label(join);
            return valid;
        }

        let (id, decl) = self.module.functions.byte_load();
        let byte_tag = variant_index(decl, "Byte");
        let failure_tag = variant_index(decl, "OutOfBounds");
        let byte = self.load("i8", &address);
        let payload = self.pack_scalar(byte);
        let loaded = self.instruction(
            TAGGED_VALUE,
            format_args!(
                "insertvalue {TAGGED_VALUE} {{ i32 {byte_tag}, i64 0 }}, i64 {}, 1",
                payload.operand
            ),
        );
        self.jump(join);
        self.label(outside);
        self.jump(join);
        self.label(join);
        self.instruction(TAGGED_VALUE, format_args!(
            "phi {TAGGED_VALUE} [ {}, %bb{inside} ], [ {{ i32 {failure_tag}, i64 0 }}, %bb{outside} ]",
            loaded.operand
        )).with_kind(ValueKind::Enum(id))
    }
}

fn variant_index(decl: &EnumDecl, name: &str) -> usize {
    decl.variants
        .iter()
        .position(|variant| variant.name == name)
        .unwrap()
}
