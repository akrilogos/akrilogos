use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::{self, Write},
};

use serde::{Deserialize, Serialize};
mod builtins;
mod slices;

use builtins::Runtime;

use crate::{
    ast::*,
    checker::{check_functions, CheckOptions, ScalarBits, ScalarOperator, UsizeWidth},
    diagnostics::{Diagnostic, Diagnostics, Span},
    generics::{constant_types, resolve_call, specialize, Instance, TypeMap, MAX_INSTANCES},
    incremental::{Interfaces, Key, TaskKind},
    lexer::integer_value,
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
    for (id, decl) in functions.structs.iter().enumerate() {
        if !decl.formals.is_empty() {
            continue;
        }
        let fields = decl
            .fields
            .iter()
            .map(|field| {
                let ty = functions.resolve_type(decl.span.file, &field.ty);
                function_type(functions, decl.span.file, &BTreeMap::new(), &ty).to_string()
            })
            .collect::<Vec<_>>()
            .join(", ");
        writeln!(ir, "%ak.struct.{id} = type {{ {fields} }}").unwrap();
    }

    for (index, function) in functions.definitions.iter().enumerate() {
        if function.abi == Abi::Builtin {
            continue;
        }
        if function.trait_method.is_some() {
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
            let result = foreign_result(&function.result, functions.usize_bits);
            let params = foreign_parameters(function, functions.usize_bits);
            let symbol = native_symbol(function, functions.target);
            let abi = if function.abi == Abi::C { "ccc " } else { "" };
            writeln!(ir, "declare {abi}{result} @{symbol}({params})").unwrap();
        } else if (mode == CompileMode::Module || entry.is_some_and(|(root, _)| index == root))
            && functions.inferred_types[index]
                .runtime_parameters
                .is_empty()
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
    while module.errors.is_empty() {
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
        if !instance.constants.is_empty() || !instance.types.is_empty() {
            let count = specialization_counts.entry(instance.function).or_insert(0);
            *count += 1;
            if *count > MAX_INSTANCES {
                let function = functions.definitions[instance.function];
                return Err(Diagnostics {
                    items: vec![Diagnostic::error(
                        function.span,
                        "T002",
                        format!(
                            "more than {MAX_INSTANCES} compile-time specializations of `{}`",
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
                    || {
                        let fragment = Fragment::generate(functions, &instance);
                        let success = fragment.errors.is_empty();
                        (fragment, success)
                    },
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
    if !module.errors.is_empty() {
        let mut diagnostics = Diagnostics {
            items: module.errors,
        };
        diagnostics.sort();
        return Err(diagnostics);
    }
    if module
        .instances
        .iter()
        .any(|instance| functions.definitions[instance.function].kind.is_task())
    {
        let size = scalar_type("usize", functions.usize_bits);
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

struct Module<'a> {
    functions: &'a Functions<'a>,
    ids: BTreeMap<Instance, usize>,
    instances: Vec<Instance>,
    strings: BTreeMap<String, usize>,
    string_globals: String,
    frame_layouts: String,
    runtime: BTreeSet<Runtime>,
    errors: Vec<Diagnostic>,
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
            errors: Vec::new(),
        }
    }

    fn intern(&mut self, instance: Instance) -> usize {
        for ty in &instance.types {
            self.functions.track_type_argument(ty);
        }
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
            let size_type = scalar_type("usize", self.functions.usize_bits);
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
    // Failed fragments must not enter the cache. Their diagnostics use the
    // current source locations and are returned to this invocation only.
    #[serde(skip)]
    errors: Vec<Diagnostic>,
}

#[derive(Deserialize, Serialize)]
struct StoredInstance {
    module: Key,
    name: String,
    types: Vec<Type>,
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
                    types: callee.types,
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
            errors: module.errors,
        }
    }

    fn append(self, module: &mut Module<'_>, index: usize, output: &mut String) {
        module.errors.extend(self.errors);
        let mut symbols = vec![index];
        symbols.extend(self.callees.iter().map(|callee| {
            let file = module.functions.file_for_key(&callee.module).unwrap();
            let function = module
                .functions
                .lookup_function(file, &callee.name)
                .unwrap();
            module.intern(Instance {
                function,
                types: callee.types.clone(),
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
            if let Some(struct_id) = symbol.strip_prefix("struct.") {
                let end = struct_id
                    .find(|ch: char| !ch.is_ascii_digit())
                    .unwrap_or(struct_id.len());
                if end != 0 {
                    output.push_str("ak.struct.");
                    output.push_str(&struct_id[..end]);
                    remaining = &struct_id[end..];
                    continue;
                }
            }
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

type IrType = &'static str;

const TAGGED_VALUE: IrType = "{ i32, i64 }";
const TASK_FINISHED: i32 = -1;
const SLICE: IrType = "{ ptr, i32 }";

#[derive(Clone, PartialEq, Eq)]
enum ValueType {
    Simple(IrType),
    NamedStruct(usize),
    Aggregate(std::rc::Rc<str>),
    EnumPayload(usize),
    OwnedEnumPayload { scalars: usize, resources: usize },
    TaskStep { item: IrType, output: TaskOutput },
}

impl From<IrType> for ValueType {
    fn from(ty: IrType) -> Self {
        Self::Simple(ty)
    }
}

impl From<&ValueType> for ValueType {
    fn from(ty: &ValueType) -> Self {
        ty.clone()
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Simple(ty) => formatter.write_str(ty),
            Self::NamedStruct(id) => write!(formatter, "%ak.struct.{id}"),
            Self::Aggregate(ty) => formatter.write_str(ty),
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

#[derive(Clone, PartialEq, Eq)]
enum TaskOutput {
    Value(Box<ValueType>),
    Enum(usize, usize),
}

impl TaskOutput {
    fn value_type(&self) -> ValueType {
        match self {
            Self::Value(ty) => ty.as_ref().clone(),
            Self::Enum(_, fields) => enum_layout(*fields),
        }
    }
}

impl fmt::Display for TaskOutput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.value_type().fmt(formatter)
    }
}

fn task_input_type(kind: &FunctionKind, usize_bits: UsizeWidth) -> IrType {
    match kind {
        FunctionKind::Coroutine(_, input) => scalar_type(input, usize_bits),
        _ => scalar_type("unit", usize_bits),
    }
}

fn task_step_type(
    functions: &Functions<'_>,
    function: &Function,
    types: &TypeMap<'_>,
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
    types: &TypeMap<'_>,
    kind: &TaskStepKind,
    output: &Type,
) -> ValueType {
    let item = match kind {
        TaskStepKind::Poll | TaskStepKind::Timeout => scalar_type("unit", functions.usize_bits),
        TaskStepKind::Coroutine(ty) => scalar_type(ty, functions.usize_bits),
    };
    let ty = specialize(types, &functions.resolve_type(file, output));
    let output = match &ty {
        Type::Enum { id, .. } => TaskOutput::Enum(*id, max_enum_fields(functions.enums[*id])),
        _ => TaskOutput::Value(Box::new(function_type(
            functions,
            file,
            &TypeMap::new(),
            &ty,
        ))),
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

fn enum_field_indices<'a>(
    ty: &'a ValueType,
    fields: &'a [Type],
) -> impl Iterator<Item = String> + 'a {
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

fn scalar_type(name: &str, usize_bits: UsizeWidth) -> IrType {
    match name {
        "Str" => "ptr",
        "bool" => "i1",
        "unit" | "u8" => "i8",
        "u16" => "i16",
        "u32" => "i32",
        "u64" => "i64",
        "f32" => "float",
        "f64" => "double",
        "usize" => match usize_bits {
            UsizeWidth::Bits16 => "i16",
            UsizeWidth::Bits32 => "i32",
            UsizeWidth::Bits64 => "i64",
        },
        _ => unreachable!("unresolved scalar type {name}"),
    }
}

fn resolve_type<'a>(types: &'a TypeMap<'_>, name: &'a str) -> &'a str {
    match types.get(name) {
        Some(Type::Plain(concrete)) => concrete,
        _ => name,
    }
}

fn ir_type(types: &TypeMap<'_>, ty: &Type, usize_bits: UsizeWidth) -> IrType {
    match ty {
        Type::Plain(name) if crate::checker::thread_entry_type(name) || task_capability(name) => {
            "ptr"
        }
        Type::Plain(name) => scalar_type(resolve_type(types, name), usize_bits),
        Type::Struct { .. } | Type::Array { .. } => {
            unreachable!("aggregate layout requires type information")
        }
        Type::Applied { .. } => unreachable!("unresolved generic type in code generation"),
        Type::Ref { .. } | Type::Own(_) | Type::Task { .. } => "ptr",
        Type::Slice { .. } => SLICE,
        Type::Enum { .. } | Type::TaskStep { .. } => {
            unreachable!("aggregate layout requires type information")
        }
    }
}

fn function_type(
    functions: &Functions<'_>,
    file: usize,
    types: &TypeMap<'_>,
    ty: &Type,
) -> ValueType {
    let concrete = specialize(types, &functions.resolve_type(file, ty));
    match &concrete {
        Type::Array { element, length } => {
            let element = function_type(functions, file, &TypeMap::new(), element);
            ValueType::Aggregate(format!("[{length} x {element}]").into())
        }
        Type::TaskStep { kind, output } => {
            task_step_layout(functions, file, &TypeMap::new(), kind, output)
        }
        Type::Enum { id, .. } => enum_type(functions.enums[*id]),
        Type::Struct { id, args, .. } if !args.is_empty() => {
            let decl = functions.structs[*id];
            let fields = decl
                .fields
                .iter()
                .map(|field| {
                    let field = functions.field_type(*id, args, field);
                    function_type(functions, decl.span.file, &TypeMap::new(), &field).to_string()
                })
                .collect::<Vec<_>>()
                .join(", ");
            ValueType::Aggregate(format!("{{ {fields} }}").into())
        }
        Type::Struct { id, .. } => ValueType::NamedStruct(*id),
        _ => ir_type(&TypeMap::new(), &concrete, functions.usize_bits).into(),
    }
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
fn foreign_parameters(function: &Function, usize_bits: UsizeWidth) -> String {
    let mut params = function
        .params
        .iter()
        .map(|param| match &param.ty {
            Type::Slice { .. } if function.abi == Abi::C => "ptr, i32",
            Type::Plain(name) if function.abi == Abi::C && name == "Str" => "ptr, i64",
            _ => ir_type(&BTreeMap::new(), &param.ty, usize_bits),
        })
        .collect::<Vec<_>>();
    if function.abi == Abi::SystemVararg {
        *params.last_mut().expect("trailing system argument") = "...";
    }
    params.join(", ")
}

fn foreign_result(ty: &Type, usize_bits: UsizeWidth) -> IrType {
    if matches!(ty, Type::Plain(name) if name == "unit") {
        "void"
    } else {
        ir_type(&BTreeMap::new(), ty, usize_bits)
    }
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
    Reference,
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
        let operand = if let Some(bits) = float_integer_type(&ty) {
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

fn float_integer_type(ty: &ValueType) -> Option<IrType> {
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
            | ExprKind::Negate(value)
            | ExprKind::IsVariant { value, .. }
            | ExprKind::Await(value)
            | ExprKind::Yield(value)
            | ExprKind::TaskFailure(value) => visit_expr(value, names),
            ExprKind::Binary { left, right, .. } => {
                visit_expr(left, names);
                visit_expr(right, names);
            }
            ExprKind::StartTask {
                allocator,
                task,
                failure,
                ..
            } => {
                visit_expr(allocator, names);
                visit_expr(task, names);
                visit_expr(failure, names);
            }
            ExprKind::Conditional {
                condition, yes, no, ..
            } => {
                visit_expr(condition, names);
                visit_expr(yes, names);
                visit_expr(no, names);
            }
            ExprKind::Borrow { place, .. } | ExprKind::TemporaryBorrow { place, .. } => {
                names.insert(&place.name);
                for index in place.indices() {
                    visit_expr(index, names);
                }
            }
            ExprKind::Copy(place) | ExprKind::Move(place) => {
                for index in place.indices() {
                    visit_expr(index, names);
                }
            }
            ExprKind::Field { base, .. } => visit_expr(base, names),
            ExprKind::Index { base, index } => {
                visit_expr(base, names);
                visit_expr(index, names);
            }
            ExprKind::Struct { fields, .. } => {
                for (_, value) in fields {
                    visit_expr(value, names);
                }
            }
            ExprKind::Array(values) => {
                for value in values {
                    visit_expr(value, names);
                }
            }
            ExprKind::ByteView { args, .. }
            | ExprKind::Slice { args, .. }
            | ExprKind::Call { args, .. }
            | ExprKind::AssociatedCall { args, .. }
            | ExprKind::Variant { payload: args, .. } => {
                for arg in args {
                    visit_expr(arg, names);
                }
            }
            _ => {}
        }
    }

    for stmt in &block.statements {
        match stmt {
            Stmt::Assign { place, value } => {
                visit_expr(value, names);
                for index in place.indices() {
                    visit_expr(index, names);
                }
            }
            Stmt::Bind { value, .. }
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
            Stmt::ForSlice { slice, body, .. } => {
                visit_expr(slice, names);
                collect_borrowed_names(body, names);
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
    source_ty: Type,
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
    types: TypeMap<'a>,
    constant_types: std::borrow::Cow<'a, BTreeMap<usize, Type>>,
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
        let types = instance.type_map(function, inferred_types);
        Self {
            module,
            function,
            inferred_types,
            constant_types: constant_types(&types, inferred_types),
            types,
            constants: instance.constant_map(function),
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
            let source_ty = self
                .module
                .functions
                .resolve_type(self.function.span.file, &param.ty);
            self.bind_local(&param.name, value.with_kind(kind), false, source_ty);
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
  %base = insertvalue {SLICE} poison, ptr %data, 0
  %view = insertvalue {SLICE} %base, i32 %len, 1
  %status = call i32 @ak.{id}({SLICE} %view, i32 %argument, i64 %context)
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
                    source_ty: self
                        .module
                        .functions
                        .resolve_type(self.function.span.file, &param.ty),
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
        let size = scalar_type("usize", self.module.functions.usize_bits);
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

        let input = task_input_type(&self.function.kind, self.module.functions.usize_bits);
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
            &ty,
            format_args!("insertvalue {ty} zeroinitializer, i32 {tag}, 0"),
        );
        let field = if ready { 2 } else { 1 };
        let result = self.instruction(
            &ty,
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

    fn value_kind(&self, file: usize, types: &TypeMap<'_>, ty: &Type) -> ValueKind {
        match specialize(types, &self.module.functions.resolve_type(file, ty)) {
            Type::Enum { id, .. } => ValueKind::Enum(id),
            Type::TaskStep { kind, .. } => ValueKind::TaskStep(kind.variants()),
            Type::Ref { .. } => ValueKind::Reference,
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

    fn bind_local(&mut self, name: &'a str, value: Value, mutable: bool, source_ty: Type) {
        // Borrowing a slice reuses the data pointer, so only rebinding
        // the header or keeping it across suspension requires storage.
        let borrowed =
            self.borrowed_names.contains(name) && !matches!(source_ty, Type::Slice { .. });
        let aggregate = matches!(source_ty, Type::Struct { .. } | Type::Array { .. });
        let storage = if self.task.is_some()
            && (mutable || borrowed || aggregate || self.suspended_locals.contains(name))
        {
            let address = self.frame_slot(value.ty.to_string());
            self.store(&address, &value);
            Storage::Stack(address)
        } else if mutable || borrowed || aggregate {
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
                source_ty,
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

    fn place_address(&mut self, place: &'a Place) -> (ValueType, String, Type) {
        let file = self.function.span.file;
        let local = self.binding(&place.name).clone();
        let mut ty = local.source_ty.clone();
        let mut projections = place.projections.iter();
        let mut address = if let Type::Slice { element, .. } = ty {
            let Some(Projection::Index(index)) = projections.next() else {
                unreachable!("checked slice element place")
            };
            let index = self.expr(index);
            let view = self.read_local(&place.name);
            let (data, len) = self.view_parts(&view);
            self.bounds_check_value(&index, &len);
            ty = *element;
            self.element_address(self.local_type(&ty), &data.operand, &index)
        } else if place.deref {
            let Type::Ref { target, .. } = ty else {
                unreachable!("checked dereference")
            };
            ty = self.module.functions.resolve_type(file, &target.as_type());
            self.read_local(&place.name).operand
        } else {
            local.storage.address().to_owned()
        };
        for projection in projections {
            match projection {
                Projection::Field(name) => {
                    ty = self.module.functions.resolve_type(file, &ty);
                    let Type::Struct { id, args, .. } = ty else {
                        unreachable!("checked field projection")
                    };
                    let declaration = self.module.functions.structs[id];
                    let (field_index, field_ty) = declaration
                        .fields
                        .iter()
                        .enumerate()
                        .find(|(_, field)| field.name == *name)
                        .map(|(index, field)| {
                            (index, self.module.functions.field_type(id, &args, field))
                        })
                        .unwrap();
                    let aggregate = function_type(
                        self.module.functions,
                        file,
                        &self.types,
                        &Type::Struct {
                            id,
                            name: declaration.name.clone(),
                            args,
                        },
                    );
                    address = self.instruction("ptr", format_args!("getelementptr inbounds {aggregate}, ptr {address}, i32 0, i32 {field_index}")).operand;
                    ty = field_ty;
                }
                Projection::Index(index_expr) => {
                    ty = self.module.functions.resolve_type(file, &ty);
                    // A previous projection may have computed an address
                    // before this index suspends and resumes in another poll.
                    let base = Value::new("ptr", address);
                    let saved = self.spill_before_suspend(&base, std::slice::from_ref(index_expr));
                    let index = self.expr(index_expr);
                    address = self.reload_spill(base, saved).operand;
                    match ty {
                        Type::Array { element, length } => {
                            self.check_array_index(index_expr, &index, length);
                            let aggregate = function_type(
                                self.module.functions,
                                file,
                                &self.types,
                                &Type::Array {
                                    element: element.clone(),
                                    length,
                                },
                            );
                            address = self.instruction("ptr", format_args!("getelementptr inbounds {aggregate}, ptr {address}, i32 0, i32 {}", index.operand)).operand;
                            ty = *element;
                        }
                        Type::Slice { element, .. } => {
                            let stored = self.load(SLICE, &address);
                            let (data, length) = self.view_parts(&stored);
                            self.bounds_check_value(&index, &length);
                            ty = *element;
                            address =
                                self.element_address(self.local_type(&ty), &data.operand, &index);
                        }
                        _ => unreachable!("checked array or slice projection"),
                    }
                }
            }
        }
        let value_type = function_type(self.module.functions, file, &self.types, &ty);
        (value_type, address, ty)
    }

    fn check_array_index(&mut self, expr: &Expr, index: &Value, length: u32) {
        // Specialization can make a previously dynamic arithmetic index constant.
        match self.compile_time_value(expr) {
            Some(value) if value >= u64::from(length) => {
                self.module.errors.push(Diagnostic::error(
                    expr.span,
                    "T001",
                    format!("array index {value} is out of bounds for length {length}"),
                ));
            }
            Some(_) => {}
            None => self.bounds_check_value(index, &Value::new("i32", length.to_string())),
        }
    }

    fn bounds_check_value(&mut self, index: &Value, length: &Value) {
        let in_bounds = self.instruction(
            "i1",
            format_args!("icmp ult i32 {}, {}", index.operand, length.operand),
        );
        self.trap_unless(&in_bounds);
    }

    fn trap_unless(&mut self, condition: &Value) {
        self.module.runtime.insert(Runtime::Trap);
        let valid = self.fresh_label();
        let invalid = self.fresh_label();
        self.branch(condition, valid, invalid);
        self.label(invalid);
        writeln!(self.body, "  call void @llvm.trap()\n  unreachable").unwrap();
        self.label(valid);
    }

    fn require_nonzero(&mut self, value: &Value) {
        let nonzero = self.instruction(
            "i1",
            format_args!("icmp ne {} {}, 0", value.ty, value.operand),
        );
        self.trap_unless(&nonzero);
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
        if let Some(bits) = float_integer_type(&value.ty) {
            value = self.cast(value, bits, "bitcast");
        }
        self.cast(value, "i64", "zext")
    }

    fn unpack_scalar(&mut self, value: Value, output: IrType) -> Value {
        if let Some(bits) = float_integer_type(&output.into()) {
            let value = self.cast(value, bits, "trunc");
            return self.cast(value, output, "bitcast");
        }
        self.cast(value, output, "trunc")
    }

    fn load(&mut self, ty: impl Into<ValueType>, address: &str) -> Value {
        let ty = ty.into();
        self.instruction(&ty, format_args!("load {ty}, ptr {address}"))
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
                let source_ty = self
                    .inferred_types
                    .expression_types
                    .get(&value.id)
                    .cloned()
                    .unwrap_or_else(|| Type::Plain("unit".into()));
                let value = self.expr(value);
                if *name == "_" && matches!(value.kind, ValueKind::Task(_)) {
                    let (slot, id) = self.cleanups.last_mut().unwrap().pop().unwrap();
                    self.drop_task_slot(&slot, id);
                } else {
                    self.bind_local(name, value, *mutable, source_ty);
                }
            }
            Stmt::Assign { place, value } => {
                let value = self.expr(value);
                let saved = self.spill_if(&value, place.indices().any(Expr::can_suspend));
                let address = if place.deref || !place.projections.is_empty() {
                    self.place_address(place).1
                } else {
                    self.binding(&place.name).storage.address().to_owned()
                };
                let value = self.reload_spill(value, saved);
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
                if let ExprKind::Slice {
                    operation: SliceOp::SplitAt,
                    args,
                    ..
                } = &value.kind
                {
                    return self.split_match(args, arms);
                }
                if let ExprKind::ByteView {
                    operation: ByteViewOp::Split,
                    args,
                    ..
                } = &value.kind
                {
                    return self.split_match(args, arms);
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
                    self.bind_local(
                        name,
                        Value::constant("i32", u64::from(attempt)),
                        false,
                        Type::Plain("u32".into()),
                    );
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
            Stmt::ForSlice {
                mode,
                name,
                slice,
                body,
                ..
            } => self.for_slice(*mode, name, slice, body),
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
                    self.bind_local(&bindings[0], field, false, Type::Plain("unit".into()));
                } else {
                    let fields = enum_field_indices(&value.ty, payload);
                    for ((binding, ty), field) in bindings.iter().zip(payload).zip(fields) {
                        let owned = matches!(ty, Type::Own(_));
                        let payload = self.instruction(
                            if owned { "ptr" } else { "i64" },
                            format_args!("extractvalue {} {}, {field}", value.ty, value.operand),
                        );
                        let payload = match ty {
                            Type::Plain(name) => self.unpack_scalar(
                                payload,
                                scalar_type(name, self.module.functions.usize_bits),
                            ),
                            Type::Own(_) => payload,
                            _ => unreachable!("checked enum payload type"),
                        };
                        self.bind_local(binding, payload, false, ty.clone());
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
        let source_type = self
            .inferred_types
            .expression_types
            .get(&args[0].id)
            .cloned()
            .unwrap();
        let source_type = self
            .module
            .functions
            .resolve_type(self.function.span.file, &source_type);
        let element_ir = self.local_type(source_type.slice_element().unwrap());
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
        let right_data = self.element_address(element_ir.clone(), &data.operand, &at);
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
        self.bind_local(left_name, left, false, source_type.clone());
        self.bind_local(right_name, right, false, source_type);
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
        let types = instance.type_map(
            function,
            &self.module.functions.inferred_types[instance.function],
        );
        let ty = task_step_type(self.module.functions, function, &types);
        self.instruction(
            &ty,
            format_args!(
                "call {ty} @ak.{id}(ptr {}, ptr {wake}, {} {})",
                task.operand, input.ty, input.operand
            ),
        )
    }

    fn task_payload(&mut self, step: &Value, tag: usize) -> Value {
        let ValueType::TaskStep { item, output } = &step.ty else {
            unreachable!()
        };
        let (ty, kind) = match (tag, output) {
            (0, _) => ((*item).into(), ValueKind::Plain),
            (_, TaskOutput::Enum(id, _)) => (output.value_type(), ValueKind::Enum(*id)),
            (_, TaskOutput::Value(_)) => (output.value_type(), ValueKind::Plain),
        };
        let field = tag + 1;
        self.instruction(
            &ty,
            format_args!("extractvalue {} {}, {field}", step.ty, step.operand),
        )
        .with_kind(kind)
    }

    fn spill_before_suspend(&mut self, value: &Value, later: &[Expr]) -> Option<String> {
        self.spill_if(value, later.iter().any(Expr::can_suspend))
    }

    fn spill_if(&mut self, value: &Value, can_suspend: bool) -> Option<String> {
        if !can_suspend || !value.operand.starts_with('%') {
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
            &left_result.ty,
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
            &step.ty,
            format_args!(
                "phi {} [ {}, %bb{ready} ], [ zeroinitializer, %bb{expired} ]",
                step.ty, step.operand
            ),
        )
        .with_kind(ValueKind::TaskStep(TaskStepKind::Timeout.variants()))
    }

    fn await_task(&mut self, expr: &'a Expr) -> Value {
        let constructed_here = matches!(expr.kind, ExprKind::StartTask { .. });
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

    fn scalar_negate(&mut self, value: &Value) -> Value {
        if float_integer_type(&value.ty).is_some() {
            self.instruction(
                &value.ty,
                format_args!("fneg {} {}", value.ty, value.operand),
            )
        } else {
            self.instruction(
                &value.ty,
                format_args!("sub {} 0, {}", value.ty, value.operand),
            )
        }
    }

    fn scalar_binary(&mut self, op: BinaryOp, a: &Value, b: &Value) -> Value {
        let is_float = matches!(a.ty, ValueType::Simple("float" | "double"));
        if matches!(op, BinaryOp::Divide) && !is_float {
            self.require_nonzero(b);
        }
        let (opcode, out) = match op {
            BinaryOp::Add => (if is_float { "fadd" } else { "add" }, a.ty.clone()),
            BinaryOp::Subtract => (if is_float { "fsub" } else { "sub" }, a.ty.clone()),
            BinaryOp::Multiply => (if is_float { "fmul" } else { "mul" }, a.ty.clone()),
            BinaryOp::Divide => (if is_float { "fdiv" } else { "udiv" }, a.ty.clone()),
            BinaryOp::MatrixMultiply => {
                unreachable!("matrix multiply has an aggregate result")
            }
            BinaryOp::Equal => (
                if is_float { "fcmp oeq" } else { "icmp eq" },
                ValueType::Simple("i1"),
            ),
            BinaryOp::NotEqual => (
                if is_float { "fcmp une" } else { "icmp ne" },
                ValueType::Simple("i1"),
            ),
            BinaryOp::Less => (
                if is_float { "fcmp olt" } else { "icmp ult" },
                ValueType::Simple("i1"),
            ),
            BinaryOp::LessEqual => (
                if is_float { "fcmp ole" } else { "icmp ule" },
                ValueType::Simple("i1"),
            ),
            BinaryOp::Greater => (
                if is_float { "fcmp ogt" } else { "icmp ugt" },
                ValueType::Simple("i1"),
            ),
            BinaryOp::GreaterEqual => (
                if is_float { "fcmp oge" } else { "icmp uge" },
                ValueType::Simple("i1"),
            ),
        };
        self.instruction(
            out,
            format_args!("{opcode} {} {}, {}", a.ty, a.operand, b.operand),
        )
    }

    fn component(&mut self, value: &Value, element: &ValueType, index: usize) -> Value {
        if &value.ty == element {
            return value.clone();
        }
        self.instruction(
            element,
            format_args!("extractvalue {} {}, {index}", value.ty, value.operand),
        )
    }

    fn insert_component(&mut self, result: &Value, item: &Value, index: usize) -> Value {
        self.instruction(
            &result.ty,
            format_args!(
                "insertvalue {} {}, {} {}, {index}",
                result.ty, result.operand, item.ty, item.operand
            ),
        )
    }

    fn matrix_multiply(&mut self, lhs: &Expr, rhs: &Expr, left: Value, right: Value) -> Value {
        let functions = self.module.functions;
        let types = &self.inferred_types.expression_types;
        let product = functions
            .matrix_product(&types[&lhs.id], &types[&rhs.id])
            .expect("checked matrix dimensions");
        let Type::Struct { id, args, .. } = product.result else {
            unreachable!("matrix products return aggregates")
        };
        let field = functions.field_type(*id, args, &functions.structs[*id].fields[0]);
        let element = self.local_type(&field);
        let mut result = Value::new(self.local_type(product.result), "zeroinitializer".into());
        let mut extract = |value: &Value, fields: &[usize]| {
            fields
                .iter()
                .map(|&i| self.component(value, &element, i))
                .collect::<Vec<_>>()
        };
        let a = extract(&left, &product.left);
        let b = extract(&right, &product.right);
        // A square product uses the common layout. A row or column product
        // preserves the vector operand's field order.
        let output = if product.result == &types[&lhs.id] {
            &product.left
        } else {
            &product.right
        };
        for (position, &index) in output.iter().enumerate() {
            let row = position / product.columns;
            let col = position % product.columns;
            let start = row * product.inner;
            let mut sum = self.scalar_binary(BinaryOp::Multiply, &a[start], &b[col]);
            for k in 1..product.inner {
                let term = self.scalar_binary(
                    BinaryOp::Multiply,
                    &a[start + k],
                    &b[k * product.columns + col],
                );
                sum = self.scalar_binary(BinaryOp::Add, &sum, &term);
            }
            result = self.insert_component(&result, &sum, index);
        }
        result
    }

    // The checker guarantees a nonempty homogeneous struct. Resolve the component
    // once, after substituting both the struct and enclosing function parameters.
    fn aggregate_math(
        &mut self,
        ty: &Type,
        left: Value,
        binary: Option<(BinaryOp, Value)>,
    ) -> Value {
        let Type::Struct { id, args, .. } = ty else {
            unreachable!("checked aggregate")
        };
        let decl = self.module.functions.structs[*id];
        let field = self.module.functions.field_type(*id, args, &decl.fields[0]);
        let element = self.local_type(&field);
        if let Some((op @ (BinaryOp::Equal | BinaryOp::NotEqual), right)) = &binary {
            let combine = if matches!(op, BinaryOp::Equal) {
                "and"
            } else {
                "or"
            };
            let mut result: Option<Value> = None;
            for index in 0..decl.fields.len() {
                let a = self.component(&left, &element, index);
                let b = self.component(right, &element, index);
                let item = self.scalar_binary(*op, &a, &b);
                result = Some(match result {
                    None => item,
                    Some(previous) => self.instruction(
                        "i1",
                        format_args!("{combine} i1 {}, {}", previous.operand, item.operand),
                    ),
                });
            }
            return result.expect("checked nonempty aggregate");
        }
        let mut result = Value::new(self.local_type(ty), "zeroinitializer".into());

        for index in 0..decl.fields.len() {
            let a = self.component(&left, &element, index);
            let item = if let Some((op, right)) = &binary {
                let b = self.component(right, &element, index);
                self.scalar_binary(*op, &a, &b)
            } else {
                self.scalar_negate(&a)
            };
            result = self.insert_component(&result, &item, index);
        }
        result
    }

    fn expr(&mut self, expr: &'a Expr) -> Value {
        match &expr.kind {
            ExprKind::Yield(value) => {
                let value = self.expr(value);
                let resume = self.fresh_label();
                self.suspend(resume, value);
                self.label(resume);
                Value::new(
                    task_input_type(&self.function.kind, self.module.functions.usize_bits),
                    "%input".into(),
                )
            }
            ExprKind::Await(task) => self.await_task(task),
            ExprKind::Unsafe(value) | ExprKind::TaskFailure(value) => self.expr(value),
            ExprKind::StartTask {
                allocator,
                task,
                failure,
                ..
            } => {
                let ExprKind::Call {
                    name,
                    actuals,
                    args,
                    token_offset,
                } = &task.kind
                else {
                    unreachable!("checked task construction")
                };
                self.call(
                    name,
                    actuals,
                    args,
                    *token_offset,
                    Some((allocator, failure)),
                    None,
                )
            }
            ExprKind::ByteView {
                operation, args, ..
            } => self.byte_view_call(*operation, args),
            ExprKind::Slice {
                operation, args, ..
            } => self.slice_call(*operation, args),
            ExprKind::Not(value) => {
                let value = self.expr(value);
                self.instruction("i1", format_args!("xor i1 {}, true", value.operand))
            }
            ExprKind::Negate(value) => {
                let value = self.expr(value);
                match self.inferred_types.expression_types.get(&expr.id) {
                    Some(ty @ Type::Struct { .. }) => self.aggregate_math(ty, value, None),
                    _ => self.scalar_negate(&value),
                }
            }
            ExprKind::Binary { op, left, right } => {
                let a = self.expr(left);
                let saved = self.spill_before_suspend(&a, std::slice::from_ref(right));
                let b = self.expr(right);
                let a = self.reload_spill(a, saved);
                if matches!(op, BinaryOp::MatrixMultiply) {
                    return self.matrix_multiply(left, right, a, b);
                }
                // Equality produces a Boolean even for aggregate operands.
                let id = if op.is_equality() { left.id } else { expr.id };
                match self.inferred_types.expression_types.get(&id) {
                    Some(ty @ Type::Struct { .. }) => self.aggregate_math(ty, a, Some((*op, b))),
                    _ => self.scalar_binary(*op, &a, &b),
                }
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
                    &yes.ty,
                    format_args!(
                        "phi {} [ {}, %bb{yes_end} ], [ {}, %bb{no_end} ]",
                        yes.ty, yes.operand, no.operand
                    ),
                )
                .with_kind(yes.kind)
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
            ExprKind::Copy(place) | ExprKind::Move(place) => {
                if !place.deref && place.projections.is_empty() {
                    self.read_local(&place.name)
                } else {
                    let (ty, address, source_ty) = self.place_address(place);
                    let kind = self.value_kind(self.function.span.file, &self.types, &source_ty);
                    self.load(ty, &address).with_kind(kind)
                }
            }
            ExprKind::Field { base, name } => {
                let source_ty = self
                    .inferred_types
                    .expression_types
                    .get(&base.id)
                    .cloned()
                    .unwrap();
                let Type::Struct { id, .. } = self
                    .module
                    .functions
                    .resolve_type(self.function.span.file, &source_ty)
                else {
                    unreachable!("checked field expression with {source_ty:?}")
                };
                let declaration = self.module.functions.structs[id];
                let index = declaration
                    .fields
                    .iter()
                    .position(|field| field.name == *name)
                    .unwrap();
                let base_value = self.expr(base);
                let result_ty = self
                    .inferred_types
                    .expression_types
                    .get(&expr.id)
                    .cloned()
                    .unwrap();
                let result_type = self.local_type(&result_ty);
                self.instruction(
                    result_type,
                    format_args!(
                        "extractvalue {} {}, {index}",
                        base_value.ty, base_value.operand
                    ),
                )
            }
            ExprKind::Index { base, index } => {
                let source_ty = self
                    .inferred_types
                    .expression_types
                    .get(&base.id)
                    .cloned()
                    .unwrap();
                let source_ty = self
                    .module
                    .functions
                    .resolve_type(self.function.span.file, &source_ty);
                let base_value = self.expr(base);
                let saved_base =
                    self.spill_before_suspend(&base_value, std::slice::from_ref(index));
                let index_value = self.expr(index);
                let base_value = self.reload_spill(base_value, saved_base);
                let (element, data) = match source_ty {
                    Type::Array { element, length } => {
                        let slot = self.fresh_value();
                        writeln!(self.allocas, "  {slot} = alloca {}", base_value.ty).unwrap();
                        self.store(&slot, &base_value);
                        let data = self
                            .instruction(
                                "ptr",
                                format_args!(
                                    "getelementptr inbounds {}, ptr {slot}, i32 0, i32 0",
                                    base_value.ty
                                ),
                            )
                            .operand;
                        self.check_array_index(index, &index_value, length);
                        (*element, data)
                    }
                    Type::Slice { element, .. } => {
                        let (data, length) = self.view_parts(&base_value);
                        self.bounds_check_value(&index_value, &length);
                        (*element, data.operand)
                    }
                    _ => unreachable!("checked array or slice expression"),
                };
                let element_ir = self.local_type(&element);
                let address = self.element_address(element_ir.clone(), &data, &index_value);
                let kind = self.value_kind(self.function.span.file, &self.types, &element);
                self.load(element_ir, &address).with_kind(kind)
            }
            ExprKind::Struct { name, fields, .. } => {
                let id = self
                    .module
                    .functions
                    .find_struct(self.function.span.file, name)
                    .unwrap();
                let declaration = self.module.functions.structs[id];
                let struct_ty = self
                    .inferred_types
                    .expression_types
                    .get(&expr.id)
                    .cloned()
                    .unwrap_or(Type::Struct {
                        id,
                        name: name.clone(),
                        args: Vec::new(),
                    });
                let ty = self.local_type(&struct_ty);
                let mut value = Value::new(&ty, "zeroinitializer".into());
                for (field_name, field_expr) in fields {
                    let index = declaration
                        .fields
                        .iter()
                        .position(|field| field.name == *field_name)
                        .unwrap();
                    let saved = self.spill_before_suspend(&value, std::slice::from_ref(field_expr));
                    let field_value = self.expr(field_expr);
                    value = self.reload_spill(value, saved);
                    value = self.instruction(
                        &ty,
                        format_args!(
                            "insertvalue {ty} {}, {} {}, {index}",
                            value.operand, field_value.ty, field_value.operand
                        ),
                    );
                }
                value
            }
            ExprKind::Array(values) => {
                let source_ty = self
                    .inferred_types
                    .expression_types
                    .get(&expr.id)
                    .cloned()
                    .unwrap();
                let Type::Array { .. } = self
                    .module
                    .functions
                    .resolve_type(self.function.span.file, &source_ty)
                else {
                    unreachable!("checked array literal")
                };
                let ty = self.local_type(&source_ty);
                let mut value = Value::new(&ty, "zeroinitializer".into());
                for (index, item) in values.iter().enumerate() {
                    let saved = self.spill_before_suspend(&value, std::slice::from_ref(item));
                    let item_value = self.expr(item);
                    value = self.reload_spill(value, saved);
                    value = self.instruction(
                        &ty,
                        format_args!(
                            "insertvalue {ty} {}, {} {}, {index}",
                            value.operand, item_value.ty, item_value.operand
                        ),
                    );
                }
                value
            }
            ExprKind::ViewPlace(_) => unreachable!("view places are lowered by their operation"),
            ExprKind::TemporaryBorrow { place, .. }
                if place.projections.is_empty()
                    && !place.deref
                    && matches!(self.binding(&place.name).kind, ValueKind::Reference) =>
            {
                self.read_local(&place.name)
            }
            ExprKind::Borrow { place, .. } | ExprKind::TemporaryBorrow { place, .. } => {
                if place.projections.is_empty()
                    && matches!(self.binding(&place.name).source_ty, Type::Slice { .. })
                {
                    return self.read_local(&place.name);
                }
                let (_, address, ty) = self.place_address(place);
                match ty {
                    Type::Array { length, .. } => self.array_view(address, length),
                    Type::Slice { .. } => self.load(SLICE, &address),
                    _ => Value::new("ptr", address).with_kind(ValueKind::Reference),
                }
            }
            ExprKind::Call {
                name,
                actuals,
                args,
                token_offset,
            } => self.call(name, actuals, args, *token_offset, None, None),
            ExprKind::AssociatedCall {
                name,
                member,
                actuals,
                args,
                token_offset,
            } => {
                if self
                    .module
                    .functions
                    .find_enum(self.function.span.file, name)
                    .is_some()
                {
                    self.enum_variant(name, member, args)
                } else {
                    let (index, function) = self
                        .module
                        .functions
                        .trait_method(self.function.span.file, name, member)
                        .expect("checked trait-associated call");
                    self.call(
                        &function.name,
                        actuals,
                        args,
                        *token_offset,
                        None,
                        Some(index),
                    )
                }
            }
            ExprKind::Variant {
                ty,
                variant,
                payload,
            } => self.enum_variant(ty, variant, payload),
            ExprKind::Integer {
                digits,
                ty,
                token_offset,
            } => {
                let ty = ty
                    .as_deref()
                    .unwrap_or_else(|| &self.inferred_types.integers[token_offset]);
                let concrete = resolve_type(&self.types, ty);
                let number = integer_value(digits).expect("checked integer literal");
                if concrete != ty && number > self.module.functions.integer_max(concrete) {
                    self.module.errors.push(Diagnostic::error(
                        expr.span,
                        "T001",
                        format!("integer literal out of range for `{concrete}`"),
                    ));
                }
                let bits = integer_literal_bits(number, concrete);
                Value::constant(
                    scalar_type(concrete, self.module.functions.usize_bits),
                    bits,
                )
            }
            ExprKind::Float { number, ty } => Value::constant(
                scalar_type(ty, self.module.functions.usize_bits),
                finite_float_bits(number, ty).unwrap(),
            ),
            ExprKind::StringLiteral(text) => self.module.intern_string(text),
            ExprKind::Bool(value) => Value::constant("i1", u64::from(*value)),
            ExprKind::Unit => Value::constant("i8", 0),
        }
    }

    fn enum_variant(&mut self, enum_name: &str, variant: &str, payload: &'a [Expr]) -> Value {
        let functions = self.module.functions;
        let id = functions
            .find_enum(self.function.span.file, enum_name)
            .unwrap();
        let declaration = functions.enums[id];
        let index = variant_index(declaration, variant);
        let kind = ValueKind::Enum(id);
        let ty = enum_type(declaration);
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
        let mut value = Value::new(&ty, operand);
        let fields = &declaration.variants[index].payload;
        let indices = enum_field_indices(&ty, fields);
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
                &ty,
                format_args!(
                    "insertvalue {ty} {}, {} {}, {field}",
                    value.operand, payload.ty, payload.operand
                ),
            );
        }
        value.with_kind(kind)
    }

    fn compile_time_value(&self, expr: &Expr) -> Option<u64> {
        self.module.functions.compile_time_value_typed(
            self.function.span.file,
            &self.constants,
            &self.constant_types,
            expr,
        )
    }

    fn call(
        &mut self,
        name: &str,
        actuals: &'a [Actual],
        args: &'a [Expr],
        token_offset: usize,
        construction: Option<(&'a Expr, &'a Expr)>,
        resolved_index: Option<usize>,
    ) -> Value {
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
        if let Some(conversion) = self
            .module
            .functions
            .scalar_bits(self.function.span.file, name)
        {
            let [Actual::Type(Type::Plain(ty))] = actuals else {
                unreachable!()
            };
            let value = self.expr(&args[0]);
            match conversion {
                ScalarBits::Pack => return self.pack_scalar(value),
                ScalarBits::Unpack => {
                    return self.unpack_scalar(
                        value,
                        scalar_type(
                            resolve_type(&self.types, ty),
                            self.module.functions.usize_bits,
                        ),
                    );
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
                ScalarOperator::Less if float_integer_type(&left.ty).is_some() => "fcmp olt",
                ScalarOperator::Equal if float_integer_type(&left.ty).is_some() => "fcmp oeq",
                ScalarOperator::Less => "icmp ult",
                ScalarOperator::Equal => "icmp eq",
                ScalarOperator::Add if float_integer_type(&left.ty).is_some() => "fadd",
                ScalarOperator::Subtract if float_integer_type(&left.ty).is_some() => "fsub",
                ScalarOperator::Multiply if float_integer_type(&left.ty).is_some() => "fmul",
                ScalarOperator::Divide if float_integer_type(&left.ty).is_some() => "fdiv",
                ScalarOperator::Remainder if float_integer_type(&left.ty).is_some() => "frem",
                ScalarOperator::Add => "add",
                ScalarOperator::Subtract => "sub",
                ScalarOperator::Multiply => "mul",
                ScalarOperator::Divide => "udiv",
                ScalarOperator::Remainder => "urem",
                ScalarOperator::BitAnd => "and",
            };
            return self.instruction(
                scalar_type(operation.result(), self.module.functions.usize_bits),
                format_args!("{opcode} {} {}, {}", left.ty, left.operand, right.operand),
            );
        }

        let found_index = resolved_index.unwrap_or_else(|| {
            self.module
                .functions
                .find(self.function.span.file, name)
                .expect("checked function call")
        });
        let functions = self.module.functions;
        let arguments = self
            .inferred_types
            .calls
            .get(&token_offset)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let target = resolve_call(
            functions,
            &functions.inferred_types,
            found_index,
            arguments,
            &self.types,
        )
        .expect("checked static call target");
        let index = target.index;
        let callee = functions.definitions[index];
        let type_map = target.arguments;
        let types = target.runtime_types;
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
                let value = self.module.functions.evaluate_constant(
                    self.function.span.file,
                    &self.constants,
                    &self.constant_types,
                    arg,
                );
                constants.push(value.unwrap_or_else(|error| {
                    let (span, message) = match error {
                        crate::project::ConstantError::DivisionByZero(span) => {
                            (span, "integer division by zero in comptime argument")
                        }
                        crate::project::ConstantError::Overflow(span) => (
                            span,
                            "integer arithmetic overflows its type at compile time",
                        ),
                        crate::project::ConstantError::Unknown => (
                            arg.span,
                            "comptime argument cannot be evaluated to a constant value",
                        ),
                    };
                    self.module
                        .errors
                        .push(Diagnostic::error(span, "T002", message));
                    0
                }));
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
                    Type::Slice { .. } => {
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
            let abi_result = foreign_result(&callee.result, self.module.functions.usize_bits);
            let symbol = native_symbol(callee, self.module.functions.target);
            let variadic = if callee.abi == Abi::SystemVararg {
                format!(
                    " ({})",
                    foreign_parameters(callee, self.module.functions.usize_bits)
                )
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
            &result,
            format_args!("call {result} @ak.{id}({})", runtime.join(", ")),
        )
        .with_kind(kind)
    }

    fn byte_view_call(&mut self, operation: ByteViewOp, args: &'a [Expr]) -> Value {
        if matches!(operation, ByteViewOp::Create) {
            self.module.runtime.insert(Runtime::View);
            let buffer = self.expr(&args[0]);
            return self.instruction(
                SLICE,
                format_args!("call {SLICE} @__akrt.view(ptr {})", buffer.operand),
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
        let address = self.element_address("i8".into(), &data.operand, &index);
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
