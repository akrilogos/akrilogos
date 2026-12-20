//! Exercise the same type across inference, explicit dispatch and lowering.
//! Compile the matrix even on hosts without the optional LLVM verifier.
use akrilogos::{compile_source, CompileMode};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const TYPES: &[(&str, &str)] = &[
    ("u8", "5u8"),
    ("u16", "5u16"),
    ("u32", "5u32"),
    ("u64", "5u64"),
    ("usize", "5usize"),
    ("f32", "5f32"),
    ("f64", "5f64"),
    ("bool", "true"),
    ("Str", "\"hello\""),
    ("unit", "unit"),
    ("u32[2]", "[2u32, 3u32]"),
    ("E", "E::Some(7)"),
    ("R", "R { x: 4, y: 4 }"),
    ("R[2]", "[R { x: 1, y: 2 }, R { x: 3, y: 4 }]"),
    ("Box[u8]", "Box {item: 4u8}"),
    ("Box[u16[2]]", "Box {item: [4u16, 5u16]}"),
    ("Box[Box[E]]", "Box {item:Box {item:E::Empty}}"),
];

const TEMPLATES: &[&str] = &[
    "fn echo[T:Copy](x:T) -> T {return x;}
     fn main() -> u32 {let x:$T = echo($V); return 42;}",
    "fn transport[T](x:T) -> T {return move(x);}
     fn main() -> u32 {let x:$T = transport($V); return 42;}",
    "fn unwrap[T](x:Box[T]) -> T {return move(x.item);}
     fn main() -> u32 {let x:$T = unwrap(Box {item:$V}); return 42;}",
    "trait Echo {fn echo(x:Self) -> Self;}
     impl[T:Copy] Echo for T {fn echo(p:Self) -> Self {return p;}}
     fn main() -> u32 {let x:$T = Echo::echo($V); return 42;}",
    "trait Read {fn read[U:Copy](x:Self, y:U) -> U;}
     impl[T:Copy] Read for T {fn read[U:Copy](p:Self, other:U) -> U {return other;}}
     fn main() -> u32 {let x:$T = Read::read($V, $V); return 42;}",
    "fn take[T:Copy](x:T[2]) -> T {return x[0];}
     fn main() -> u32 {let x:$T = take([$V, $V]); return 42;}",
    "fn pick[T:Copy](x:&[T]) -> T {return x[0];}
     fn main() -> u32 {let a=[$V]; let x:$T = pick(borrow(a)); return 42;}",
    "trait Pass {fn pass(x:Self) -> Self;}
     impl Pass for $T {fn pass(x:Self) -> Self {return x;}}
     fn main() -> u32 {let x:$T = Pass::pass($V); return 42;}",
    "trait Pass {fn pass(x:Self) -> Self;}
     impl Pass for $T {fn pass(x:Self) -> Self {return x;}}
     fn main() -> u32 {let x = Pass::pass[$T]($V); return 42;}",
    "async fn pause[T:Copy](x:T) -> T {yield; return x;}
     async fn main(a:TaskAllocator) -> u32 effects(allocate, release) {
         let x:$T = start_task(a, pause($V), return 1).await;
         return 42;
     }",
];

#[test]
fn generic_type_and_call_matrix() {
    let verify = Command::new("opt")
        .arg("--version")
        .output()
        .ok()
        .is_some_and(|output| {
            let text = String::from_utf8_lossy(&output.stdout);
            text.split_once("version ")
                .and_then(|(_, v)| v.split('.').next()?.parse::<u32>().ok())
                .is_some_and(|major| major >= 15)
        });
    let declarations = "enum E { Empty, Some(u32) } struct R {x:u32, y:u32} struct Box[T] {item:T}";
    for template in TEMPLATES {
        for &(ty, value) in TYPES {
            let source = format!(
                "{declarations}\n{}",
                template.replace("$T", ty).replace("$V", value)
            );
            let ir = compile_source(&source, CompileMode::Executable)
                .unwrap_or_else(|errors| panic!("{source}\n{errors:?}"));
            assert!(
                !ir.contains("@trait.") && !ir.contains("vtable"),
                "{source}\n{ir}"
            );
            if verify {
                let mut child = Command::new("opt")
                    .args(["-passes=verify", "-disable-output", "-"])
                    .stdin(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap();
                child
                    .stdin
                    .take()
                    .unwrap()
                    .write_all(ir.as_bytes())
                    .unwrap();
                let output = child.wait_with_output().unwrap();
                assert!(
                    output.status.success(),
                    "{source}\n{ir}\n{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }
    }
}
