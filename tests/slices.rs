use std::{fs, path::PathBuf, process::Command};

use akrilogos::{check_source, compile_source, format_source, CompileMode};

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[path = "support/sanitizers.rs"]
mod sanitizers;

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ak-slices-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn run(&self, source: &str, expected: Option<i32>) {
        let root = self.0.join("main.ak");
        fs::write(&root, source).unwrap();
        let project = akrilogos::Project::load(&root).unwrap();
        let diagnostics = project.check();
        assert!(diagnostics.is_empty(), "{source}\n{:?}", diagnostics.items);
        if Command::new("clang").arg("--version").output().is_err() {
            return;
        }
        for flags in [&[][..], &["--release"][..]] {
            let program = self.0.join(format!("demo{}", std::env::consts::EXE_SUFFIX));
            let build = Command::new(env!("CARGO_BIN_EXE_ak"))
                .current_dir(&self.0)
                .arg("build")
                .args(flags)
                .args(["main.ak", "-o"])
                .arg(&program)
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "{source}\n{}",
                String::from_utf8_lossy(&build.stderr)
            );
            let output = Command::new(program).current_dir(&self.0).output().unwrap();
            if let Some(code) = expected {
                assert_eq!(
                    output.status.code(),
                    Some(code),
                    "{source}\n{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            } else {
                // A compile error or an ordinary nonzero result is not a trap.
                #[cfg(unix)]
                assert_eq!(output.status.code(), None, "{source}");
                #[cfg(not(unix))]
                assert!(!output.status.success(), "{source}");
            }
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        if expected == Some(0)
            && std::env::var("AK_TEST_SANITIZERS").as_deref() == Ok("address,undefined")
        {
            let ir = project.compile(CompileMode::Executable).unwrap();
            fs::write(self.0.join("main.ll"), ir).unwrap();
            sanitizers::run(&self.0, "address,undefined", &[]);
        }
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn reject(source: &str, rule: &str) {
    let diagnostics = check_source(source);
    assert!(
        diagnostics
            .items
            .iter()
            .any(|diagnostic| diagnostic.code == rule),
        "expected {rule} for {source}\n{:?}",
        diagnostics.items
    );
}

#[test]
fn mutable_views_update_the_original_storage_and_use_element_offsets() {
    TestDir::new("runtime").run(
        r#"
fn main() -> u32 {
    let input: u32[4] = [1, 2, 3, 4];
    var output: u32[5] = [0, 0, 0, 0, 0];
    region 'r {
        let read: &'r [u32] = slice_from_ref['r](input);
        let write: &mut [u32] = slice_from_mut['r](output);
        slice_fill(write, 17);
        if !slice_copy(write, read) { return 1; }
        if write[3] != 4 or write[4] != 17 { return 2; }
        var i = 0;
        var total = 0;
        while i < slice_len(read) {
            total = total + read[i];
            i = i + 1;
        }
        let middle = slice_subslice(move(write), 1, 3);
        match split_slice_at(move(middle), 1) {
            .Split(left, right) {
                left[0] = 9;
                right[0] = 10;
                return total + output[1] + output[2];
            }
            .OutOfBounds { return 3; }
        }
    }
}
"#,
        Some(29),
    );
}

#[test]
fn padded_structs_and_generic_functions_preserve_layout_and_permissions() {
    TestDir::new("types").run(
        r#"
struct Item { tag: u8, value: u32, weight: u64 }
fn copy[T: Copy](dst: &mut [T], src: &[T]) -> bool {
    return slice_copy(dst, src);
}
fn identity['r, T: Copy](items: &'r [T]) -> &'r [T] from(items) {
    return items;
}
fn tail[T: Copy](items: &mut [T]) -> &mut [T] from(items) {
    let n = slice_len(items);
    return move(items)[1..n];
}
fn main() -> u32 {
    let first = Item { tag: 1, value: 17, weight: 23 };
    let last = Item { tag: 2, value: 31, weight: 37 };
    let values: Item[2] = [first, last];
    var target: Item[3] = [first, first, first];
    region 'r {
        let source: &[Item] = identity(borrow['r](values));
        let destination = tail(borrow_mut['r](target));
        if !copy(move(destination), source) { return 1; }
        if target[2].tag != 2u8 or target[2].weight != 37u64 { return 2; }
        return target[1].value + target[2].value;
    }
}
"#,
        Some(48),
    );
}

#[test]
fn split_proofs_survive_nested_splits_and_function_parameters() {
    TestDir::new("partitions").run(
        r#"
fn update(items: &mut [u32], at: u32) -> bool {
    match split_slice_at(move(items), at) {
        .Split(left, rest) {
            match split_slice_at(move(rest), 2) {
                .Split(middle, right) {
                    middle[1] = 11;
                    if !slice_copy(left, middle) { return false; }
                    return slice_copy(right, left);
                }
                .OutOfBounds { return false; }
            }
        }
        .OutOfBounds { return false; }
    }
}
fn main() -> u32 {
    var data: u32[6] = [1, 2, 3, 4, 5, 6];
    if !update(borrow_mut(data), 2) { return 1; }
    if update(borrow_mut(data), 4294967295u32) { return 2; }
    return data[0] + data[1] + data[4] + data[5];
}
"#,
        Some(28),
    );
}

#[test]
fn shared_splits_and_iteration_handle_empty_ranges_and_loop_jumps() {
    TestDir::new("iteration").run(
        r#"
fn walk(items: &[u32]) -> u32 {
    var total = 0;
    match split_slice_at(items, 0) {
        .Split(empty, all) {
            for unused in empty { return 1; }
            for item in all[1..5] {
                if item == 3 { continue; }
                if item == 5 { break; }
                for other in items[0..2] {
                    total = total + item * other;
                }
            }
        }
        .OutOfBounds { return 2; }
    }
    return total + items[4];
}
fn main() -> u32 {
    let data: u32[5] = [1, 2, 3, 4, 5];
    return walk(borrow(data));
}
"#,
        Some(23),
    );
}

#[test]
fn u8_views_work_with_legacy_operations_and_generic_calls() {
    TestDir::new("bytes").run(
        r#"
fn keep(bytes: &mut [u8]) -> &mut [u8] from(bytes) { return move(bytes); }
fn first[T: Copy](view: &[T]) -> T { return view[0]; }
fn main() -> u32 {
    var data: u8[3] = [0, 0, 0];
    region 'r {
        let dst: &'r mut [u8] = keep(slice_from_mut['r](data));
        slice_fill(dst, 42);
        if !store_byte(dst, 1, 7) { return 1; }
        if first[u8](borrow(dst)) != 42u8 { return 2; }
        if dst[1] != 7u8 { return 3; }
        return view_len(dst);
    }
}
"#,
        Some(3),
    );
}

