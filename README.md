# <img src="assets/wordmark.svg" alt="Akrilogos" width="320">

Akrilogos is a systems programming language designed from the ground up for AI-assisted code generation, editing, and verification. Source code, module interfaces, and machine-readable diagnostics form a contract for tools. Given the function to change and the interfaces it directly depends on, a tool should be able to determine which constraints the change must satisfy and use reproducible check results to guide further edits.

- **Designed for AI.** Interfaces are explicit, rule IDs are stable, and diagnostics are structured. The formatter normalizes source layout.
- **Explicit contracts with constrained inference.** Function signatures state their parameters, results, ownership and borrow permissions, and effect bounds. Local types, generic arguments, and temporary borrow lifetimes can be inferred when context determines them, with the same static checks. Omitted effects mean an empty upper bound, and diagnostics identify effects the caller has not declared. [Design overview](docs/overview.md#constrained-inference)
- **Syntactic sugar with predictable semantics.** Concise forms reduce repetition in common code. The language rules, function body, and direct interfaces make ownership transfers, borrows, resource release, failure paths, and effects visible. [Design overview](docs/overview.md#syntactic-sugar)
- **No garbage collection.** Ownership determines who is responsible for a resource, and release is explicit.
- **Strong static constraints.** The compiler checks types, ownership, borrowing, and interface declarations, then accepts or rejects programs according to explicit language rules.
- **Strong local isolation and predictable local semantics.** A function body and its direct dependency interfaces determine what state it can read or write, what resources it can consume, where its returned references come from, and what external effects it and its downstream calls may produce.
- **Runtime performance at least as good as C.** Each release benchmark compares against C using the same target, semantics, and algorithm. Compilation erases static ownership, lifetime, and effect constraints.
- **Fast compilation.** Checking and code generation operate at function granularity. Layered interfaces and precise dependencies limit recompilation.
- **Automated verification and revision.** Candidate changes go through conformance checks, affected tests, and required build verification. Diagnostics guide the next revision, and verification results are tied to the inputs actually checked.

The language specification serves as the design baseline. [Design documents](docs/README.md) · [Core syntax](docs/syntax.md) · [Automated verification](docs/verification.md)

## Command Line

The compiler executable is named `ak`. Install the latest stable GitHub release on Linux or macOS with:

```bash
curl -fsSL https://raw.githubusercontent.com/akrilogos/akrilogos/main/install.sh | bash
```

On Windows, run this in PowerShell. Re-running either installer updates `ak` to the latest stable release.

```powershell
irm https://raw.githubusercontent.com/akrilogos/akrilogos/main/install.ps1 | iex
```

The installers verify the release archive's SHA-256 checksum and install `ak` to `~/.local/bin` on Unix or `~/.local\bin` on Windows. You can set `AK_INSTALL_DIR` on Unix or pass `-InstallDir` to the PowerShell script to choose another location. To build from this repository instead, run `cargo install --path . --locked` and make sure Cargo's binary directory is on PATH.

```bash
ak new hello
cd hello
ak check
ak run
ak build --release
```

`ak new` creates an `Ak.toml` manifest, a `src/main.ak` entry point, and a `.gitignore` for `target/`. By default, `ak check`, `ak build`, and `ak run` use the nearest `Ak.toml` in the current directory or its parents. Pass `--manifest-path <path>` to select a manifest explicitly. Package artifacts go under `target/debug/` or `target/release/` and use the name from `[package].name` in the manifest.

A package can depend on other packages. There is no package index. A path dependency reads a live tree. A git dependency records a full 40-digit commit; `check` and `build` clone it under `target/git/` and record that checkout's content hash in `Ak.lock`. A later checkout of the same commit must hash to the recorded value.

```toml
[dependencies]
math = { path = "../math" }
http = { git = "https://example.com/http.git", rev = "0123456789abcdef0123456789abcdef01234567" }
```

Each dependency is a package with a public root at `src/lib.ak`. Import it by the manifest key, for example `use math::answer;`. A module declared in the current file with the same name takes precedence. Inside a dependency, `crate::` is that dependency's root.

`ak run -- <args>` passes arguments to the program and runs it in the current working directory. Use `ak help <command>` for command options. The aliases `c`, `b`, and `r` stand for `check`, `build`, and `run`.

The CLI also accepts standalone source files.

```bash
ak check path/to/file.ak
ak check --json path/to/file.ak
ak check --json --target wasm32-unknown-unknown path/to/file.ak
ak build path/to/file.ak -o ./program
ak build --release path/to/file.ak -o ./program
ak build --emit-llvm path/to/file.ak -o ./program.ll
ak run path/to/file.ak
ak fmt path/to/file.ak
ak snapshot path/to/file.ak > case.json
ak snapshot --target wasm32-unknown-unknown path/to/file.ak > wasm-case.json
ak replay case.json
```

`fmt` writes canonically formatted source to standard output and preserves comments. Paths in JSON diagnostics are relative to the package root for manifest-based checks and to the working directory for standalone files. With an explicit source file, `snapshot` saves a single-file check case.

Run `ak snapshot > case.json` from a package directory, or use `ak snapshot --manifest-path path/to/Ak.toml > case.json`. Pass `--target <triple>` to capture target-specific checks. A package snapshot saves the entry file path, loaded project sources, module load errors, target triple, checker `usize` width, and expected JSON diagnostic report. It can record both passing and failing checks. Run `ak replay case.json` to compare the report against a fresh check using the saved sources and the replaying compiler's bundled standard library. The original checkout is unnecessary. [Snapshot and replay contract](docs/verification.md#snapshot-and-replay)

For build tracing, `ak check --explain-incremental` reports which functions were checked or reused, and `ak build --timings` reports time spent in each build phase. The compiler, command-line and native runtime regression suites run with `cargo test --locked`. A general in-language test declaration and runtime tracing API are not implemented yet.

The command line defaults to the host's `usize` width. Pass `--target <triple>` to `ak check` or `ak build` to type-check using that target's pointer width and platform interfaces. JSON reports for a non-host target include its `target` triple and `usize_bits`. When embedding the frontend, use `check_source_with_options` to specify the target width and resource types supplied by the example environment, such as `Item` in the core syntax examples. Capability grants and foreign primitive interfaces with consumption contracts are still pending.

## Building and Running

The prototype supports lazy `async fn`, cooperative `.await`, and resumable `coroutine fn` with `yield`. Construct child tasks with `start_task` and an explicit allocator. Use `poll` and `resume` to advance them explicitly. [Async functions and coroutines](docs/syntax.md#async-functions-and-coroutines)

`check` and `build` load the root file and its explicitly declared source modules. `build` first runs static checks, then compiles the source modules into a native executable or a selected-target artifact. Native builds require Clang 15 or later on PATH and system linking tools. `--release` enables LLVM's `-O2` optimization level. `--emit-llvm` emits the whole program as a single textual LLVM IR file. Use this mode to inspect a program without an entry point or pass the IR to Clang for linking when a compatible entry point exists. This mode runs without Clang installed. For standalone files, the default output goes beside the root file and uses its base name and the extension for the selected output type. Pass `-o` to choose an output path.

Pass `--target <triple>` to cross-compile for `x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-gnu`, `aarch64-unknown-linux-musl`, `x86_64-apple-darwin`, `aarch64-apple-darwin`, `x86_64-pc-windows-gnu`, or `wasm32-unknown-unknown`. Combine `--target` with `--emit-llvm` to inspect the selected platform implementation without installing a cross toolchain. Package outputs are stored under `target/<triple>/debug/` or `target/<triple>/release/`. `ak run` only runs host builds.

The WebAssembly target emits a freestanding `.wasm` module and exports the generated `main` entry point for a host to call. It uses 32-bit pointers and `usize`. This target currently supports programs that do not import native C code, platform I/O, threads, or system libraries. Clang must include WebAssembly target support and `wasm-ld` must be available. The module has no WASI system interface or start function.

The compiler builds [standard streams](stdlib/io.ak), [byte buffers](stdlib/bytes.ak), [files](stdlib/fs.ak), [sockets](stdlib/net.ak) and [HTTP/1.x](stdlib/http.ak) directly from Akrilogos. Programs without C imports, C sources, adapters or additional libraries use the compiler's own startup and memory routines on Linux and Windows. Linux produces a static executable using kernel system calls. Windows x86-64 GNU uses Kernel32 and, for networking, Winsock through the MinGW-w64 import libraries. Cross-linking these executables uses LLD. macOS uses libSystem and requires the target SDK for linking. Mixed builds use the normal target toolchain and need the corresponding libraries and headers. [Native I/O and linking](docs/modules-and-abi.md#native-io-and-linking)

The `main` entry point in the root file returns `unit` or `u32`. A `unit` result maps to exit status 0. The host system interprets a `u32` result as the process exit status. Programs that import `std::io` may also declare `own Stdin`, `own Stdout`, and `own Stderr` parameters on the entry point, with at most one of each. [Standard stream interfaces](stdlib/README.md#stdio)

Build and run the [Hello World example](examples/hello.ak) from the repository root.

```bash
mkdir -p target
ak build examples/hello.ak -o target/hello
target/hello
```

The [math example](examples/math.ak) combines `m @ v`, `-a + 2 * b`, and the `dot3` and `cross3` functions. See [operators and precedence](docs/syntax.md#operators-and-precedence) for the type and evaluation rules.

The following example uses a second source module. Save both files in the same directory, then run `ak build main.ak -o ./program`. Running `./program` produces exit status 42.

`main.ak`

```ak
mod math;
use math::answer;
fn main() -> u32 {
    return answer();
}
```

`math.ak`

```ak
pub fn answer() -> u32 {
    return add_wrapping_u32(20u32, 22u32);
}
```

The current backend supports core scalars, local variables, control flow, cross-file function calls, borrows with explicit regions, and instantiation of generics and compile-time parameters. Linking separate compilation units, resource layouts, and a published C ABI are planned for later stages. [Source module rules](docs/syntax.md#source-modules)

### Slices

Use `&[T]` and `&mut [T]` to access contiguous elements without allocating or copying them. The [slice example](examples/slices.ak) splits a writable view, copies between disjoint halves and sums a sub-slice. Run it with `ak run examples/slices.ak`. See the [slice guide](docs/slices.md) for iteration, range checks and borrowing rules.

### Generics and Static Dispatch

[Generic functions and structs](docs/language-core.md#generics-and-compile-time-parameters) accept unconstrained or bounded type parameters. Combine numeric, ownership and user-defined trait bounds with `+`. The compiler selects an implementation at compile time and shares functions with identical [instance keys](docs/language-core.md#compile-time-values-and-monomorphization).

The [two-module example](examples/generics/main.ak) uses nested structs, a generic implementation and a borrowed receiver. Its executable exits with status 42.

```sh
ak check examples/generics/main.ak
ak build --emit-llvm examples/generics/main.ak -o generics.ll
ak build --release examples/generics/main.ak -o generics
./generics
echo $?
```

### Calling C Libraries

64-bit Linux x86-64 or arm64, macOS x86-64 or arm64, and Windows x86-64 GNU support C function declarations using `extern "c" fn`. Calls to these declarations require an explicit `unsafe { expr }` and the `foreign` effect. Native builds can use `--c-source <path>` multiple times to compile adapters and use `--link-lib <name>` to link libraries from the system search paths. Paths are relative to the current working directory. Supply the library name as it would appear after the `-l` linker option.

After installing the zlib development headers and library, build and run the CRC-32 example from the repository root. The program checks the results for empty input and for the byte `a` and exits with status 0 on success.

```bash
ak build --c-source examples/zlib/crc32.c --link-lib z -o /tmp/akrilogos-crc32 examples/zlib/main.ak
/tmp/akrilogos-crc32
```

The example passes a single byte through a read-only borrow. The C adapter uses a fixed read length and follows `zlib.h` for the library's types. [C import rules](docs/syntax.md#c-imports) · [C boundary contract](docs/modules-and-abi.md#c-imports)

## Standard Library

Use `use std::<module>::<function>;` to import from the standard library bundled with the compiler. For example, `use std::num::min_u32;` brings `min_u32` into the current file. On supported 64-bit Linux, macOS, and Windows GNU targets, `build` automatically links the native libraries required by imported standard library modules.

| Module | Interface |
| --- | --- |
| `std::num` | Comparisons, minimum and maximum, wrapping addition, wrapping subtraction, wrapping multiplication, and saturating addition and subtraction for five unsigned integer types |
| `std::math` | Checked unsigned arithmetic, roots and powers, rounding, trigonometry, exponentials, logarithms, [vector products and matrix operations](stdlib/README.md#stdmath-vector-matrix-and-geometry-apis) |
| `std::ascii` | ASCII character classification and case conversion |
| `std::mem` | Swapping or replacing `Copy` values through exclusive borrows |
| `std::slice` | Empty-view and chunk-count queries for [slices](docs/slices.md) |
| `std::bytes` | Explicit allocators, reusable byte buffers, forward and reverse search, prefix and suffix matching, bulk appends, range replacement, and endian-aware integer encoding |
| `std::base64` | Standard padded Base64 encoding and strict decoding |
| `std::hex` | Uppercase and lowercase hexadecimal encoding and strict decoding |
| `std::hash` | CRC-32, Adler-32, and FNV-1a over byte ranges |
| `std::crypto` | AES-GCM and ChaCha20-Poly1305 authenticated encryption, Ed25519 and ML-DSA signatures, X25519 key agreement, ML-KEM key encapsulation, SHA-256, SHA-512, HMAC-SHA-256, secure random bytes, and timing-safe byte comparison |
| `std::unicode` | UTF-8 validation, code point counting, scalar iteration, and scalar encoding |
| `std::fmt` | Checked unsigned integer parsing and formatting in bases 2 through 36 |
| `std::net` | Blocking IPv4 and IPv6 TCP streams and UDP datagrams |
| `std::http` | HTTP/1.x parsing, HTTP/1.1 formatting, TCP client and server interfaces, and optional HTTP/2 and HTTP/3 sessions via libcurl |
| `std::collections` | Dynamic arrays with sorting and binary search, and hash maps with scalar or string keys |
| `std::io` | UTF-8 line output through standard stream handles, bulk reads, range writes, and short-write reporting |
| `std::fs` | File creation and truncation, bounded reads, range writes, seeking, flush, and explicit close |
| `std::process` | Building argument lists, starting child processes by path, and waiting for them to exit |
| `std::thread` | Starting native threads and waiting for their return values |

[Import rules](docs/syntax.md#standard-library) · [Function signatures and return values](stdlib/README.md)

## Bootstrapping Experiment

The Rust compiler builds the [bootstrap package](bootstrap/Ak.toml). Its [source reader](bootstrap/src/source.ak) validates UTF-8 and indexes line starts. The [lexer](bootstrap/src/lexer.ak) collects tokens and diagnostics in memory before the command writes either stream. To build it on Linux x86-64 or arm64 with Clang and scan the lexer's own source, run these commands from the repository root.

```bash
cargo build --locked
target/debug/ak check --manifest-path bootstrap/Ak.toml
target/debug/ak build --manifest-path bootstrap/Ak.toml
bootstrap/target/debug/ak-bootstrap < bootstrap/src/lexer.ak
cargo test --locked --bin ak bootstrap_
```

The command reads one UTF-8 source from stdin. It accepts up to 2³²−2 bytes and stores up to 2³⁰−1 tokens including EOF, subject to available memory. Each stdout line records `kind start end` with zero-based byte offsets and an exclusive end. Kinds 0 through 10 represent EOF, identifiers, lifetimes, integer literals, keywords, arrows, path separators, invalid tokens, C ABI markers, comments, and string literals, respectively. Kinds 11 and 12 represent typed floats and the range delimiter `..`. Single-character symbols use their ASCII values. The final record is EOF at the source length.

Each invalid token also produces an `S001` diagnostic on stderr. Line and byte column are one-based. CRLF counts as one line break, as do lone CR and LF. The command continues scanning after invalid tokens. Exit status 0 means the scan completed, 1 a read failure, 2 a size limit, 3 an allocation failure, 4 a write or flush failure, and 5 invalid UTF-8.

The tests compare tokens, spans and diagnostics with the Rust lexer on all bootstrap sources and lexical edge cases. A separate [storage test](bootstrap/src/tests.ak) builds a small tree by hand from token spans to check [AST node IDs and traversal](bootstrap/src/ast.ak). Parsing is a later milestone on the [bootstrapping roadmap](docs/prototype-roadmap.md#phase-5-bootstrapping-and-a-self-implemented-backend).

## Runtime Benchmarks Against Rust, Go, Zig, and C

Run the following from the repository root on a Linux host with Python 3, Cargo, rustc, Clang, Go (with cgo), and Zig (with an LLVM backend).

```bash
python3 benchmarks/run.py
python3 benchmarks/run.py --check
```

The four cases measure integer recurrence, data-dependent bounded search, state updates through references or pointers, and fixed-depth tree traversal. The integer recurrence combines affine transformations in groups of 1,024 and 16 steps. The search unrolls up to 16 attempts. Tree traversal unrolls by depth and combines the leaves at the deepest level. The Akrilogos state update case also covers shared and mutable borrows, `Copy` generics, and a compile-time Boolean parameter. [Akrilogos implementation](benchmarks/kernels.ak) · [Rust implementation](benchmarks/kernels.rs) · [Go implementation](benchmarks/go/kernels.go) · [Zig implementation](benchmarks/kernels.zig) · [C implementation](benchmarks/kernels.c)

The script generates LLVM IR for Akrilogos and appends an entry point used only by the benchmark. Akrilogos and C use Clang's `-O3 -march=native`. Rust uses `-C opt-level=3 -C target-cpu=native`, Zig uses `-O ReleaseFast -mcpu=native -fllvm`, and Go uses its toolchain's default optimization and CPU target.

The benchmark reports the runtime of each implementation across the four workloads. Run `python3 benchmarks/run.py --check` to verify that they produce matching results. [Benchmark script](benchmarks/run.py)

### Akrilogos Compared with Other Languages

| Compared with | Akrilogos speedup |
| --- | ---: |
| vs Rust | 1.002x |
| vs Go | 2.828x |
| vs Zig | 1.011x |
| vs C | 1.003x |

Results vary by workload and machine. These figures summarize the benchmark suite and do not imply the same performance difference for every program.

### Memory Usage and Executable Size

```bash
python3 benchmarks/run.py --footprint
python3 benchmarks/run.py --footprint --check
```

This mode also requires `strip` and Linux's `/proc`. Akrilogos, Rust, Zig, and C share a C I/O driver. Go implements the same I/O protocol with its standard library and builds the executable with cgo disabled. Each language uses the optimization and CPU settings above. File size is measured in bytes for the stripped ELF executable.

Each sample starts a separate process, runs 250,000 rounds per case, and verifies the result. The script reports median peak resident memory (`VmHWM`) and median resident memory at the end of computation (`Rss` in `smaps_rollup`), including startup code and resident shared library pages.

## License

Akrilogos is licensed under the Apache License, Version 2.0. [Apache License, Version 2.0](LICENSE)
