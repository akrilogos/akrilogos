use akrilogos::{check_source, compile_source, format_source, CompileMode, Project};
use std::{fs, path::PathBuf, process::Command};

fn rejected(source: &str, rule: &str, message: &str) {
    let errors = check_source(source);
    assert!(
        errors
            .items
            .iter()
            .any(|d| d.code == rule && d.message.contains(message)),
        "expected {rule} containing {message:?}\n{source}\n{errors:?}"
    );
    assert!(compile_source(source, CompileMode::Module).is_err());
}

fn executable(source: &str) -> String {
    compile_source(source, CompileMode::Executable).unwrap_or_else(|d| panic!("{source}\n{d:?}"))
}

fn direct(ir: &str) {
    assert!(
        !ir.contains("vtable") && !ir.contains("@trait.") && !ir.contains("@impl."),
        "{ir}"
    );
    for call in ir
        .lines()
        .filter_map(|l| l.split_once("call ").map(|(_, call)| call))
    {
        assert!(
            call.contains("@ak.") || call.contains("@llvm."),
            "expected direct call: {call}"
        );
    }
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ak-generics-{name}-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        Self(root)
    }

    fn write(&self, path: &str, contents: &str) {
        fs::write(self.0.join(path), contents).unwrap();
    }

    fn run(&self, result: i32) {
        self.run_and_inspect(result, direct)
    }

    fn run_and_inspect(&self, result: i32, inspect: impl FnOnce(&str)) {
        let ak = |args: &[&str]| {
            let output = Command::new(env!("CARGO_BIN_EXE_ak"))
                .args(args)
                .current_dir(&self.0)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{args:?}\n{}",
                String::from_utf8_lossy(&output.stderr)
            );
        };
        ak(&["check", "main.ak"]);
        ak(&["build", "--emit-llvm", "main.ak", "-o", "main.ll"]);
        let ir = fs::read_to_string(self.0.join("main.ll")).unwrap();
        inspect(&ir);
        if Command::new("clang").arg("--version").output().is_err() {
            return;
        }
        let exe = format!("program{}", std::env::consts::EXE_SUFFIX);
        for profile in [&[][..], &["--release"][..]] {
            let mut args = vec!["build", "main.ak", "-o", exe.as_str()];
            args.extend_from_slice(profile);
            ak(&args);
            let output = Command::new(self.0.join(&exe)).output().unwrap();
            assert_eq!(output.status.code(), Some(result), "{profile:?}\n{ir}");
        }
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn example_compiles_links_and_runs_with_specialized_and_borrowed_methods() {
    let dir = Dir::new("example");
    for (path, source) in [
        ("main.ak", include_str!("../examples/generics/main.ak")),
        ("api.ak", include_str!("../examples/generics/api.ak")),
    ] {
        assert_eq!(format_source(source).unwrap(), source);
        dir.write(path, source);
    }
    dir.run(42);
}

#[test]
fn same_spelling_in_separate_modules_does_not_merge_types_or_impls() {
    let dir = Dir::new("nominal");
    dir.write(
        "main.ak",
        r#"
        mod api; mod a; mod b;
        use a::first; use b::second; use api::dispatch;
        fn main() -> u32 { return dispatch(first()) + dispatch(second()); }
    "#,
    );
    dir.write(
        "api.ak",
        r#"
        pub trait Get { fn get(value: Self) -> u32; }
        pub fn dispatch[T: Get](value: T) -> u32 { return Get::get(move(value)); }
    "#,
    );
    for (file, name, result) in [("a.ak", "first", 11), ("b.ak", "second", 31)] {
        dir.write(
            file,
            &format!(
                r#"
            use crate::api::Get;
            struct Item {{ value: u32 }}
            pub fn {name}() -> Item {{ return Item {{ value: 1 }}; }}
            impl Get for Item {{ fn get(value: Self) -> u32 {{ return value.value * {result}; }} }}
        "#
            ),
        );
    }
    dir.run(42);
    let project = Project::load(&dir.0.join("main.ak")).unwrap();
    let ir = project.compile(CompileMode::Executable).unwrap();
    for id in [0, 1] {
        assert_eq!(
            ir.matches(&format!("(%ak.struct.{id} %arg0) {{")).count(),
            2,
            "{ir}"
        );
    }
}

