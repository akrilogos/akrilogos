use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

use crate::{
    ast::*,
    checker::{check_functions, CheckOptions, ScalarBits, ScalarOperator},
    diagnostics::{Diagnostic, Diagnostics, Span},
    parse_source,
    project::Functions,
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
        let functions = Functions::single(&program, &mut diagnostics);
        check_functions(&functions, &CheckOptions::default(), &mut diagnostics);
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
    let main = functions
        .definitions
        .iter()
        .copied()
        .enumerate()
        .find(|(_, function)| function.span.file == 0 && function.name == "main");
    let entry = main.filter(|(_, function)| {
        let mut streams = BTreeSet::new();
        function.body.is_some()
            && function.formals.is_empty()
            && function.params.iter().all(|param| {
                !param.comptime && entry_stream(&param.ty).is_some_and(|name| streams.insert(name))
            })
            && matches!(&function.result, Type::Plain(name) if name == "unit" || name == "u32")
    });
    if mode == CompileMode::Executable && entry.is_none() {
        return Err(Diagnostics {
            items: vec![Diagnostic::error(
                main.map_or(Span::new(0, 0), |(_, function)| function.span),
                "C001",
                "an executable requires `main` returning `unit` or `u32`, with at most one parameter of each of `own Stdin`, `own Stdout`, and `own Stderr`",
            )],
        });
    }

    let mut module = Module::new(functions);
    let mut ir = String::from("source_filename = \"akrilogos\"\n\n");
    for (index, function) in functions.definitions.iter().enumerate() {
        if function.body.is_none() {
            if !cfg!(all(
                target_os = "linux",
                target_arch = "x86_64",
                target_pointer_width = "64"
            )) {
                return Err(Diagnostics {
                    items: vec![Diagnostic::error(
                        function.span,
                        "C002",
                        "C ABI imports currently target Linux x86-64",
                    )],
                });
            }
            let result = foreign_result(&function.result);
            let params = function
                .params
                .iter()
                .map(|param| ir_type(&BTreeMap::new(), &param.ty))
                .collect::<Vec<_>>();
            writeln!(
                ir,
                "declare ccc {result} @{}({})",
                function.name,
                params.join(", ")
            )
            .unwrap();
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
    let mut index = 0;
    while let Some(instance) = module.instances.get(index).cloned() {
        FunctionIr::new(&mut module, &instance).emit(index, &mut ir);
        index += 1;
    }
    if module.uses_view_adapter {
        writeln!(ir, "declare ccc {BYTE_VIEW} @{BYTE_VIEW_ADAPTER}(ptr)").unwrap();
    }
    ir.push_str(&module.string_globals);

    if let Some((function, entry)) = entry {
        let index = module.ids[&Instance {
            function,
            types: Vec::new(),
            constants: Vec::new(),
        }];
        writeln!(ir, "define i32 @main() {{\nentry:").unwrap();
        let mut args = Vec::new();
        for (param_index, param) in entry.params.iter().enumerate() {
            let symbol = entry_stream(&param.ty).unwrap();
            writeln!(ir, "  %stream{param_index} = call ccc ptr @{symbol}()").unwrap();
            args.push(format!("ptr %stream{param_index}"));
        }
        let args = args.join(", ");
        if entry.result == Type::Plain("unit".into()) {
            writeln!(ir, "  call i8 @ak.{index}({args})\n  ret i32 0").unwrap();
        } else {
            writeln!(
                ir,
                "  %status = call i32 @ak.{index}({args})\n  ret i32 %status"
            )
            .unwrap();
        }
        writeln!(ir, "}}").unwrap();
    }
    Ok(ir)
}

fn entry_stream(ty: &Type) -> Option<&'static str> {
    match ty {
        Type::Own(name) if name.args.is_empty() => match name.name.as_str() {
            "Stdin" => Some("ak_std_entry_stdin"),
            "Stdout" => Some("ak_std_entry_stdout"),
            "Stderr" => Some("ak_std_entry_stderr"),
            _ => None,
        },
        _ => None,
    }
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Instance<'a> {
    function: usize,
    types: Vec<&'a str>,
    constants: Vec<u64>,
}

struct Module<'a> {
    functions: &'a Functions<'a>,
    ids: BTreeMap<Instance<'a>, usize>,
    instances: Vec<Instance<'a>>,
    strings: BTreeMap<&'a str, usize>,
    string_globals: String,
    uses_view_adapter: bool,
}