#[test]
fn short_copies_are_atomic_and_empty_operations_are_safe() {
    TestDir::new("empty").run(
        r#"
fn main() -> u32 {
    let data: u64[3] = [5, 6, 7];
    var out: u64[2] = [11, 12];
    region 'r {
        let src = borrow['r](data);
        let dst = borrow_mut['r](out);
        if slice_copy(dst, src) { return 1; }
        if dst[0] != 11u64 or dst[1] != 12u64 { return 2; }
        match split_slice_at(move(dst), 2) {
            .Split(full, empty) {
                slice_fill(empty, 99);
                if !slice_copy(empty, src[3..3]) { return 3; }
                if !slice_copy(full, empty) { return 4; }
                if full[1] != 12u64 { return 5; }
                return slice_len(empty);
            }
            .OutOfBounds { return 6; }
        }
    }
}
"#,
        Some(0),
    );
}

#[test]
fn invalid_indices_and_ranges_trap_for_named_and_temporary_views() {
    let dir = TestDir::new("bounds");
    for body in [
        "return view[1];",
        "view[1] = 9; return 0;",
        "return move(view)[0..1][1];",
        "return slice_len(slice_subslice(move(view), 1, 0));",
        "return slice_len(move(view)[0..4294967295u32]);",
        "let empty = move(view)[1..1]; return empty[0];",
    ] {
        let source = format!("fn main() -> u32 {{ var data: u32[1] = [7]; region 'r {{ let view = borrow_mut['r](data); {body} }} }}");
        dir.run(&source, None);
    }
}

#[test]
fn loans_survive_indexed_writes_calls_iteration_and_splits() {
    for body in [
        "let s = borrow['r](a); a[0] = 1; return s[0];",
        "let s = borrow_mut['r](a); a[0] = 1; s[0] = 2; return 0;",
        "let s = borrow_mut['r](a); s[0] = 2; a[1] = 1; return s[0];",
        "let s = borrow_mut['r](a); let t = borrow['r](a); return s[0] + t[0];",
        "let s = borrow_mut['r](a); let t = pass(move(s)); a[1] = 1; return t[0];",
        "let s = borrow_mut['r](a); let t = move(s)[0..1]; return s[0];",
        "let s = borrow_mut['r](a); let t = s[0..1]; return t[0];",
        "let s = borrow_mut['r](a); match split_slice_at(move(s), 1) { .Split(l, r) { l[0] = 1; a[1] = 1; return r[0]; } .OutOfBounds { return 1; } }",
        "let s = borrow_mut['r](a); match split_slice_at(move(s), 2) { .Split(l, r) {} .OutOfBounds {} } return slice_len(s);",
        "let s = borrow_mut['r](a); for x in s { s[0] = x; } return 0;",
        "let s = borrow_mut['r](a); for x in s { a[0] = x; } return 0;",
        "let s = borrow_mut['r](a); for x in s { return consume(move(s)); } return 0;",
        "let s = borrow_mut['r](a); if slice_copy(s, s) { return 1; } return 0;",
        "let s = borrow_mut['r](a); if slice_copy(s, move(s)) { return 1; } return 0;",
        "let s = borrow_mut['r](a); slice_fill(s, consume(move(s))); return 0;",
        "let s = borrow_mut['r](a); return s[consume(move(s))];",
        "let s = borrow_mut['r](a); s[consume(move(s))] = 0; return 0;",
        "let s = borrow_mut['r](a); return s[consume(borrow_mut(a))];",
        "let s = borrow_mut['r](a); let t = move(s)[consume(borrow_mut(a))..1]; return t[0];",
        "let s = borrow_mut['r](a); let t = move(s)[0..2]; let u = t; return 0;",
        "let s = borrow_mut['r](a); s[0] = 2; if slice_copy(s, s) { return 1; } return 0;",
        "let s = borrow_mut['r](a); let x = s[0]; a[1] = 1; return s[x];",
    ] {
        reject(&format!("
            fn consume(s: &mut [u32]) -> u32 {{ return 0; }}
            fn pass(s: &mut [u32]) -> &mut [u32] from(s) {{ return move(s); }}
            fn main() -> u32 {{
                var a: u32[2] = [0, 1];
                region 'r {{ {body} }}
            }}
        "), "B002");
    }
}

#[test]
fn rejects_shared_writes_escaped_loans_type_errors_and_malformed_splits() {
    for (source, code) in [
        ("fn f(x: &[u32]) -> unit { x[0] = 1; return unit; }", "B002"),
        ("fn f(x: &[u32]) -> unit { slice_fill(x, 1); return unit; }", "B002"),
        ("fn f(x: &mut [u32]) -> bool { return slice_copy(x, x); }", "B002"),
        ("fn f(x: &mut [u32]) -> bool { x[0] = 1; return slice_copy(x, x); }", "B002"),
        ("fn f(x: &[u32]) -> bool { return slice_copy(x, x); }", "B002"),
        ("fn f(x: &mut [u32], y: &[u64]) -> bool { return slice_copy(x, y); }", "T001"),
        ("fn f(x: &mut [u32]) -> unit { slice_fill(x, 1u8); return unit; }", "T001"),
        ("fn f(x: &mut [u32]) -> u32 { return x[0u64]; }", "T001"),
        ("fn f(x: &mut [u32]) -> u32 { return slice_len(42); }", "T001"),
        ("fn f(x: &[u32]) -> u32 { return slice_len(x[1u64..2]); }", "T001"),
        ("fn f(x: &[u32]) -> u32 { return slice_len(x[0..1u64]); }", "T001"),
        ("fn f(x: &[u32]) -> u32 { return slice_len(x, x); }", "T001"),
        ("fn f(x: u32) -> unit { for y in x {} return unit; }", "T001"),
        ("fn f(x: &mut [u32]) -> unit { match split_slice_at(x, 1) { .Split(a,b) {} .OutOfBounds {} } return unit; }", "B002"),
        ("fn f(x: &[u32]) -> unit { match split_slice_at(x, 1) { .Split(a,b) {} } return unit; }", "T004"),
        ("fn f(x: &[u32]) -> unit { match split_slice_at(x, 1) { .Split(a,a) {} .OutOfBounds {} } return unit; }", "T004"),
        ("fn f(x: &[u32]) -> unit { split_slice_at(x, 1); return unit; }", "T004"),
        ("fn f(x: &[u32]) -> &[u32] { return x; }", "B001"),
        ("fn f(x: &[u32]) -> &[u32] from(x) { let a: u32[1] = [1]; region 'r { return borrow['r](a); } }", "B001"),
        ("fn f['r](x: &'r [u32], y: &'r [u32]) -> &'r [u32] from(x) { return y; }", "B001"),
        ("fn f['r](x: &'r [u32]) -> &'r [u32] from(x) { let a: u32[1] = [1]; return slice_from_ref['r](a); }", "B001"),
        ("fn f() -> u32 { let a: u32[1] = [1]; region 'r { let s = slice_from_mut['r](a); return s[0]; } }", "B002"),
        ("fn f() -> u32 { let a: u32[1] = [1]; let s = slice_from_ref['absent](a); return s[0]; }", "B001"),
        ("fn f() -> u32 { let a: u32[1] = [1]; region 'r { let v = borrow['r](a); let saved = [v]; return 0; } }", "B001"),
        ("fn id(x: &[u32]) -> &[u32] from(x) { return x; } fn f() -> u32 { let a: u32[1] = [1]; let v = id(borrow(a)); return v[0]; }", "B001"),
        ("extern \"c\" fn f(x: &mut [u32]) -> unit effects(foreign);", "C002"),
    ] {
        reject(source, code);
    }
}

#[test]
fn formatting_and_lowering_keep_slice_contracts() {
    let src = "fn f['r](xs:&'r[u32],ys:&mut[u32])->bool{for x in xs[0..1]{ys[0]=x;}return slice_copy(ys,xs);}";
    let formatted = format_source(src).unwrap();
    assert!(
        formatted.contains("xs: &'r [u32], ys: &mut [u32]"),
        "{formatted}"
    );
    assert!(formatted.contains("for x in xs[0..1]"), "{formatted}");
    assert_eq!(formatted, format_source(&formatted).unwrap());

    let ir = compile_source(
        r#"
        pub fn copy(xs: &[u64], ys: &mut [u64]) -> bool { return slice_copy(ys, xs); }
        pub fn fill(xs: &mut [u8], byte: u8) -> unit { slice_fill(xs, byte); return unit; }
        pub fn at(xs: &[u64], i: u32) -> u64 { return xs[i]; }
    "#,
        CompileMode::Module,
    )
    .unwrap();
    assert!(ir.contains("{ ptr, i32 }"), "{ir}");
    assert!(ir.contains("call void @llvm.memcpy.p0.p0.i64"), "{ir}");
    assert!(ir.contains("call void @llvm.memset.p0.i32"), "{ir}");
    assert!(ir.contains("getelementptr inbounds i64"), "{ir}");
    assert!(
        ir.contains("icmp ult i32") && ir.contains("call void @llvm.trap()"),
        "{ir}"
    );
    assert!(!ir.contains("@malloc"), "{ir}");
}

#[test]
fn fixed_ranges_allow_disjoint_access_and_reject_unknown_or_overlapping_aliases() {
    TestDir::new("ranges").run(
        r#"
fn main() -> u32 {
    var data: u32[5] = [1, 2, 3, 4, 5];
    region 'r {
        let left = slice_from_mut['r](data, 0, 2);
        let right = slice_from_ref['r](data, 1 + 1, 4);
        data[4] = 10;
        if !slice_copy(left, right) { return 1; }
        return left[0] + left[1] + data[4];
    }
}
"#,
        Some(17),
    );

    for (body, code) in [
        (
            "let y = slice_from_mut['r](a, 1, 3); return x[0] + y[0];",
            "B002",
        ),
        (
            "let y = slice_from_ref['r](a, 1, 3); return x[0] + y[0];",
            "B002",
        ),
        (
            "let y = slice_from_mut['r](a, i, 4); return x[0] + y[0];",
            "B002",
        ),
        ("a[1] = 5; return x[0];", "B002"),
        ("return a[0] + x[0];", "B002"),
        ("let y = slice_from_ref['r](a, 3, 1); return 0;", "T001"),
        ("let y = slice_from_ref['r](a, 0, 5); return 0;", "T001"),
    ] {
        reject(
            &format!(
                "fn f(i: u32) -> u32 {{
            var a: u32[4] = [1, 2, 3, 4];
            region 'r {{ let x = slice_from_mut['r](a, 0, 2); {body} }}
        }}"
            ),
            code,
        );
    }
}