#[test]
fn bounds_are_checked_when_an_impl_or_generic_is_never_called() {
    for (source, rule, text) in [
        ("trait X { fn f(x: Self) -> u32; } impl X for u32 {}", "T001","missing method"),
        ("trait X {} impl X for bool { fn extra() -> u32 { return 1; } }", "T001","has no method"),
        ("trait X { fn f() -> u32; fn f() -> bool; }", "N001", "duplicate"),
        ("trait X {} impl X for u32 {} impl X for u32 {}", "T001", "overlapping"),
        ("trait X {} impl X for Unknown {}", "T001","invalid implementation target"),
        ("impl X for u8 {}", "N001", "unknown trait"),
        ("trait X {} impl[T: Copy] X for u8 {}", "T001", "determined by the target"),
        ("trait X {} impl[T] X for T {} impl X for u64 {}", "T001", "overlapping"),
        ("trait Copy {}", "N001", "reserved"),
        ("struct Item[T: Mystery] { x: T }", "T001", "unknown generic bound"),
        ("struct Bad[T: Integer + Float] { x: T }", "T001","incompatible"),
        ("fn bad[T: Copy + Copy]() -> unit {return unit;}", "T001", "duplicate bound"),
        ("fn bad[T,T]() -> unit { return unit; }","N001","duplicate"),
        ("fn f[T: Numeric](a:T) -> T { return whole(a); } fn whole[U: Integer](x:U) -> U { return x; }","T001","requires Integer"),
        ("struct B[T: Integer] { x: T } struct Bad[T: Numeric] { x: B[T] }","T001","unsupported field"),
        ("struct B[T] { x:T } struct Bad { x:B[Bad] }","T001","themselves"),
        ("struct B[T] { x:T } struct Bad { x:B }","T001","unsupported field"),
        ("trait X {} struct B[T: X] { x:T } fn f(x:B[u8]) -> unit {return unit;}","T001","does not satisfy"),
        ("trait X {} fn f[T: X](x:T) -> T {return x;}","O001","cannot copy"),
        ("trait X {} fn f[T: X](x:T) -> unit {return unit;}","O003","x"),
        ("trait X {} fn f[T: X]() -> unit {return unit;} fn bad() -> unit {return f[u32]();}","T001","requires X"),
        ("trait X {} fn bad() -> u32 {return X::missing(1);}","N001","unknown associated"),
    ] { rejected(source,rule,text); }
}

#[test]
fn method_conformance_checks_types_bounds_origins_effects_and_comptime() {
    let decl = "trait Select { fn select['a, T: Copy](x: &'a Self, y: &'a Self, comptime n: u32, z: T) -> &'a Self from(x) effects(io); }";
    let method = "fn select['r, U: Copy](a: &'r u8, b: &'r Self, comptime n: u32, item: U) -> &'r Self from(a) effects(io) { return a; }";
    let source = format!("{decl} impl Select for u8 {{ {method} }}");
    assert!(
        check_source(&source).is_empty(),
        "{:?}",
        check_source(&source)
    );
    for (from, to) in [
        ("b: &'r Self", "b: &'r u32"),
        ("-> &'r Self", "-> &'r u32"),
        ("from(a)", "from(b)"),
        ("effects(io)", "effects(block)"),
        ("U: Copy", "U: Numeric"),
        ("comptime n", "n"),
        ("item: U", "item: bool"),
        ("'r, U", "'r, 's, U"),
    ] {
        rejected(
            &format!(
                "{decl} impl Select for u8 {{ {} }}",
                method.replace(from, to)
            ),
            "T001",
            "does not match the trait",
        );
    }
    rejected("trait Do {fn run(x: Self) -> u32 effects(io);} impl Do for u8 {fn run(x: u8) -> u32 effects(io) {return 1;}} fn f() -> u32 {return Do::run(2u8);}","E001","effects");
}

