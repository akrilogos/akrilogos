# Prototype Roadmap

## Phase 1 Core Language and Verification Tools

Use Rust to implement lexing, parsing, canonical formatting, and name and type checking. Implement explicit ownership, region-bounded borrows that end at last use, return origins, effect upper bounds, capability origins, and block exit checks. Deliver structured diagnostics, rule IDs, and commands for replaying cases.

This phase is complete when all core syntax cases for the initial version pass, each static rejection rule has both acceptance and rejection cases, and diagnostics are stable for fixed inputs. The verification tool must be able to produce results from a candidate snapshot and replay them. [Core syntax](syntax.md) · [Automated verification](verification.md)

## Phase 2 LLVM Code Generation and Boundaries

Lower checked IR to LLVM IR. Implement target calling conventions, basic module imports, static linking, explicit generic instantiation, and compile-time values. Use the first C ABI boundary to verify target layouts, calling conventions, resource handoffs, and error branches. Cover core operations and exit paths with behavior assertions, and use replayable inputs to compare behavior before and after optimization. Establish cold build and C runtime performance baselines on the first target. [Modules and ABI](modules-and-abi.md)

## Phase 3 Incremental Builds and Automated Verification

Implement layered interfaces, function-level task dependencies, a content-addressed cache, and automatic cache reclamation. Integrate conformance checks, behavior tests, builds, and ABI verification into the same candidate change workflow. Incremental cases verify no-op builds, single-function edits, public signature changes, body-only edits to cross-module generic functions, and layout changes. They also compare artifacts from incremental and full builds. [Builds and caching](build-and-cache.md)

Record compilation performance with a fixed workload and toolchain. Baseline reports include the target, hardware, build options, project size, and cold and warm cache conditions. For cold builds, no-op builds, single-function edits, and signature changes, record elapsed time and the actual number of tasks, along with cache hit rates and long-term storage usage. Report the median and 95th-percentile time for each scenario. Establish baselines on fixed benchmarks before setting a regression budget for each scenario. Build feedback approaching Go's speed is a goal to verify with comparable workloads.

## Runtime Performance Acceptance

For each platform claimed to support the C performance goal, pin a versioned benchmark suite. Cover scalar loops, vectorizable batch computation, contiguous and indirect memory access, cross-module calls, explicit allocation and release, and representative end-to-end workloads. Record regular and release builds separately. Evaluate release builds against the acceptance criteria for each benchmark.