#[test]
fn reborrowing_preserves_parent_and_owner_loans() {
    for bad in [
        "a[0] = 1;",
        "s[0] = 2;",
        "slice_fill(s, 1);",
        "let moved = move(s);",
    ] {
        reject(
            &format!(
                "fn f() -> u32 {{
            var a: u32[2] = [1, 2];
            region 'r {{
                let s = borrow_mut['r](a);
                region 'short {{
                    let child = borrow['short](s);
                    {bad}
                    return child[0];
                }}
            }}
        }}"
            ),
            "B002",
        );
    }
}

#[test]
fn temporary_views_work_with_bulk_operations_and_zero_length_arrays() {
    TestDir::new("temporary").run(
        r#"
fn main() -> u32 {
    var empty: u32[0] = [];
    let source: u32[0] = [];
    slice_fill(borrow_mut(empty), 51);
    if !slice_copy(borrow_mut(empty), borrow(source)) { return 1; }
    for v in borrow(empty) { return 2; }
    let xs: u32[2] = [11, 12];
    var ys: u32[2] = [0, 0];
    if !slice_copy(borrow_mut(ys), borrow(xs)) { return 3; }
    return ys[0] + ys[1] + slice_len(borrow(ys));
}
"#,
        Some(25),
    );
    for body in [
        "slice_fill(s, consume(borrow_mut(s)));",
        "let v = s[consume(borrow_mut(s))];",
        "s[consume(borrow_mut(s))] = 1;",
        "let ok = slice_copy(borrow_mut(s), borrow(s));",
        "let ok = slice_copy(s, borrow(s));",
    ] {
        reject(
            &format!(
                "fn consume(x: &mut [u32]) -> u32 {{ return 0; }}
            fn f(s: &mut [u32]) -> unit {{ {body} return unit; }}"
            ),
            "B002",
        );
    }
}

