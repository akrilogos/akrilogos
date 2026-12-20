//! Operations available only through declarations in the bundled standard library.
//! Raw addresses stay inside those modules. The language's owned handles and
//! borrows remain pointers at every public boundary.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub(super) enum Runtime {
    Stdin,
    Stdout,
    Stderr,
    Allocator,
    View,
    Move,
    Fill,
    Once,
    SliceCopy,
    Trap,
}

impl Runtime {
    pub(super) fn entry_stream(ty: &Type) -> Option<Self> {
        let Type::Own(name) = ty else { return None };
        if !name.args.is_empty() {
            return None;
        }
        match name.name.as_str() {
            "Stdin" => Some(Self::Stdin),
            "Stdout" => Some(Self::Stdout),
            "Stderr" => Some(Self::Stderr),
            _ => None,
        }
    }

    pub(super) fn symbol(self) -> &'static str {
        match self {
            Self::Stdin => "__akrt.stdin",
            Self::Stdout => "__akrt.stdout",
            Self::Stderr => "__akrt.stderr",
            Self::Allocator => "__akrt.allocator",
            Self::View => "__akrt.view",
            Self::Move => "llvm.memmove.p0.p0.i32",
            Self::Once => "__akrt.once",
            Self::Fill => "llvm.memset.p0.i32",
            Self::Trap => "llvm.trap",
            Self::SliceCopy => "llvm.memcpy.p0.p0.i64",
        }
    }
}

// The slot is exclusively borrowed for the lifetime of the view. Match the
// initialized prefix of the buffer layout in stdlib/sys/buffer.ak.
const VIEW: &str = "
define internal { ptr, i32 } @__akrt.view(ptr %slot) {
  %buffer = load ptr, ptr %slot
  %empty = icmp eq ptr %buffer, null
  br i1 %empty, label %none, label %some
none:
  ret { ptr, i32 } zeroinitializer
some:
  %length = getelementptr i8, ptr %buffer, i64 16
  %len = load i32, ptr %length
  %data = getelementptr i8, ptr %buffer, i64 24
  %v = insertvalue { ptr, i32 } poison, ptr %data, 0
  %view = insertvalue { ptr, i32 } %v, i32 %len, 1
  ret { ptr, i32 } %view
}
";