- **Comparable conditions.** Build the C reference with a pinned version of Clang and run both implementations on the same hardware, target ISA, and inputs. Pin algorithms, data layouts, allocation strategies, and the observable semantics of checks, failures, and resources. Align available target features and link-time optimization settings. Use defined behavior in the C reference and verify equivalent results before comparing performance.
- **Measurement.** Use identical warm-up conditions and randomly interleaved paired runs. Report the median paired runtime ratio of Akrilogos to C and its 95% confidence interval. Record the sampling method, binary digests, and replay configuration. Report peak memory and allocation counts separately.
- **Decision criteria.** Each benchmark's median runtime ratio must be at most `1.00`, and the upper bound of its 95% confidence interval must be at most `1.03`. This upper bound rules out results with excessive variability. If the lower bound of the confidence interval exceeds `1.00`, the benchmark fails. Classify inconclusive results as insufficient evidence once the predetermined sampling budget runs out. Report each benchmark separately. A platform meets the goal only after every benchmark passes.
- **Diagnosis.** If performance regresses, compare generated IR, machine code, call counts, and allocation counts. Check whether static constraints are fully erased and whether optimization uses proven aliasing information. When fixing a regression, rerun both behavior cases and runtime benchmarks. [Locality and optimization verification](verification.md#locality-and-optimization-verification)

## Phase 4 Language Extensions for Bootstrapping

The prototype supports enums with scalar or concrete owned resource payloads and exhaustive branching. The standard library uses them to express byte access and read results. Continue extending the user-defined types and standard library interfaces needed to write the frontend. Each extension defines canonical syntax, static rules, interface and cache impacts, diagnostics, and acceptance cases. Use those cases to verify the Rust frontend before bootstrapping.

### Ownership of fields and array elements

Extend places from bindings to field and index projections. Distinct fields of a struct and distinct proven in-bounds array indices denote disjoint storage. An access to an entire aggregate overlaps its projections. When the checker cannot prove that two indices differ, treat those accesses as overlapping. Specify bounds failure before transferring ownership of an element.

Track initialization at the same granularity. A move clears the subplace it reads. Unaffected initialized fields remain available, while an operation that reads or transfers the whole value requires all of its fields to be initialized. Reinitialization restores the moved subplace. A write to an initialized owned field requires its previous value to be consumed. Branches and loops must agree at joins on which subplaces still carry ownership obligations. Check those obligations on return, break, continue, and ordinary scope exit. For task cancellation, record which subplaces were initialized at the suspension point and release each of them exactly once through its declared cleanup operation.

### References in aggregates

Carry loan origins through fields and array elements. Check every origin when an aggregate escapes its current scope. Define a signature bound such as `'a: 'b` to mean that `'a` outlives `'b`. A call must prove each bound using the caller's visible region nesting and bounds before shortening a loan. For named reborrows, keep the source reference restricted for the lifetime of the derived loan, including when that loan is returned or stored in an aggregate.


## Phase 5 Bootstrapping and a Self-Implemented Backend

The Rust compiler builds the Akrilogos bootstrap package. It reads UTF-8 source, maps byte offsets to line and column, and collects tokens and lexical diagnostics. Tests compare both streams with the Rust lexer. An append-only AST arena supports stable node IDs, source spans and ordered child traversal. The next frontend step is to populate it from the token stream with a parser. [Build and comparison instructions](../README.md#bootstrapping-experiment)

Rewrite the frontend and interface serializer in Akrilogos and use the Rust frontend to cross-check conformance cases. Both frontends share a test corpus and align on language versions, acceptance and rejection boundaries, and published interfaces. After the compiler can rebuild itself, gradually introduce a backend implemented in Akrilogos. Verify machine representations, calling conventions, and assembly output before implementing register allocation, debug information, and optimization. The LLVM backend continues to serve as a reference for behavior and performance. Evaluate the Akrilogos backend against the same isolation and C performance acceptance criteria.

## Phase 6 Stabilization

General compile-time evaluation, explicit dictionary passing, and concurrency boundaries enter language versions independently under the same extension acceptance criteria. Before a stable release, finalize the published ABI versioning and symbol policies and freeze the verification contract. Replay conformance cases, compatibility cases, isolation and optimization cases, build feedback benchmarks, and reproducible build cases. Publish performance comparisons against C by target platform.

## Native Memory Control Milestone

Support a freestanding build on an explicitly selected target. Let the program select its entry point and linker section placement. Define how compiler-generated helper calls such as `memcpy` are supplied in a build that links without libc startup code or C adapters. [Native memory operations](language-core.md#native-memory-operations-extension)

Demonstrate the capability on one documented target with two programs written in Akrilogos.

- Implement an arena allocator over caller-supplied storage. Verify object layout, allocation alignment, and exhaustion, and check that the allocator only uses the supplied region for allocation.
- Implement a minimal memory-mapped I/O driver. Exercise it on hardware or an emulator and inspect the optimized machine code for the specified access width and ordering, including any required barriers.

## Native Thread Safety

The native thread interface passes a `u32` or a system-allocated `ByteBuffer` in each direction. Scoped calls support disjoint mutable `u32` borrows and shared atomic, mutex, or channel handles. The compiler checks each entry signature and effect set. Ownership and borrowing govern access to handles and scoped arguments. [Thread interface](../stdlib/README.md#stdthread)

1. Generalize ownership transfer to typed entries and results. Check transfer eligibility through nested types and specify where native resources may be released.
2. Generalize shared access, mutex payloads, and channel messages. Define separate endpoint ownership and channel closure.
3. Generalize scoped calls to captured borrows and multiple workers. Check shared and exclusive captures against the parent and other live workers, including across early exits.

## Async Tasks and Coroutines

The native task driver handles cooperative yields and monotonic timers. Task frames use independent allocations and release constructed children on cancellation. Step results have named types, and the compiler supports nested awaits, local borrows across suspension, coroutine resume inputs and two-future combinations. [Task syntax and current semantics](syntax.md#async-functions-and-coroutines)

1. Expose a polling context and wake registration to libraries. Add a ready queue, nonblocking I/O and channels, and test notifications arriving during a poll, duplicate notifications and shutdown.
2. Add transferable task handles with exclusive advancement, type erasure, containers and user-defined futures. Define task signatures with captured lifetimes and owned values, including cleanup of partially initialized resources.
3. Add async blocks and closures, coroutine expressions with captures, iterator adapters, asynchronous streams and general-purpose composition over transferable handles.
4. Define spawn, join handles, structured task scopes, blocking work offload, backpressure, fairness and cross-thread transfer. Test concurrent completion and cancellation.
5. Extend frame layout to reuse slots with disjoint live ranges and expose suspension state to debuggers. The task benchmark compares a fixed-depth workload with a C state machine and reports the paired runtime ratio, frame layouts and native stack usage.