#[test]
fn arrays_enums_and_borrowed_elements_share_the_same_indexing_rules() {
    TestDir::new("elements").run(
        r#"
enum Count { Some(u32), Empty }
fn set['a](x: &'a mut u32) -> unit { *x = 21; return unit; }
fn main() -> u32 {
    var rows: u32[2][2] = [[3, 4], [7, 9]];
    var counts: Count[2] = [Count::Empty, Count::Some(6)];
    region 'r {
        let grid = borrow_mut['r](rows);
        set(borrow_mut(grid[0][1]));
        let values = borrow_mut['r](counts);
        values[0] = Count::Some(grid[0][1]);
        var total = 0;
        for count in values {
            match count {
                .Some(n) { total = total + n; }
                .Empty { return 1; }
            }
        }
        match values[0] {
            .Some(n) { return total + n; }
            .Empty { return 2; }
        }
    }
}
"#,
        Some(48),
    );
}

#[test]
fn iteration_retains_the_cursor_and_backing_storage_across_suspension() {
    TestDir::new("suspend").run(
        r#"
coroutine fn read() -> u32 yields u32 {
    let data: u32[2] = [17, 25];
    var total = 0;
    region 'r {
        let view = borrow['r](data);
        for item in view {
            yield item;
            total = total + item;
        }
    }
    return total;
}
fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    let task = start_task(allocator, read(), return 99);
    match resume(task) {
        .Yielded(n) { if n != 17 { return 1; } }
        .Complete(_) { return 2; }
        .Terminated { return 3; }
    }
    match resume(task) {
        .Yielded(n) { if n != 25 { return 4; } }
        .Complete(_) { return 5; }
        .Terminated { return 6; }
    }
    match resume(task) {
        .Yielded(_) { return 7; }
        .Complete(value) { return value; }
        .Terminated { return 8; }
    }
}
"#,
        Some(42),
    );
}

