# Design Overview

## Designed for AI

The compiler, formatter, and verification tools share versioned source syntax and a versioned diagnostic contract. AI code generation tools obtain context from function signatures, type definitions, direct dependency interfaces, and the source at the current location. Diagnostics provide rule IDs, exact source spans, related locations, and available fixes that have been verified. Identical inputs should produce comparable check results. Human maintainers use the same rules and tools. [Automated verification](verification.md)

## Strong Local Isolation

Given a function body, the versioned interfaces of its direct dependencies, and explicit build inputs, callers, compilers, and generation tools should be able to determine the following boundaries independently. [Core language model](language-core.md) · [Modules and ABI](modules-and-abi.md)

| Boundary | Locally available information |
| --- | --- |
| Function | State the parameters allow the function to read, modify, or consume, its result type, the origins of returned borrows, and the upper bound on external effects, including downstream calls |
| Module | Explicit imports and exports that can be referenced, public contracts, and representations required to generate machine code across modules |
| External runtime environment | Where platform capabilities are granted and their scope, the external ABI, and the behavior each wrapper function promises |

Safe code has no mutable global state, thread-local singletons, or default runtime capabilities. Capabilities such as process input, allocation, and file access are passed as parameters. Component instances hold private state through their respective owners. The initial isolation guarantees cover state, resources, and effects observable in the language. Exact results, termination, and execution time depend on the contracts, inputs, and runtime environment.

## Core Constraints

- **No implicit semantics.** Declarations specify types, and calls specify type and lifetime arguments. Reading a value from a binding requires an explicit copy or move, and borrows and dereferences have their own constructs. Allocators, resource release, overflow policies, and error propagation are expressed through operations or interfaces.
- **No syntactic sugar.** Source code provides one canonical form for each operation. Core control flow uses `if`, `loop`, and explicit jumps. Arithmetic and comparisons use operations with explicit types and overflow semantics. The compiler provides a canonical format for generating, checking, and exchanging source code.
- **No garbage collection.** The core runtime uses static ownership and explicit release. The caller supplies an explicit allocation interface for heap allocation. Shared resources are an extension, with explicit operations to acquire and relinquish shared handles.
- **Strong static constraints.** The compiler checks types, initialization, resource transfer, release, borrowing, and boundary permissions at compile time. Types and control flow express ordinary runtime failures. Interfaces and verification cases cover external code and runtime effects.
- **Fast compilation.** Routine checks depend on local control flow and interfaces. Functions are the unit of incremental checking and code generation. Global cross-module optimization is off by default. Cold builds, no-op builds, and edits to a single function each have their own benchmarks. [Builds and caching](build-and-cache.md) · [Prototype roadmap](prototype-roadmap.md)
- **Automated verification and revision.** Each candidate change produces stable check results that drive revision and subsequent verification. Acceptance covers conformance, affected behavior, and required build and ABI compatibility checks. [Automated verification](verification.md)

## Runtime Performance at Least as Good as C

Each benchmark in a predefined release suite compares against a semantically equivalent C program. Static ownership, lifetimes, borrow permissions, and effects are checked before code generation. The runtime representation retains only the data and resources the program needs. Borrowing rules provide direct facts for local alias analysis. Optimizations such as inlining and vectorization may change how code executes, provided they preserve the observable semantics of effect ordering, failures, resource handoffs, and return origins. Explicit build options enable expensive optimizations, while routine builds remain local and incremental. [Runtime performance acceptance](prototype-roadmap.md#runtime-performance-acceptance) · [Builds and caching](build-and-cache.md)