impl<'a> Module<'a> {
    fn new(functions: &'a Functions<'a>) -> Self {
        Self {
            functions,
            ids: BTreeMap::new(),
            instances: Vec::new(),
            strings: BTreeMap::new(),
            string_globals: String::new(),
            uses_view_adapter: false,
        }
    }

    fn intern(&mut self, instance: Instance<'a>) -> usize {
        // Reserve the symbol before emitting the body so recursion reuses it.
        let next = self.instances.len();
        let id = *self.ids.entry(instance.clone()).or_insert(next);
        if id == next {
            self.instances.push(instance);
        }
        id
    }

    fn intern_string(&mut self, text: &'a str) -> Value {
        let next = self.strings.len();
        let id = *self.strings.entry(text).or_insert(next);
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
        Value {
            ty: "ptr",
            operand: format!("@ak.str.{id}"),
        }
    }
}

type IrType = &'static str;

const TAGGED_VALUE: IrType = "{ i32, i64 }";
const BYTE_VIEW: IrType = "{ ptr, i32 }";

fn enum_type(decl: &EnumDecl) -> IrType {
    if decl
        .variants
        .iter()
        .any(|variant| variant.payload.is_some())
    {
        TAGGED_VALUE
    } else {
        "i32"
    }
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
        Type::Plain(name) if name == "ThreadEntry" => "ptr",
        Type::Plain(name) => scalar_type(resolve_type(types, name)),
        Type::Ref { .. } | Type::Own(_) => "ptr",
        Type::ByteView { .. } => BYTE_VIEW,
        Type::Enum { .. } => unreachable!("enum layout requires its declaration"),
    }
}

fn function_type(
    functions: &Functions<'_>,
    file: usize,
    types: &BTreeMap<&str, &str>,
    ty: &Type,
) -> IrType {
    if let Type::Plain(name) = ty {
        if let Some(id) = functions.find_enum(file, name) {
            return enum_type(functions.enums[id]);
        }
    }
    ir_type(types, ty)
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
        Formal::Type { name, .. } => Some(name.as_str()),
        Formal::Lifetime(_) => None,
    })
}

#[derive(Clone)]
struct Value {
    ty: IrType,
    operand: String,
}

impl Value {
    fn constant(ty: IrType, number: u64) -> Self {
        let operand = if let Some(bits) = float_integer_type(ty) {
            format!("bitcast ({bits} {number} to {ty})")
        } else {
            number.to_string()
        };
        Self { ty, operand }
    }
}

fn float_integer_type(ty: IrType) -> Option<IrType> {
    match ty {
        "float" => Some("i32"),
        "double" => Some("i64"),
        _ => None,
    }
}

fn collect_borrowed_names<'a>(block: &'a Block, names: &mut BTreeSet<&'a str>) {
    fn visit_expr<'a>(expr: &'a Expr, names: &mut BTreeSet<&'a str>) {
        match &expr.kind {
            ExprKind::Borrow { name, .. } => {
                names.insert(name);
            }
            ExprKind::Call { args, .. } => {
                for arg in args {
                    visit_expr(&arg.value, names);
                }
            }
            ExprKind::Variant {
                payload: Some(payload),
                ..
            } => visit_expr(payload, names),
            _ => {}
        }
    }

    for stmt in &block.statements {
        match stmt {
            Stmt::Bind { value, .. }
            | Stmt::Assign { value, .. }
            | Stmt::Return(value, _)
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
            Stmt::Loop(body) | Stmt::Region { body, .. } => collect_borrowed_names(body, names),
            Stmt::Break(_) | Stmt::Continue(_) => {}
        }
    }
}