#[test]
fn slice_example_is_runnable_and_formatted() {
    let source = include_str!("../examples/slices.ak");
    assert_eq!(source, format_source(source).unwrap());
    TestDir::new("example").run(source, Some(0));
}

#[test]
fn suspended_indexed_writes_preserve_the_rhs_and_nested_address() {
    TestDir::new("suspended-write").run(
        r#"
coroutine fn write() -> u32 yields u32 resumes u32 {
    var data: u32[2][2] = [[5, 8], [7, 9]];
    region 'r {
        let grid = borrow_mut['r](data);
        grid[1][yield -> { 19 }] = grid[0][0] + grid[0][1];
        grid[yield -> { grid[1][0] }][1] = grid[1][0] + grid[1][1];
        return grid[0][1] + grid[1][0];
    }
}
fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    let task = start_task(allocator, write(), return 99);
    match resume(task, 0) {
        .Yielded(n) { if n != 19 { return 1; } }
        .Complete(_) { return 2; }
        .Terminated { return 3; }
    }
    match resume(task, 0) {
        .Yielded(n) { if n != 13 { return 4; } }
        .Complete(_) { return 5; }
        .Terminated { return 6; }
    }
    match resume(task, 0) {
        .Yielded(_) { return 7; }
        .Complete(value) { return value; }
        .Terminated { return 8; }
    }
}
"#,
        Some(35),
    );
}

#[test]
fn std_slice_handles_partial_chunks_empty_views_and_maximum_lengths() {
    TestDir::new("stdlib").run(
        r#"
use std::slice::slice_is_empty;
use std::slice::slice_chunk_count;
use std::slice::slice_u32;
use std::slice::slice_u32_chunks;
use std::slice::slice_u32_len;
use std::slice::slice_u32_split_at;
fn main() -> u32 {
    let values: u16[5] = [2, 4, 6, 8, 10];
    region 'r {
        let items = borrow['r](values);
        if slice_is_empty(items) or !slice_is_empty(items[5..5]) { return 1; }
        if slice_chunk_count(items, 2) != 3 or slice_chunk_count(items[0..4], 2) != 2 { return 2; }
        if slice_chunk_count(items[0..0], 4) != 0 or slice_chunk_count(items, 0) != 0 { return 3; }
    }
    let s = slice_u32(1, 0, 4294967295);
    if slice_u32_chunks(s, 2) != 2147483648 { return 4; }
    if slice_u32_len(slice_u32_split_at(s, 8)) != 8 { return 5; }
    return 0;
}
"#,
        Some(0),
    );
}