#[test]
fn generic_impl_checks_nested_constraints_and_overlap() {
    let source = r#"
        struct Pair[A, B] { a:A, b:B }
        trait Score { fn score(p: Self) -> u32; }
        impl[T: Integer] Score for Pair[T,T] {fn score(p:Self) -> u32 {return 2;}}
        impl[T: Float] Score for Pair[T,T] {fn score(p:Self) -> u32 {return 3;}}
        fn main() -> u32 {return Score::score(Pair {a:2u8,b:3u8}) + Score::score(Pair {a:1.0f32,b:2.0f32});}
    "#;
    direct(&executable(source));
    rejected(
        &source.replace("a:2u8,b:3u8", "a:2u8,b:3u16"),
        "T001",
        "requires Score",
    );
    rejected(
        &source.replace("a:2u8,b:3u8", "a:true,b:false"),
        "T001",
        "requires Score",
    );
    rejected(
        &source.replace("T: Float", "T: Numeric"),
        "T001",
        "overlapping",
    );
    rejected(
        &format!(
            "{source} impl Score for Pair[u32,u32] {{ fn score(p:Self) -> u32 {{return 0;}} }}"
        ),
        "T001",
        "overlapping",
    );
    let disjoint = format!(
        "{source} impl Score for Pair[u32,bool] {{ fn score(p:Self) -> u32 {{return 0;}} }}"
    );
    direct(&executable(&disjoint));
}