impl FunctionIr<'_, '_> {
    pub(super) fn builtin(&mut self, callee: &Function, args: &[Value]) -> Value {
        let arg = |i: usize| &args[i].operand;
        let unit = Value::constant("i8", 0);
        match callee.name.as_str() {
            "syscall6" => {
                let target = self.module.functions.target;
                if !target.linux() {
                    self.module.errors.push(Diagnostic::error(
                        callee.span,
                        "P001",
                        "Linux system-call operations are unavailable for this target",
                    ));
                    return Value::new("i64", "0".into());
                }
                // The kernel may read or modify any buffer passed by address.
                // Tie the result to the number on x86, to argument 0 on arm64.
                let asm = if target.arm64() {
                    r#""svc #0", "={x0},{x8},0,{x1},{x2},{x3},{x4},{x5},~{memory},~{cc}""#
                } else {
                    r#""syscall", "={rax},0,{rdi},{rsi},{rdx},{r10},{r8},{r9},~{rcx},~{r11},~{memory},~{cc}""#
                };
                let inputs = args
                    .iter()
                    .map(|a| format!("i64 {}", a.operand))
                    .collect::<Vec<_>>();
                self.instruction(
                    "i64",
                    format_args!("call i64 asm sideeffect {asm}({})", inputs.join(", ")),
                )
            }
            "linux_number" => args[usize::from(self.module.functions.target.arm64())].clone(),
            "raw_load8" | "raw_load16" | "raw_load32" | "raw_load64" => {
                let ty = self.local_type(&callee.result);
                let ptr = self.cast(args[0].clone(), "ptr", "inttoptr");
                self.instruction(&ty, format_args!("load {ty}, ptr {}, align 1", ptr.operand))
            }
            "raw_store8" | "raw_store16" | "raw_store32" | "raw_store64" => {
                let ptr = self.cast(args[0].clone(), "ptr", "inttoptr");
                writeln!(
                    self.body,
                    "  store {} {}, ptr {}, align 1",
                    args[1].ty,
                    arg(1),
                    ptr.operand
                )
                .unwrap();
                unit
            }
            "raw_stack" => {
                // One fixed-size slot per call site, even when the caller loops.
                let size: u32 = arg(0).parse().expect("literal stack allocation size");
                let ptr = self.fresh_value();
                writeln!(self.allocas, "  {ptr} = alloca [{size} x i8], align 16").unwrap();
                self.instruction("i64", format_args!("ptrtoint ptr {ptr} to i64"))
            }
            "raw_move" | "raw_fill" => {
                let dst = self.cast(args[0].clone(), "ptr", "inttoptr");
                if callee.name == "raw_move" {
                    self.module.runtime.insert(Runtime::Move);
                    let src = self.cast(args[1].clone(), "ptr", "inttoptr");
                    writeln!(
                        self.body,
                        "  call void @llvm.memmove.p0.p0.i32(ptr {}, ptr {}, i32 {}, i1 false)",
                        dst.operand,
                        src.operand,
                        arg(2)
                    )
                    .unwrap();
                } else {
                    self.module.runtime.insert(Runtime::Fill);
                    writeln!(
                        self.body,
                        "  call void @llvm.memset.p0.i32(ptr {}, i8 {}, i32 {}, i1 false)",
                        dst.operand,
                        arg(1),
                        arg(2)
                    )
                    .unwrap();
                }
                unit
            }
            "raw_timestamp" => {
                let seconds = self.cast(args[0].clone(), "double", "sitofp");
                let nanos = self.cast(args[1].clone(), "double", "uitofp");
                let fraction = self.instruction(
                    "double",
                    format_args!("fdiv double {}, 1.0e9", nanos.operand),
                );
                self.instruction(
                    "double",
                    format_args!("fadd double {}, {}", seconds.operand, fraction.operand),
                )
            }
            "raw_try_lock" => {
                let ptr = self.cast(args[0].clone(), "ptr", "inttoptr");
                let pair = self.fresh_value();
                writeln!(
                    self.body,
                    "  {pair} = cmpxchg ptr {}, i32 0, i32 1 acquire monotonic",
                    ptr.operand
                )
                .unwrap();
                self.instruction("i1", format_args!("extractvalue {{ i32, i1 }} {pair}, 1"))
            }
            "raw_exchange" => {
                let ptr = self.cast(args[0].clone(), "ptr", "inttoptr");
                self.instruction(
                    "i32",
                    format_args!("atomicrmw xchg ptr {}, i32 {} acq_rel", ptr.operand, arg(1)),
                )
            }
            "raw_stdin" | "raw_stdout" => {
                let stream = if callee.name == "raw_stdin" {
                    Runtime::Stdin
                } else {
                    Runtime::Stdout
                };
                self.module.runtime.insert(stream);
                Value::new("i64", format!("ptrtoint (ptr @{} to i64)", stream.symbol()))
            }
            "raw_once" => {
                self.module.runtime.insert(Runtime::Once);
                Value::new("i64", "ptrtoint (ptr @__akrt.once to i64)".into())
            }
            name if name.starts_with("raw_callback_") => {
                // A trusted declaration takes the address of a local function.
                // Intern it like an ordinary call so cached fragments retain it.
                let name = &name["raw_callback_".len()..];
                let function = self.module.functions.find(callee.span.file, name).unwrap();
                let id = self.module.intern(Instance {
                    function,
                    types: vec![],
                    constants: vec![],
                });
                Value::new("i64", format!("ptrtoint (ptr @ak.{id} to i64)"))
            }
            "raw_allocator" => {
                self.module.runtime.insert(Runtime::Allocator);
                // Keep the two callbacks reachable even in executable mode.
                for name in ["resize_mapping", "release_mapping"] {
                    let function = self.module.functions.find(callee.span.file, name).unwrap();
                    self.module.intern(Instance {
                        function,
                        types: vec![],
                        constants: vec![],
                    });
                }
                Value::new("ptr", "@__akrt.allocator".into())
            }
            "raw_resize" | "raw_free" => {
                let callback = self.cast(args[0].clone(), "ptr", "inttoptr");
                let ptr = self.cast(args[1].clone(), "ptr", "inttoptr");
                if args.len() == 2 {
                    writeln!(
                        self.body,
                        "  call void {}(ptr {})",
                        callback.operand, ptr.operand
                    )
                    .unwrap();
                    unit
                } else {
                    let result = self.instruction(
                        "ptr",
                        format_args!(
                            "call ptr {}(ptr {}, i64 {})",
                            callback.operand,
                            ptr.operand,
                            arg(2)
                        ),
                    );
                    self.cast(result, "i64", "ptrtoint")
                }
            }
            "raw_fill_view" | "raw_copy_view" => self.view_memory(callee, args),
            name if name.starts_with("raw_addr_") => self.cast(args[0].clone(), "i64", "ptrtoint"),
            name if name.starts_with("raw_own_") => self.cast(args[0].clone(), "ptr", "inttoptr"),
            name if name.starts_with("raw_drop_") => unit,
            name => unreachable!("unknown bundled builtin {name}"),
        }
    }