#[test]
fn generic_slice_functions_interoperate_with_byte_buffer_views_across_modules() {
    let dir = TestDir::new("modules");
    fs::write(
        dir.0.join("views.ak"),
        r#"
pub fn tail[T](xs: &mut [T], start: u32) -> &mut [T] from(xs) {
    let end = slice_len(xs);
    return move(xs)[start..end];
}
pub fn duplicate[T: Copy](xs: &mut [T]) -> bool {
    match split_slice_at(move(xs), 2) {
        .Split(left, right) { return slice_copy(right, left); }
        .OutOfBounds { return false; }
    }
}
"#,
    )
    .unwrap();
    dir.run(
        r#"
mod views;
use crate::views::tail;
use crate::views::duplicate;
use std::bytes::system_allocator;
use std::bytes::release_allocator;
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::bytes::resize_bytes;
fn main() -> u32 effects(allocate, foreign, release) {
    let allocator = system_allocator();
    var buffer = empty_byte_buffer();
    var result = 1;
    match resize_bytes(borrow_mut(buffer), borrow(allocator), 5, 0u8) {
        .Complete {
            region 'r {
                let view = tail(view_bytes_mut['r](borrow_mut['r](buffer)), 1);
                view[0] = 29;
                if store_byte(view, 1, 7u8) and duplicate(borrow_mut(view)) {
                    if view[2] == 29u8 and view[3] == 7u8 { result = 0; }
                }
            }
        }
        .AllocationFailed {}
        .OutOfBounds {}
        .LimitExceeded {}
    }
    release_byte_buffer(move(buffer));
    release_allocator(move(allocator));
    return result;
}
"#,
        Some(0),
    );
}

#[test]
fn elided_byte_slice_callback_uses_the_c_pointer_and_length_adapter() {
    let ir = compile_source(
        r#"
        fn process(data: &mut [u8], count: u32, context: u64) -> u32 {
            slice_fill(data, 27);
            return slice_len(data);
        }
        pub fn get() -> CBufferCallback { return &process; }
    "#,
        CompileMode::Module,
    )
    .unwrap();
    assert!(
        ir.contains(".callback(ptr %data, i32 %len, i32 %argument, i64 %context)"),
        "{ir}"
    );
}

#[test]
fn repeated_shared_splits_can_advance_a_loop_cursor() {
    TestDir::new("cursor").run(
        r#"
fn sum(items: &[u32]) -> u32 {
    var rest = items;
    var total = 0;
    while slice_len(rest) > 0 {
        match split_slice_at(rest, 1) {
            .Split(left, right) {
                total = total + left[0];
                rest = right;
            }
            .OutOfBounds { break; }
        }
    }
    return total;
}
fn main() -> u32 {
    let data: u32[4] = [2, 3, 5, 7];
    return sum(borrow(data));
}
"#,
        Some(17),
    );
}

#[test]
fn disjoint_constant_positions_inside_a_slice_can_be_reborrowed_together() {
    TestDir::new("projected").run(
        r#"
fn update['a, 'b](x: &'a mut u32, y: &'b mut u32) -> unit {
    *x = 6;
    *y = 9;
    return unit;
}
fn main() -> u32 {
    var data: u32[2][3] = [[2, 3], [1, 4], [5, 6]];
    region 'r {
        let rows = slice_from_mut['r](data, 1, 3);
        update(borrow_mut(rows[0][1]), borrow_mut(rows[1][1]));
        if !slice_copy(borrow_mut(rows[0]), borrow(rows[1])) { return 1; }
        return data[1][0] + data[1][1] + data[2][1];
    }
}
"#,
        Some(23),
    );
    for index in ["0", "i"] {
        reject(
            &format!(
                "fn bad(rows: &mut [u32[2]], i: u32) -> bool {{
            return slice_copy(borrow_mut(rows[0]), borrow(rows[{index}]));
        }}"
            ),
            "B002",
        );
    }
}

#[test]
fn noncopy_elements_remain_owned_by_their_storage() {
    for (source, expected) in [
        (
            "fn take[T](s: &mut [T]) -> T { return move(s[0]); }",
            "O001",
        ),
        ("fn read[T](s: &[T]) -> T { return s[0]; }", "O001"),
        (
            "fn fill[T](s: &mut [T], x: T) -> unit { slice_fill(s, move(x)); return unit; }",
            "T001",
        ),
        (
            "fn copy[T](s: &mut [T], y: &[T]) -> bool { return slice_copy(s,y); }",
            "T001",
        ),
        (
            "fn iter[T](s: &[T]) -> unit { for item in s {} return unit; }",
            "T001",
        ),
    ] {
        reject(source, expected);
    }
}