#[derive(Clone)]
struct Local<'a> {
    ty: IrType,
    storage: Storage,
    target: Option<&'a str>,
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
}

struct FunctionIr<'a, 'm> {
    module: &'m mut Module<'a>,
    function: &'a Function,
    types: BTreeMap<&'a str, &'a str>,
    constants: BTreeMap<&'a str, u64>,
    scopes: Vec<BTreeMap<&'a str, Local<'a>>>,
    borrowed_names: BTreeSet<&'a str>,
    loops: Vec<LoopTargets>,
    allocas: String,
    body: String,
    next_value: usize,
    next_label: usize,
}

impl<'a, 'm> FunctionIr<'a, 'm> {
    fn new(module: &'m mut Module<'a>, instance: &Instance<'a>) -> Self {
        let function = module.functions.definitions[instance.function];
        Self {
            module,
            function,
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
            scopes: vec![BTreeMap::new()],
            borrowed_names: BTreeSet::new(),
            loops: Vec::new(),
            allocas: String::new(),
            body: String::new(),
            next_value: 0,
            next_label: 0,
        }
    }

    fn emit(mut self, id: usize, ir: &mut String) {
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
                Value { ty, operand }
            };
            self.bind(&param.name, &param.ty, value, false);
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
    }

    fn bind(&mut self, name: &'a str, ty: &'a Type, value: Value, mutable: bool) {
        let target = match ty {
            Type::Ref { target, .. } => Some(resolve_type(&self.types, &target.name)),
            _ => None,
        };
        self.bind_local(name, value, target, mutable)
    }

    fn local_type(&self, ty: &Type) -> IrType {
        function_type(
            self.module.functions,
            self.function.span.file,
            &self.types,
            ty,
        )
    }

    fn bind_local(&mut self, name: &'a str, value: Value, target: Option<&'a str>, mutable: bool) {
        let storage = if mutable || self.borrowed_names.contains(name) {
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
                target,
            },
        );
    }

    fn binding(&self, name: &str) -> &Local<'a> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
            .unwrap()
    }

    fn read_local(&mut self, name: &str) -> Value {
        let local = self.binding(name).clone();
        match local.storage {
            Storage::Value(operand) => Value {
                ty: local.ty,
                operand,
            },
            Storage::Stack(address) => self.load(local.ty, &address),
        }
    }

    fn dereference(&mut self, name: &str) -> (IrType, String) {
        let ty = scalar_type(self.binding(name).target.unwrap());
        (ty, self.read_local(name).operand)
    }

    fn fresh_value(&mut self) -> String {
        let id = self.next_value;
        self.next_value += 1;
        format!("%v{id}")
    }

    fn instruction(&mut self, ty: IrType, instruction: std::fmt::Arguments<'_>) -> Value {
        let operand = self.fresh_value();
        writeln!(self.body, "  {operand} = {instruction}").unwrap();
        Value { ty, operand }
    }

    fn cast(&mut self, value: Value, output: IrType, opcode: &str) -> Value {
        if value.ty == output {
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
        if let Some(bits) = float_integer_type(output) {
            let value = self.cast(value, bits, "trunc");
            return self.cast(value, output, "bitcast");
        }
        self.cast(value, output, "trunc")
    }

    fn load(&mut self, ty: IrType, address: &str) -> Value {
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

    /// Return whether control falls through to the next statement.
    fn block(&mut self, block: &'a Block) -> bool {
        self.scopes.push(BTreeMap::new());
        for statement in &block.statements {
            if !self.statement(statement) {
                self.scopes.pop();
                return false;
            }
        }
        self.scopes.pop();
        true
    }

    fn statement(&mut self, stmt: &'a Stmt) -> bool {
        match stmt {
            Stmt::Bind {
                name,
                ty,
                value,
                mutable,
                ..
            } => {
                let value = self.expr(value);
                self.bind(name, ty, value, *mutable);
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
                writeln!(self.body, "  ret {} {}", value.ty, value.operand).unwrap();
                return false;
            }
            Stmt::Expr(expr) => {
                self.expr(expr);
            }
            Stmt::If { condition, yes, no } => {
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
                return self.match_arms(value, arms);
            }
            Stmt::Loop(body) => {
                let header = self.fresh_label();
                let exit = self.fresh_label();
                self.loops.push(LoopTargets {
                    header,
                    exit,
                    has_break: false,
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
                let exit = targets.exit;
                self.jump(exit);
                return false;
            }
            Stmt::Continue(_) => {
                let header = self.loops.last().unwrap().header;
                self.jump(header);
                return false;
            }
        }
        true
    }

    fn match_arms(&mut self, value: Value, arms: &'a [MatchArm]) -> bool {
        let decl = self.enum_decl(arms[0].ty.as_deref().unwrap());
        let tag = if value.ty == TAGGED_VALUE {
            self.instruction(
                "i32",
                format_args!("extractvalue {TAGGED_VALUE} {}, 0", value.operand),
            )
            .operand
        } else {
            value.operand.clone()
        };
        let invalid = self.fresh_label();
        let join = self.fresh_label();
        writeln!(self.body, "  switch i32 {tag}, label %bb{invalid} [").unwrap();
        let mut branches = Vec::new();
        for arm in arms {
            let index = variant_index(decl, &arm.variant);
            let label = self.fresh_label();
            writeln!(self.body, "    i32 {index}, label %bb{label}").unwrap();
            branches.push((arm, &decl.variants[index], label));
        }
        writeln!(self.body, "  ]").unwrap();
        self.label(invalid);
        writeln!(self.body, "  unreachable").unwrap();
        let mut falls_through = false;
        for (arm, variant, label) in branches {
            self.label(label);
            self.scopes.push(BTreeMap::new());
            if let (Some([binding]), Some(payload)) = (arm.bindings.as_deref(), &variant.payload) {
                let ty = scalar_type(payload);
                let payload = self.instruction(
                    "i64",
                    format_args!("extractvalue {TAGGED_VALUE} {}, 1", value.operand),
                );
                let payload = self.unpack_scalar(payload, ty);
                self.bind_local(binding, payload, None, false);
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

    fn split_match(&mut self, args: &'a [Arg], arms: &'a [MatchArm]) -> bool {
        let source = self.expr(&args[0].value);
        let at = self.expr(&args[1].value);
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
        self.bind_local(left_name, left, None, false);
        self.bind_local(right_name, right, None, false);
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

    fn enum_decl(&self, name: &str) -> &'a EnumDecl {
        let functions = self.module.functions;
        functions.enums[functions.find_enum(self.function.span.file, name).unwrap()]
    }

    fn expr(&mut self, expr: &'a Expr) -> Value {
        match &expr.kind {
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
                Value {
                    ty: "ptr",
                    operand: format!("@ak.{id}"),
                }
            }
            ExprKind::Copy(place) if place.deref => {
                let (ty, address) = self.dereference(&place.name);
                self.load(ty, &address)
            }
            ExprKind::Copy(Place { name, .. }) | ExprKind::Move(name) => self.read_local(name),
            ExprKind::ViewPlace(_) => unreachable!("view places are lowered by their operation"),
            ExprKind::Borrow { name, .. } => Value {
                ty: "ptr",
                operand: self.binding(name).storage.address().to_owned(),
            },
            ExprKind::Call {
                name,
                actuals,
                args,
            } => self.call(name, actuals, args),
            ExprKind::Variant {
                ty,
                variant,
                payload,
            } => {
                let decl = self.enum_decl(ty);
                let index = variant_index(decl, variant);
                if enum_type(decl) != TAGGED_VALUE {
                    return Value::constant("i32", index as u64);
                }
                let payload = payload
                    .as_ref()
                    .map_or_else(|| Value::constant("i64", 0), |payload| self.expr(payload));
                let payload = self.pack_scalar(payload);
                self.instruction(
                    TAGGED_VALUE,
                    format_args!(
                        "insertvalue {TAGGED_VALUE} {{ i32 {index}, i64 0 }}, i64 {}, 1",
                        payload.operand
                    ),
                )
            }
            ExprKind::Integer { digits, ty } => Value {
                ty: scalar_type(ty),
                operand: digits.clone(),
            },
            ExprKind::Float { number, ty } => {
                Value::constant(scalar_type(ty), finite_float_bits(number, ty).unwrap())
            }
            ExprKind::StringLiteral(text) => self.module.intern_string(text),
            ExprKind::Bool(value) => Value::constant("i1", u64::from(*value)),
            ExprKind::Unit => Value::constant("i8", 0),
        }
    }

    fn compile_time_value(&self, expr: &Expr) -> u64 {
        match &expr.kind {
            ExprKind::Integer { digits, .. } => digits.parse().unwrap(),
            ExprKind::Float { number, ty } => finite_float_bits(number, ty).unwrap(),
            ExprKind::Bool(value) => u64::from(*value),
            ExprKind::Copy(place) => self.constants[place.name.as_str()],
            _ => unreachable!("checker validated the comptime argument"),
        }
    }

    fn call(&mut self, name: &str, actuals: &'a [Actual], args: &'a [Arg]) -> Value {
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
            let value = self.expr(&args[0].value);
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
            let left = self.expr(&args[0].value);
            let right = self.expr(&args[1].value);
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
        let types: Vec<_> = actuals
            .iter()
            .filter_map(|actual| match actual {
                Actual::Type(ty) => Some(resolve_type(&self.types, ty)),
                Actual::Lifetime(_) => None,
            })
            .collect();
        let result = function_type(
            self.module.functions,
            callee.span.file,
            &type_arguments(callee).zip(types.iter().copied()).collect(),
            &callee.result,
        );
        let mut constants = Vec::new();
        let mut runtime = Vec::new();
        // Lower each runtime argument before proceeding to the next.
        for arg in args {
            if arg.comptime {
                constants.push(self.compile_time_value(&arg.value));
            } else {
                let value = self.expr(&arg.value);
                runtime.push(format!("{} {}", value.ty, value.operand));
            }
        }
        if callee.body.is_none() {
            let abi_result = foreign_result(&callee.result);
            let call = format!(
                "call ccc {abi_result} @{}({})",
                callee.name,
                runtime.join(", ")
            );
            if abi_result == "void" {
                writeln!(self.body, "  {call}").unwrap();
                return Value::constant(result, 0);
            }
            return self.instruction(result, format_args!("{call}"));
        }
        let id = self.module.intern(Instance {
            function: index,
            types,
            constants,
        });
        self.instruction(
            result,
            format_args!("call {result} @ak.{id}({})", runtime.join(", ")),
        )
    }

    fn byte_view_call(&mut self, operation: ByteViewOp, args: &'a [Arg]) -> Value {
        if matches!(operation, ByteViewOp::Create) {
            self.module.uses_view_adapter = true;
            let buffer = self.expr(&args[0].value);
            return self.instruction(
                BYTE_VIEW,
                format_args!(
                    "call ccc {BYTE_VIEW} @{BYTE_VIEW_ADAPTER}(ptr {})",
                    buffer.operand
                ),
            );
        }
        let ExprKind::ViewPlace(name) = &args[0].value.kind else {
            unreachable!()
        };
        let view = self.read_local(name);
        let (data, length) = self.view_parts(&view);
        if matches!(operation, ByteViewOp::Len) {
            return length;
        }
        let index = self.expr(&args[1].value);
        let byte = args.get(2).map(|arg| self.expr(&arg.value));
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

        let (_, decl) = self.module.functions.byte_load();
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
        ))
    }
}

fn variant_index(decl: &EnumDecl, name: &str) -> usize {
    decl.variants
        .iter()
        .position(|variant| variant.name == name)
        .unwrap()
}