    fn view_memory(&mut self, callee: &Function, args: &[Value]) -> Value {
        let (data, length) = self.view_parts(&args[0]);
        if callee.name == "raw_fill_view" {
            self.module.runtime.insert(Runtime::Fill);
            writeln!(
                self.body,
                "  call void @llvm.memset.p0.i32(ptr {}, i8 {}, i32 {}, i1 false)",
                data.operand, args[1].operand, length.operand
            )
            .unwrap();
            return Value::constant("i8", 0);
        }
        self.module.runtime.insert(Runtime::Move);
        let (src, count) = self.view_parts(&args[1]);
        let valid = self.instruction(
            "i1",
            format_args!("icmp ule i32 {}, {}", count.operand, length.operand),
        );
        let size = self.instruction(
            "i32",
            format_args!("select i1 {}, i32 {}, i32 0", valid.operand, count.operand),
        );
        writeln!(
            self.body,
            "  call void @llvm.memmove.p0.p0.i32(ptr {}, ptr {}, i32 {}, i1 false)",
            data.operand, src.operand, size.operand
        )
        .unwrap();
        valid
    }
}

pub(super) fn emit_globals(module: &Module<'_>, ir: &mut String) {
    for &item in &module.runtime {
        let symbol = item.symbol();
        match item {
            Runtime::Stdin | Runtime::Stdout | Runtime::Stderr => {
                // See stdlib/sys/stream.ak. Stderr has no buffered data.
                let size = if item == Runtime::Stderr {
                    32
                } else {
                    32 + 8192
                };
                writeln!(
                    ir,
                    "@{symbol} = internal global [{size} x i8] zeroinitializer, align 16"
                )
                .unwrap();
            }
            Runtime::Once => {
                writeln!(
                    ir,
                    "@{symbol} = internal global [16 x i8] zeroinitializer, align 8"
                )
                .unwrap();
            }
            Runtime::Trap => {
                writeln!(ir, "declare void @{symbol}() cold noreturn nounwind").unwrap()
            }
            Runtime::View => ir.push_str(VIEW),
            Runtime::SliceCopy => {
                writeln!(ir, "declare void @{symbol}(ptr, ptr, i64, i1 immarg)").unwrap()
            }
            Runtime::Move => {
                writeln!(ir, "declare void @{symbol}(ptr, ptr, i32, i1 immarg)").unwrap()
            }
            Runtime::Fill => {
                writeln!(ir, "declare void @{symbol}(ptr, i8, i32, i1 immarg)").unwrap()
            }
            Runtime::Allocator => emit_allocator(module, ir),
        }
    }
}

fn emit_allocator(module: &Module<'_>, ir: &mut String) {
    let callback = |name| {
        module
            .instances
            .iter()
            .position(|i| {
                let f = module.functions.definitions[i.function];
                module.functions.is_standard(f.span.file) && f.name == name
            })
            .unwrap()
    };
    let resize = callback("resize_mapping");
    let release = callback("release_mapping");
    writeln!(ir, "@__akrt.allocator = internal constant {{ ptr, ptr }} {{ ptr @__akrt.resize, ptr @__akrt.release }}
define internal ptr @__akrt.resize(ptr %old, i64 %size) {{
  %address = ptrtoint ptr %old to i64
  %new = call i64 @ak.{resize}(i64 %address, i64 %size)
  %result = inttoptr i64 %new to ptr
  ret ptr %result
}}
define internal void @__akrt.release(ptr %old) {{
  %address = ptrtoint ptr %old to i64
  call i8 @ak.{release}(i64 %address)
  ret void
}}").unwrap();
}