#[test]
fn iteration_and_typed_fills_use_register_cursors_without_per_item_checks() {
    let ir = compile_source(
        r#"
        pub fn contains(xs: &[u32], needle: u32) -> bool {
            for x in xs {
                if x == needle { return true; }
            }
            return false;
        }
        pub fn fill(xs: &mut [u64], value: u64) -> unit {
            slice_fill(xs, value);
            return unit;
        }
    "#,
        CompileMode::Module,
    )
    .unwrap();
    assert_eq!(ir.matches("phi i32").count(), 2, "{ir}");
    assert_eq!(ir.matches("icmp ult i32").count(), 2, "{ir}");
    assert!(
        !ir.contains("alloca ") && !ir.contains("call void @llvm.trap"),
        "{ir}"
    );
}

#[test]
fn ranges_reborrow_a_slice_relative_to_its_own_start() {
    TestDir::new("subranges").run(
        r#"
fn update[T: Copy](xs: &mut [T]) -> bool {
    region 's {
        let dst = slice_from_mut['s](xs, 0, 2);
        let src = slice_from_ref['s](xs, 2, 4);
        if !slice_copy(dst, src) { return false; }
        let all = slice_from_ref['s](xs);
        return slice_len(all) == 4;
    }
}
fn main() -> u32 {
    var data: u32[6] = [1, 2, 3, 4, 5, 6];
    region 'r {
        let middle = slice_from_mut['r](data, 1, 5);
        if !update(borrow_mut(middle)) { return 1; }
        middle[3] = 8;
    }
    return data[0] + data[1] + data[2] + data[3] + data[4] + data[5];
}
"#,
        Some(28),
    );
    for body in [
        "let b = slice_from_ref['s](xs, 1, 3); return a[1] + b[0];",
        "let b = slice_from_mut['s](xs, i, 4); return a[0] + b[0];",
        "let b = slice_from_ref['s](xs); return a[0] + b[0];",
        "xs[0] = 1; return a[0];",
        "let b = slice_from_mut['s](xs, consume(move(xs)), 4); return b[0];",
    ] {
        reject(
            &format!(
                "fn consume(xs: &mut [u32]) -> u32 {{ return 0; }}
            fn f(xs: &mut [u32], i: u32) -> u32 {{
                region 's {{ let a = slice_from_mut['s](xs, 0, 2); {body} }}
            }}"
            ),
            "B002",
        );
    }
}

#[test]
fn contextual_for_and_in_still_work_as_identifiers() {
    TestDir::new("identifiers").run(
        r#"
fn for(i: u32) -> unit { return unit; }
fn main() -> u32 { let in = 2; for(in); return in; }
"#,
        Some(2),
    );
}

#[test]
fn borrowed_iteration_writes_in_place_across_nested_array_rows() {
    let source = r#"
fn add(items: &mut [u32]) -> unit {
    for borrow_mut item in items {
        if *item == 2 { continue; }
        *item = *item + 10;
    }
    return unit;
}
fn main() -> u32 {
    var rows: u32[2][2] = [[1, 2], [3, 4]];
    for borrow_mut row in borrow_mut(rows) {
        add(borrow_mut(row));
        row[1] = row[1] + 1;
    }
    var total = 0;
    for borrow row in borrow(rows) {
        for borrow item in row {
            total = total + *item;
        }
    }
    return total;
}
"#;
    let formatted = format_source(source).unwrap();
    assert_eq!(formatted, format_source(&formatted).unwrap());
    TestDir::new("borrow-iter").run(&formatted, Some(42));
}

#[test]
fn borrowed_iteration_keeps_noncopy_elements_in_their_owner() {
    let source = r#"
use std::bytes::empty_byte_buffer;
use std::bytes::release_byte_buffer;
use std::bytes::byte_len;
use std::bytes::clear_bytes;
fn inspect(slots: &mut [own ByteBuffer]) -> u32 effects(foreign) {
    var count = 0;
    for borrow_mut item in slots {
        clear_bytes(move(item));
    }
    for borrow item in slots {
        count = count + byte_len(item) + 1;
    }
    return count;
}
fn main() -> u32 effects(foreign, release) {
    var data: own ByteBuffer[2] = [empty_byte_buffer(), empty_byte_buffer()];
    let count = inspect(borrow_mut(data));
    release_byte_buffer(move(data[0]));
    release_byte_buffer(move(data[1]));
    return count;
}
"#;
    let formatted = format_source(source).unwrap();
    assert_eq!(formatted, format_source(&formatted).unwrap());
    TestDir::new("borrow-owned").run(&formatted, Some(2));
}

