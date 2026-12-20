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

- **No garbage collection.** The core runtime uses static ownership and explicit release. The caller supplies an explicit allocation interface for heap allocation. Shared resources are an extension, with explicit operations to acquire and relinquish shared handles.
- **Strong static constraints.** The compiler checks types, initialization, resource transfer, release, borrowing, and boundary permissions at compile time. Types and control flow express ordinary runtime failures. Interfaces and verification cases cover external code and runtime effects.
- **Fast compilation.** Routine checks depend on local control flow and interfaces. Functions are the unit of incremental checking and code generation. Global cross-module optimization is off by default. Cold builds, no-op builds, and edits to a single function each have their own benchmarks. [Builds and caching](build-and-cache.md) · [Prototype roadmap](prototype-roadmap.md)
- **Automated verification and revision.** Each candidate change produces stable check results that drive revision and subsequent verification. Acceptance covers conformance, affected behavior, and required build and ABI compatibility checks. [Automated verification](verification.md)

## Constrained Inference

The language makes facts explicit when they form a callable or trust boundary, and allows inference for local facts when the result is unique and checked against fixed rules.

| Category | Akrilogos rule |
| --- | --- |
| Contract facts stay explicit | Function parameters and result types, ownership and borrow permissions, returned-borrow origins, imports, and effectful functions' effect upper bounds are part of the visible contract |
| Local facts can be inferred | Local binding types, generic arguments, and temporary borrow lifetimes can follow from initializers and call context |
| Inference stays bounded | An omitted effect clause means an empty effect upper bound. The compiler checks calls and task operations against it and reports missing effects without expanding the bound |
| Hidden meaning is rejected | Unknown dependencies, invalid ownership or borrows, and effectful calls outside the declared bound produce diagnostics instead of acquiring implicit behavior |

Inferred facts still pass type, ownership, lifetime, and effect checking. Inference cannot grant permissions, introduce dependencies, or change ownership behavior. [Core language model](language-core.md)

## Syntactic Sugar

Use concise surface syntax for common operations whose meaning follows from the language rules, the function body, and its direct interfaces. Define each form in terms of core operations, including evaluation order and control flow. Apply the same static checks and report diagnostics at the source that the author wrote. Keep ownership transfers, borrow creation, allocation, release, external effects, and decisions about failure or overflow visible where they occur.

The prototype infers local binding types from initializers, reads copyable bindings by name, and infers the enum type of a `.Variant` pattern from the matched expression. Positional lists allow a trailing comma, and integers support base prefixes and digit separators. A `while` loop tests its condition before the first iteration and again after the body falls through or executes `continue`. [Core syntax](syntax.md)

## Native Memory Control

Akrilogos aims to provide C-level control over memory as a native language capability. For a specified target, developers should be able to determine and control object representation, storage placement, and hardware-visible memory accesses from Akrilogos source and its declared target contracts. This is a planned extension for writing allocators, page-table code, and device drivers directly in Akrilogos. The compiler may choose register allocation and stack slots for ordinary locals while preserving the memory behavior specified by the program. [Native memory operations](language-core.md#native-memory-operations-extension) · [Implementation milestone](prototype-roadmap.md#native-memory-control-milestone)

## Runtime Performance at Least as Good as C

Each benchmark in a predefined release suite compares against a semantically equivalent C program. Static ownership, lifetimes, borrow permissions, and effects are checked before code generation. The runtime representation retains only the data and resources the program needs. Borrowing rules provide direct facts for local alias analysis. Optimizations such as inlining and vectorization may change how code executes, provided they preserve the observable semantics of effect ordering, failures, resource handoffs, and return origins. Explicit build options enable expensive optimizations, while routine builds remain local and incremental. [Runtime performance acceptance](prototype-roadmap.md#runtime-performance-acceptance) · [Builds and caching](build-and-cache.md)