#[test]
fn numeric_and_trait_bodies_specialize_for_primitive_and_struct_arguments() {
    let dir = Dir::new("operations");
    dir.write("main.ak",r#"
        struct Box[T] { x: T }
        trait Create { fn new() -> Self; fn size() -> u32; }
        impl Create for Box[u32] {
            fn new() -> Self { let item: Self = Self { x: 39 }; return item; }
            fn size() -> u32 { return 1; }
        }
        fn id[T](x: T) -> T { return move(x); }
        fn inc[T: Numeric](x: T) -> T { return 1 + x; }
        fn high[T: Numeric](x: T, y:T) -> T { return if x > y { x } else { y }; }
        fn main() -> u32 {
            let b: Box[u32] = Create::new();
            let a = id[u32[2]]([id(b).x, Create::size[Box[u32]]()]);
            return if inc(255u8) == 0u8 and inc(1.0f64) == 2.0f64 and high(1.0f32,3.0f32) == 3.0f32 {
                high(a[0],a[1]) + inc(2u32)
            } else { 1 };
        }
    "#);
    dir.run(42);
}

#[test]
fn monomorphization_shares_keys_and_erases_marker_arguments() {
    let source = r#"
        trait Mark {}
        impl Mark for bool {}
        impl Mark for u8 {}
        fn marker[T: Mark]() -> u32 { return 0; }
        fn choose[T: Copy](comptime flag: bool, value: T) -> T {
            return if flag { value } else { choose(true, value) };
        }
        fn main() -> u32 {
            let a = choose(true, 1u32);
            let b = choose[u32](1u8 == 1u8, 2);
            let c = choose(false, 3u32);
            let d = choose(true, 4u8);
            return a + b + c + marker[bool]() + marker[u8]();
        }
    "#;
    let ir = executable(source);
    assert_eq!(ir, executable(source));
    assert_eq!(ir.matches("define internal ").count(), 5, "{ir}");
    assert_eq!(ir.matches("(i32 %arg0) {").count(), 2, "{ir}");
    direct(&ir);
}

#[test]
fn concrete_numeric_obligations_agree_in_check_build_and_static_dispatch() {
    let source = r#"
        fn narrow[T: Integer]() -> T { return 256; }
        fn forward[U: Integer]() -> U { return narrow[U](); }
        trait Make { fn make() -> Self; }
        impl Make for u8 { fn make() -> Self { return forward[u8](); } }
        fn main() -> u32 { let too_large = Make::make[u8](); return 0; }
    "#;
    let checked = check_source(source);
    let built = compile_source(source, CompileMode::Executable).unwrap_err();
    assert_eq!(checked, built);
    assert_eq!(checked.items.len(), 1);
    let d = &checked.items[0];
    assert_eq!(d.code, "T001");
    assert!(d.message.contains("u8"));
    assert_eq!(&source[d.span.start..d.span.end], "256");
    assert!(d
        .related
        .iter()
        .any(|r| &source[r.span.start..r.span.end] == "narrow[U]()"));
    direct(&executable(&source.replace("u8", "u16")));
    rejected(
        "fn f[T: Numeric](comptime x: T) -> T { return x; }
         fn g[T: Integer](comptime n: T) -> T { return f[T](1 / n); }
         fn main() -> u32 { return g[u32](0); }",
        "T002",
        "division by zero",
    );
    rejected(
        "fn f[T: Copy](comptime x: T) -> T { return x; }",
        "T002",
        "scalar type",
    );
    rejected(
        "fn f[T: Integer](comptime x: T) -> T { return x; }
         fn g(x: u16) -> u16 { return f(x); }",
        "T002",
        "comptime parameter",
    );
}

#[test]
fn numeric_comptime_parameters_respect_width_rounding_and_branch_pruning() {
    let dir = Dir::new("numeric-widths");
    dir.write(
        "main.ak",
        r#"
        fn constant[T: Numeric](comptime n: T) -> T { return n; }
        fn inc[T: Numeric](comptime n: T) -> T { return constant[T](n + 1); }
        fn halves[T: Float](comptime n: T) -> T { return constant[T](n / 2); }
        fn down[T: Integer](comptime n: T) -> u32 {
            return if n == 0 { 42 } else { down[T](n - 1) };
        }
        fn dead[T: Integer](comptime on: bool) -> T {
            return if on { 1 } else { 256 };
        }
        fn main() -> u32 {
            return if inc(254u8) == 255u8 and inc(65534u16) == 65535u16
                and inc(4294967294u32) == 4294967295u32 and inc(18446744073709551614u64) == 18446744073709551615u64
                and inc(9usize) == 10usize and inc(16777216.0f32) == 16777216.0f32
                and inc(16777216.0f64) == 16777217.0f64 and halves(3.0f64) == 1.5f64
                and dead[u8](true) == 1u8 { down(3u8) } else { 1 };
        }
    "#,
    );
    dir.run(42);
}

#[test]
fn specialization_limits_include_type_keys_and_allow_recursion_at_the_same_key() {
    let source = r#"
        fn repeat[T: Copy](x:T, n:u32) -> T {
            return if n == 0 { x } else { repeat(x, n - 1) };
        }
        fn main() -> u32 { return repeat(42u32, 2); }
    "#;
    assert_eq!(executable(source).matches("define internal ").count(), 2);
    for source in [
        "struct Box[T] { value: T }
         fn grow[T: Copy](value:T) -> unit { return grow(Box {value: value}); }
         fn main() -> unit { return grow(0); }",
        "struct Pair[A,B] { first: A, second: B }
         fn grow[T: Copy](x:T) -> unit { return grow(Pair {first:x,second:x}); }
         fn main() -> unit { return grow(0); }",
        "struct Twice[T] { first:T, second:T }
         fn grow[T: Copy](x:T) -> unit { return grow(Twice {first:x,second:x}); }
         fn main() -> unit { return grow(0); }",
    ] {
        rejected(source, "T002", "type or layout");
    }
    let counted = "fn next[T: Integer](comptime n:T) -> u32 {
        return if n < 1023 { next[T](n + 1) } else { 42 };
    }
    fn main() -> u32 { return next(0u16); }";
    assert_eq!(
        executable(counted).matches("define internal ").count(),
        1025
    );
    rejected(&counted.replace("1023", "1024"), "T002", "1024");
    rejected(
        &counted.replace("next(0u16)", "next(0u16) + next(0u32)"),
        "T002",
        "1024",
    );
}

