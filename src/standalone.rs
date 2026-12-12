//! Entry points for binaries which require no external runtime.
//! Keep these out of --emit-llvm modules, which can be linked into a host.
use akrilogos::Target;

pub fn add_runtime(ir: &mut String, target: Target) {
    // The initial stack belongs to the kernel. Enter main with the normal
    // ABI alignment and terminate the process with its returned status.
    let entry = if target.windows() {
        // LLVM otherwise inserts a MinGW __main call in a function named main.
        *ir = ir.replacen(
            "define i32 @main()",
            "define internal i32 @__akrt.entry()",
            1,
        );
        r#"
declare void @ExitProcess(i32) noreturn
define void @mainCRTStartup() noreturn {
  %code = call i32 @__akrt.entry()
  call void @ExitProcess(i32 %code)
  unreachable
}
"#
    } else if target.arm64() {
        r#"
module asm ".text"
module asm ".global _start"
module asm "_start:"
module asm "  mov x29, xzr"
module asm "  bl main"
module asm "  mov x8, #94"
module asm "  svc #0"
module asm "  brk #0"
"#
    } else {
        r#"
module asm ".text"
module asm ".global _start"
module asm "_start:"
module asm "  xor %ebp, %ebp"
module asm "  andq $-16, %rsp"
module asm "  call main"
module asm "  movl %eax, %edi"
module asm "  movl $231, %eax"
module asm "  syscall"
module asm "  ud2"
"#
    };
    ir.push_str(entry);
    // LLVM can introduce these symbols even without an explicit library
    // call. Suppress loop-to-libcall transforms inside their own definitions.
    ir.push_str(include_str!("memory.ll"));
}
