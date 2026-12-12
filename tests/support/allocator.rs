//! Substitute the allocator's two ABI callbacks in a test module so the
//! linker can inject allocation failures without affecting the compiler.
//! Name the wrapper directly to avoid LLVM folding realloc(null, n) to malloc.
use std::{fs, path::Path};

pub fn use_wrapped_allocator(path: &Path) {
    let ir = fs::read_to_string(path).unwrap();
    let callbacks = "ptr @__akrt.resize, ptr @__akrt.release";
    assert_eq!(ir.matches(callbacks).count(), 1);
    let mut ir = ir.replace(callbacks, "ptr @__wrap_realloc, ptr @free");
    ir.push_str("\ndeclare ptr @__wrap_realloc(ptr, i64)\ndeclare void @free(ptr)\n");
    fs::write(path, ir).unwrap();
}