#[test]
fn layout_validation_distinguishes_phantoms_from_storage_and_guards_parser_depth() {
    let source = "struct Phantom[T] {} struct Node { marker: Phantom[Node] }
        fn main() -> u32 { let x = Node {marker: Phantom[Node] {}}; return 42; }";
    direct(&executable(source));
    rejected(
        "struct Store[T] { value:T } struct Bad { field:Store[Bad] }",
        "T001",
        "themselves",
    );
    let deep = format!(
        "struct Box[T] {{ value:T }} fn bad(x:{}u8{}) -> unit {{ return unit; }}",
        "Box[".repeat(150),
        "]".repeat(150)
    );
    rejected(&deep, "T002", "type or layout");
    rejected(
        &format!("fn bad(x:u8{}) -> unit {{return unit;}}", "[2]".repeat(200)),
        "T002",
        "type or layout",
    );
}

#[test]
fn exclusive_method_updates_a_nested_generic_projection_and_preserves_borrow_origins() {
    let dir = Dir::new("borrows");
    let source = r#"
        struct Box[T] { value:T }
        trait Inc { fn inc(p:&mut Self) -> unit; }
        trait Read { fn read(p:&Self) -> u32; }
        trait Pick { fn pick['a, T: Copy](p:&'a Self, x:T, comptime flag:bool) -> &'a Self from(p); }
        impl Inc for Box[Box[u32]] {
            fn inc(cell:&mut Self) -> unit {
                *cell.value.value = *cell.value.value + 1;
                return unit;
            }
        }
        impl Read for Box[Box[u32]] {
            fn read(cell:&Self) -> u32 { return *cell.value.value; }
        }
        impl Pick for Box[Box[u32]] {
            fn pick['b, U:Copy](v:&'b Self, y:U, comptime flag:bool) -> &'b Self from(v) {
                return v;
            }
        }
        fn change[T: Inc](p:&mut T) -> unit { return Inc::inc(move(p)); }
        fn read[T: Read](p:&T) -> u32 { return Read::read(p); }
        fn main() -> u32 {
            var cell = Box {value:Box {value:41}};
            change(borrow_mut(cell));
            region 'a {
                let ref = borrow['a](cell);
                let a = Pick::pick['a, u8](ref, 2, true);
                let b = Pick::pick[Box[Box[u32]], 'a, u8](a, 3, false);
                return read(b);
            }
        }
    "#;
    dir.write("main.ak", source);
    dir.run(42);
    rejected(
        &source
            .replace("&mut Self", "&Self")
            .replace("fn change[T: Inc](p:&mut T)", "fn change[T: Inc](p:&T)"),
        "T001",
        "exclusive reference",
    );
    rejected(
        &source.replace(
            "return read(b);",
            "change(borrow_mut(cell)); return read(b);",
        ),
        "B002",
        "active borrow",
    );
    rejected(
        "struct Box[T] { value:T } fn take[T](x:&Box[T]) -> T { return move(*x.value); }",
        "O001",
        "borrowed reference",
    );
    rejected(
        "struct Box[T] { value:T } fn take[T](x:&mut Box[T]) -> T { return move(*x.value); }",
        "O001",
        "borrowed reference",
    );
}

#[test]
fn generic_values_can_transfer_ownership_without_copy_and_cannot_hide_a_leak() {
    let generic = "struct Pair[T, U] { first:T, second:U }
        fn id[T](value:T) -> T { return move(value); }
        fn swap[A, B](p:Pair[A,B]) -> Pair[B,A] {
            return Pair { first:move(p.second), second:move(p.first) };
        }
        fn demo() -> u32 {
            let x:Pair[u8,u32] = Pair {first:1, second:42};
            return swap(id(x)).first;
        }
        fn main() -> u32 { return demo(); }";
    direct(&executable(generic));
    rejected(
        &generic.replace("move(p.second)", "move(p.first)"),
        "O001",
        "moved",
    );
    rejected(
        "struct Box[T] { value:T } fn leak[T](item:Box[T]) -> unit {return unit;}",
        "O003",
        "item",
    );
    rejected(
        "fn id[T](x:T) -> T {return move(x);} fn bad['a](x:&'a u32) -> u32 { let y = id(x); return 0; }",
        "T001", "unsupported type argument");
    rejected(
        "fn bad[T]() -> unit {return unit;} fn main() -> unit {return bad[&u8]();}",
        "T001",
        "unsupported type argument",
    );
}

#[test]
fn imported_empty_struct_and_associated_constructor_are_usable() {
    let dir = Dir::new("imported-empty");
    dir.write(
        "api.ak",
        "pub struct Empty[T] {} pub trait Make { fn make() -> Self; }",
    );
    dir.write(
        "main.ak",
        r#"
        mod api;
        use api::Make;
        impl[T] Make for Empty[T] { fn make() -> Self {return Self {};} }
        fn test[T](x:Empty[T]) -> u32 {return 21;}
        fn main() -> u32 {
            let a = Empty[bool] {};
            let b:Empty[u8] = Make::make();
            return test(a) + test(b);
        }
        use api::Empty;
    "#,
    );
    dir.run(42);
}

#[test]
fn nested_literals_infer_after_other_arguments_and_result_types() {
    let dir = Dir::new("literal-hints");
    dir.write(
        "main.ak",
        r#"
        struct Box[T] { x:T }
        struct Samples[T] { values:T[2] }
        struct Pair[T:Numeric] { a:T, b:T }
        fn id[T:Copy](x:T) -> T { return x; }
        fn first[T:Numeric](p:Pair[T], extra:T) -> T { return p.a + extra; }
        fn reference[T:Copy](x:&T) -> &T from(x) {return x;}
        trait Get {fn value(p:Self) -> u32;}
        impl Get for u32[2] {fn value(x:Self) -> u32 {return x[1];}}
        fn main() -> u32 {
            let x: Box[u8] = id(Box { x:1 });
            let y: Box[u16[2]] = id(Box { x:[1, 2] });
            let z = first(Pair { a:1, b:2 }, 3u8);
            let data = Samples { values:[10,42] };
            region 'a {
                let p:&u8 = reference(borrow['a](x.x));
                return if *p + z == 5u8 and y.x[0] == 1u16 { Get::value(data.values) } else { 1 };
            }
        }
    "#,
    );
    dir.run(42);
    rejected(
        "struct Pair[T, U] { x:T, y:U } fn bad[T, U](p:Pair[T,U]) -> T {return move(p).x;}",
        "O003",
        "discard owned field",
    );
    rejected(
        "trait Shape {} impl[T: Integer] Shape for T[2] {} impl Shape for u32[2] {}",
        "T001",
        "overlapping",
    );
    let disjoint = "trait Shape {} impl[T: Integer] Shape for T[2] {} impl Shape for u32[3] {}";
    assert!(check_source(disjoint).is_empty());
}

#[test]
fn native_handles_pass_through_generic_ownership_and_respect_copy_bounds() {
    let source = "
        struct Wrap[T] { data:T }
        fn wrap[T](x:T) -> Wrap[T] {return Wrap {data:move(x)};}
        fn extract[T](wrapped:Wrap[T]) -> T {return move(wrapped.data);}
        fn transfer(x:own Native[File]) -> own Native[File] {
            let y = wrap(move(x));
            return extract(move(y));
        }";
    let ir = compile_source(source, CompileMode::Module).unwrap();
    assert!(ir.contains("{ ptr }"), "{ir}");
    direct(&ir);
    rejected(
        &source.replace("return extract(move(y));", "return move(x);"),
        "O001",
        "moved",
    );
    rejected(
        &source.replace("return extract(move(y));", "return transfer(move(x));"),
        "O003",
        "y",
    );
    rejected(
        "fn copy[T: Copy](a:T) -> T {return a;}
        fn fail(x:own Native[File]) -> own Native[File] {return copy(move(x));}",
        "T001",
        "requires Copy",
    );
    rejected(
        "fn bad[T]() -> unit {return unit;} fn main() -> unit {return bad[own Native[&u8]]();}",
        "N001",
        "unknown type",
    );
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn generic_impl_disposes_a_real_standard_library_resource() {
    let dir = Dir::new("dispose");
    dir.write(
        "main.ak",
        r#"
        use std::bytes::empty_byte_buffer;
        use std::bytes::release_byte_buffer;
        struct Envelope[T] { payload:T }
        trait Dispose { fn dispose(x:Self) -> unit effects(foreign, release); }
        impl Dispose for own ByteBuffer {
            fn dispose(data:Self) -> unit effects(foreign, release) {
                return release_byte_buffer(move(data));
            }
        }
        impl[T:Dispose] Dispose for Envelope[T] {
            fn dispose(x:Self) -> unit effects(foreign, release) {
                return Dispose::dispose(move(x.payload));
            }
        }
        fn forward[T](x:T) -> T { return move(x); }
        fn finish[T:Dispose](x:T) -> unit effects(foreign, release) {
            return Dispose::dispose(move(x));
        }
        fn main() -> u32 effects(foreign, release) {
            let buffer = forward(empty_byte_buffer());
            let message:Envelope[own ByteBuffer] = Envelope {payload:move(buffer)};
            finish(move(message));
            return 42;
        }
    "#,
    );
    dir.run_and_inspect(42, |ir| {
        // The standard library also contains allocator callback calls.
        assert!(!ir.contains("@trait.") && !ir.contains("vtable"));
        assert!(ir.contains("call i8 @ak.") && ir.contains("({ ptr } %arg0)"));
    });
}

#[test]
fn both_guides_have_executable_generic_examples() {
    for (name, guide, section) in [
        (
            "zh",
            include_str!("../docs/guide-zh.md"),
            "## 泛型与静态分发",
        ),
        (
            "syntax",
            include_str!("../docs/syntax.md"),
            "### Traits and Generic Implementations",
        ),
    ] {
        let guide = guide.replace("\r\n", "\n");
        let source = guide
            .split_once(section)
            .unwrap()
            .1
            .split_once("```ak\n")
            .unwrap()
            .1
            .split_once("```")
            .unwrap()
            .0;
        assert_eq!(format_source(source).unwrap(), source);
        let dir = Dir::new(name);
        dir.write("main.ak", source);
        dir.run(42);
    }
}

#[test]
fn borrowed_projection_retains_layout_parameters_even_for_a_fixed_result_type() {
    let dir = Dir::new("projection");
    dir.write(
        "main.ak",
        r#"
        struct Pair[T] { a:T, b:u32 }
        fn last[T](p:&Pair[T]) -> u32 { return *p.b; }
        fn set[T](p:&mut Pair[T], n:u32) -> unit { *p.b = n; return unit; }
        fn forward[T](p:&Pair[T]) -> u32 { return last(p); }
        fn ignore[T](p:&Pair[T]) -> u32 {return 0;}
        fn main() -> u32 {
            var p = Pair { a:1u8, b:20 };
            var q = Pair { a:1u64, b:22 };
            set(borrow_mut(p), 19);
            set(borrow_mut(q), 23);
            return forward(borrow(p)) + forward(borrow(q)) + ignore(borrow(p)) + ignore(borrow(q));
        }
    "#,
    );
    dir.run_and_inspect(42, |ir| {
        direct(ir);
        assert_eq!(ir.matches("define internal ").count(), 8, "{ir}");
        for prefix in ["i8", "i64"] {
            assert!(
                ir.contains(&format!("getelementptr inbounds {{ {prefix}, i32 }}")),
                "{ir}"
            );
        }
    });
}

#[test]
fn scalar_bounds_describe_native_slots_and_have_a_closed_overlap_set() {
    let source = r#"
        struct Box[T] { value:T }
        trait Class { fn code(x:Self) -> u32; }
        impl[T:Scalar] Class for T { fn code(x:Self) -> u32 {return 1;} }
        impl Class for Box[u8] { fn code(x:Self) -> u32 {return 2;} }
        fn scalar[T:Scalar](x:T) -> T {return x;}
        fn forward[T:Numeric](x:T) -> T {return scalar(x);}
        fn main() -> u32 {
            let u = scalar(unit);
            let b = scalar(true);
            return Class::code(Box {value:1u8}) + Class::code(b) + forward(39u32);
        }
    "#;
    let dir = Dir::new("scalar");
    dir.write("main.ak", source);
    dir.run(42);
    rejected(
        &source.replace("T:Numeric", "T:Copy"),
        "T001",
        "requires Scalar",
    );
    rejected(
        &source.replace("scalar(true)", "scalar(Box {value:1u8})"),
        "T001",
        "requires Scalar",
    );
    rejected(
        "fn bad[T:Scalar](x:T) -> T {return x + x;}",
        "T001",
        "numeric",
    );
    rejected(
        "trait X {} impl[T:Scalar] X for T {} impl X for bool {}",
        "T001",
        "overlapping",
    );
}

#[test]
fn incompatible_collection_elements_are_rejected_before_llvm_lowering() {
    let dir = Dir::new("abi");
    dir.write(
        "main.ak",
        r#"
        use std::collections::empty_array_list;
        use std::collections::array_list_append;
        use std::collections::release_array_list;
        struct Item { n:u8 }
        fn main(allocator:&Allocator) -> u32 effects(allocate, foreign, release) {
            var list = empty_array_list[Item]();
            let added = array_list_append(borrow_mut(list), allocator, Item { n:1 });
            release_array_list(move(list));
            return 42;
        }
    "#,
    );
    let project = Project::load(&dir.0.join("main.ak")).unwrap();
    let diagnostics = project.check();
    assert!(
        diagnostics
            .items
            .iter()
            .any(|d| d.code == "T001" && d.message.contains("requires Scalar")),
        "{diagnostics:?}"
    );
    assert_eq!(
        project.compile(CompileMode::Executable).unwrap_err(),
        diagnostics
    );
}

#[test]
fn specialization_limit_is_enforced_for_type_arguments_alone() {
    use std::fmt::Write;
    let mut source = String::from(
        "fn use_type[T:Copy]() -> unit {let x:T[0] = []; return unit;}
        fn main() -> u32 {",
    );
    for n in 0..1024 {
        writeln!(source, "use_type[u8[{n}]]();").unwrap();
    }
    let tail = "return 42;}";
    let ir = executable(&format!("{source}{tail}"));
    assert_eq!(ir.matches("define internal ").count(), 1025);
    rejected(
        &format!("{source}use_type[u8[1024]]();{tail}"),
        "T002",
        "1024",
    );
}

#[test]
fn self_constructs_both_enum_variants_and_can_be_inferred_from_the_result() {
    let dir = Dir::new("self-enum");
    dir.write(
        "main.ak",
        r#"
        enum N { No, Yes(u32) }
        trait New {fn new(x:u32) -> Self;}
        impl New for N {
            fn new(x:u32) -> Self {return if x == 0 {Self::No} else {Self::Yes(x)};}
        }
        fn main() -> u32 {
            let x:N = New::new(42);
            match x { .No {return 1;} .Yes(n) {return n;} }
        }
    "#,
    );
    dir.run(42);
}

#[test]
fn generic_aggregate_can_cross_a_task_suspension_before_dispatch() {
    let dir = Dir::new("task");
    dir.write(
        "main.ak",
        r#"
        struct Pair[T:Numeric] { x:T, y:T }
        trait Get {fn get(x:Self) -> u32;}
        impl Get for Pair[u32] {fn get(v:Self) -> u32 {return v.x + v.y;}}
        async fn pause[T:Copy](value:T) -> T {yield; return value;}
        async fn main(allocator:TaskAllocator) -> u32 effects(allocate, release) {
            let x = start_task(allocator, pause(Pair {x:20, y:22}), return 99).await;
            return Get::get(x);
        }
    "#,
    );
    dir.run_and_inspect(42, |ir| {
        assert!(!ir.contains("vtable") && !ir.contains("@trait."));
        assert!(ir.contains("call i32 @ak.") && ir.contains("{ i32, i32 }"));
    });
}
