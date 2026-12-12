# Akrilogos 0.1.0

**First stable release · 12 December 2026**

Akrilogos is a systems programming language with explicit ownership, borrowing, effects, and resource handling. This release brings the language, compiler, standard library, package workflow, and native targets together in the first 0.1 stable release.

## Highlights

- **Language and compiler.** Static type, ownership, borrow, effect, enum, generic, and compile-time checks; floating-point values; pattern matching; async functions, cooperative tasks, and resumable coroutines; multi-file source modules; and C ABI imports with explicit `unsafe` calls.
- **Projects and CLI.** Create and build manifest-based packages with `ak new`, `check`, `build`, `run`, and `fmt`. Path and pinned Git dependencies are supported. Incremental builds reuse unchanged work.
- **Diagnostics and verification.** Machine-readable diagnostics, stable rule identifiers, package snapshots, and replayable checks support reproducible verification without the original source checkout.
- **Standard library.** Bundled modules cover numeric and math operations, ASCII, memory, byte buffers, Base64 and hex codecs, hashes, Unicode, collections, files, standard I/O, processes, threads, sockets, HTTP, and cryptography. The crypto set includes symmetric authenticated encryption, SHA-2, HMAC, Ed25519, X25519, ML-KEM, and ML-DSA.
- **Native builds.** Target-aware I/O and filesystem support, cross-target LLVM output, native executable builds, C source adapters, and system library linking.

## Platforms

Release packages are built for Linux x86-64 and arm64, macOS Intel and Apple Silicon, and Windows x86-64. Cross-compilation and native linking capabilities depend on the target toolchain and SDK. The compiler's CI release pipeline tests each packaged target and runs a Hello World smoke test.

## Install

Download the archive for your platform from the [GitHub release](https://github.com/akrilogos/akrilogos/releases/tag/v0.1.0), verify it with the accompanying `.sha256` file, then place the `ak` executable on your `PATH`. Alternatively, install from source with `cargo install --path . --locked`.

## Important limitations

This is the first stable release of an early-stage language and compiler. The documented backend currently supports core scalar values, local variables, control flow, cross-file calls, borrows with explicit regions, and generic and compile-time parameter instantiation. Separate compilation units, resource layouts, capability grants, and foreign primitive interfaces with consumption contracts remain out of scope. `ak run` executes host builds only. Native builds require Clang 15 or later and the platform's system linking tools. HTTP/2 and HTTP/3 support depends on the linked libcurl and TLS/QUIC backend.

See the [README](README.md), [design documents](docs/README.md), and [standard library reference](stdlib/README.md) for usage and interface details.