#[test]
fn borrowed_iteration_guards_the_source_and_bounds_each_item_lifetime() {
    for (source, code) in [
        ("fn f(s: &[u32]) -> unit { for borrow_mut v in s {} return unit; }", "B002"),
        ("fn f(s: &mut [u32]) -> unit { for borrow_mut v in s { *v = s[0]; } return unit; }", "B002"),
        ("fn f(s: &mut [u32]) -> unit { for borrow v in s { s[0] = *v; } return unit; }", "B002"),
        ("fn f(s: &mut [u32]) -> unit { for borrow_mut v in s { let t = move(v); *v = 2; } return unit; }", "B002"),
        ("fn f(s: &mut [u32]) -> unit { for borrow v in s { *v = 2; } return unit; }", "T001"),
        ("fn f(s: &[u32], alternative: &u32) -> &u32 from(alternative) { for borrow v in s { return v; } return alternative; }", "B001"),
        ("fn f(s: &[u32], other: &u32) -> unit { var x = other; for borrow v in s { x = v; } return unit; }", "B001"),
        ("fn f() -> unit { var a: u32[1] = [1]; for borrow_mut v in borrow_mut(a) { a[0] = 2; } return unit; }", "B002"),
    ] {
        reject(source, code);
    }
}

#[test]
fn runtime_partitions_preserve_padded_values_and_guard_elements() {
    TestDir::new("guards").run(r#"
struct Cell { tag: u8, number: u64, ok: bool }
fn exercise(data: &mut [Cell], at: u32) -> bool {
    let size = slice_len(data);
    match split_slice_at(move(data), at) {
        .Split(left, right) {
            slice_fill(left, Cell { tag: 1, number: 12345678910, ok: false });
            slice_fill(right, Cell { tag: 2, number: 42, ok: true });
            let copied = slice_copy(right, left);
            if copied != (at <= size - at) { return false; }
            var index = 0;
            for borrow item in right {
                let value = *item;
                if copied and index < at {
                    if value.tag != 1 or value.number != 12345678910u64 or value.ok { return false; }
                } else {
                    if value.tag != 2 or value.number != 42 or !value.ok { return false; }
                }
                index = index + 1;
            }
            return index == size - at;
        }
        .OutOfBounds { return at > size; }
    }
}
fn main() -> u32 {
    let guard = Cell { tag: 33, number: 17, ok: true };
    var cells: Cell[10] = [guard, guard, guard, guard, guard, guard, guard, guard, guard, guard];
    var size = 0;
    while size <= 8 {
        var at = 0;
        while at <= size + 1 {
            slice_fill(borrow_mut(cells), guard);
            region 'r {
                let view = slice_from_mut['r](cells, 1, size + 1);
                if !exercise(move(view), at) { return 1; }
            }
            if cells[0].tag != 33 or cells[size + 1].number != 17 { return 2; }
            at = at + 1;
        }
        size = size + 1;
    }
    return 0;
}
"#, Some(0));
}

#[test]
fn temporary_split_loans_end_at_the_arm_boundary() {
    TestDir::new("temporary-split").run(
        r#"
fn forward['r](x: &'r mut [u32]) -> &'r mut [u32] from(x) {
    return move(x);
}
fn main() -> u32 {
    var data: u32[4] = [0, 0, 3, 4];
    match split_slice_at(borrow_mut(data), 2) {
        .Split(a, b) {
            let left = forward(move(a));
            if !slice_copy(left, b) { return 1; }
        }
        .OutOfBounds { return 2; }
    }
    data[3] = 5;
    match split_slice_at(borrow(data), 1) {
        .Split(a, rest) {
            match split_slice_at(rest, 1) {
                .Split(b, tail) { return a[0] + b[0] + tail[1]; }
                .OutOfBounds { return 3; }
            }
        }
        .OutOfBounds { return 4; }
    }
}
"#,
        Some(12),
    );
    reject(
        "fn f(a: &mut [u32]) -> &mut [u32] from(a) {
        match split_slice_at(borrow_mut(a), 1) {
            .Split(x, y) { return move(x); }
            .OutOfBounds { return move(a); }
        }
    }",
        "B001",
    );
    reject(
        "fn f(a: &mut [u32]) -> u32 {
        match split_slice_at(borrow_mut(a), 1) {
            .Split(x, y) { a[0] = 3; return x[0]; }
            .OutOfBounds { return 0; }
        }
    }",
        "B002",
    );
}
