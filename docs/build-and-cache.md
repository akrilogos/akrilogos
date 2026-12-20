# Builds and Caching

Modules are the unit of name resolution and interface publication. Functions are the unit of incremental checking and code generation. The build system records the dependencies each task actually reads and propagates changes through the dependency graph. Name resolution records the namespace and the result of each lookup, including lookups for missing names. Measurements for cold builds, no-op builds, and local edits are described in the [prototype roadmap](prototype-roadmap.md).

## Current Compiler

`ak check`, `ak build`, and `ak run` use incremental compilation by default. Pass `--no-incremental` to bypass the cache. Packages store their cache under `target/ak-incremental`. Standalone sources use `$XDG_CACHE_HOME/akrilogos/incremental` or `~/.cache/akrilogos/incremental` on Unix and `%LOCALAPPDATA%/akrilogos/incremental` on Windows.

## Runtime benchmark reporting

`python3 benchmarks/run.py` reports per-implementation median runtimes and the median of paired Akrilogos-to-Rust timing ratios. Each paired ratio uses timings from the same sample and workload. The displayed 95% interval is the percentile interval from 10,000 bootstrap resamples of those paired ratios, with a deterministic random seed derived from `--seed` and the workload number. This keeps the interval reproducible for identical measurements.

The default of 12 samples is intended for exploration. It is too small to support a release performance claim or the acceptance criteria in the [roadmap](prototype-roadmap.md#runtime-performance-acceptance). Use a pinned host, toolchain, target, and sampling plan, retain the raw per-sample values, and use enough samples to assess variability. The runner currently prints summary statistics and does not persist raw samples, so release reports should be collected by a separate measurement harness or an explicit extension to the runner. The interval describes sampling variability for these measurements. It does not account for host drift, compiler-version changes, or benchmark selection.

Standalone checks and `--emit-llvm` builds can verify a cached source-file list and its content hashes before loading the project. An exact match reuses the successful check or assembled LLVM IR directly. Changed inputs fall through to ordinary source loading and compilation. Files between 4 KiB and 256 KiB can also reuse a successful parse when their source bytes and diagnostic file number match. Projects with at least 4 KiB of source can reuse a successful check or assembled LLVM IR when the complete source snapshot matches. The cache keeps one parse per module, one successful check per project, and one assembled IR artifact per compile mode.

After edits, functions with at least 128 tokens or 4 KiB of token text can reuse successful checks and LLVM IR fragments by function content and recorded dependencies. Module and declaration identities let unchanged functions retain their results when unrelated modules or declarations shift position. Each [generic instance](language-core.md#compile-time-values-and-monomorphization) has a separate entry keyed by its retained type arguments and compile-time values. Struct and enum arguments carry their defining module and nominal identity. A generic caller records the callee's type erasure decisions. Trait users depend on the method signatures and the set of implementation targets and bounds. Changing a method body alone leaves that contract intact. Changing the selected implementation or an instantiated field layout invalidates generated fragments that use it. The target triple participates in both whole-project and generated function IR keys, including when two targets use identical standard library source files. Smaller functions are checked and lowered directly when the project snapshot changes. The compiler assembles the resulting fragments in the same order as a full build.

Pass `ak check --explain-incremental` to see which functions the checker reran or reused. The trace goes to stderr and can be used with `--json`. A stale function entry names the first recorded dependency whose fingerprint changed. A matching project snapshot reports a project check hit because the checker skips the function lookups.

On GNU/Linux, builds using Clang and GNU ld can also reuse a finished executable when the source contents, Clang driver recipe, and linker inputs match. The build records selected linker inputs and unsuccessful library search paths so a newly installed library can invalidate the result. A hit skips source parsing, checking, code generation, and linking after the Clang driver probe. This path covers eligible host builds with no C inputs or native adapters, including static builds that have no external linker inputs. Other builds use the object cache for unchanged LLVM IR when supported. Host builds can reuse bundled C adapter objects individually when their Clang driver and preprocessed source match. Clang compiles the remaining C inputs and links the executable. Use `ak build --timings` or `ak run --timings` to see which phases ran and how long they took.

Each cache directory holds up to 64 MiB of committed entries and at most 2,048 entries. Successful lookups refresh recency, and publication evicts the least recently used entries first. A file lock serializes publication and eviction. Readers verify each entry's digest, and a missing or damaged entry is recomputed as needed.

## Invalidation Rules

| Change | Work to recompute |
| --- | --- |
| Ordinary function body | Check the function and regenerate its code. Update linked artifacts if the input machine code changes |
| Source interface entry, including an effect upper bound, capability permission, or return origin | Recheck tasks that read the entry. Recompute affected exports and continue propagating changes if their fingerprints change |
| Layout entry | Regenerate functions or instances that read the layout. Tasks that use the layout to make semantic decisions also record this dependency |
| Instantiable definition | Check the definition and rebuild instances that reference it. Invalidate type checking at call sites when the source interface changes |
| Published ABI manifest or exported implementation | Reverify affected published ABI entries and boundary cases |

Global cross-module optimization is off by default. When optimizations such as cross-module inlining are explicitly enabled, optimization tasks record the function bodies, contracts, and aliasing facts they actually read. Aliasing information derived from exclusive borrows applies only to the scopes and paths for which it has been proven. Build modes may change the generated machine code. The same language contract determines static acceptance and observable semantics across modes. Optimizations must preserve observable divergence and use backend progress assumptions only where termination information has been proven. Whenever dependencies cannot be determined precisely, recompute all potentially affected tasks.

## Artifacts and Keys

The cache index derives keys from canonicalized task inputs so repeated work can be skipped. Artifacts are addressed by content digest. The index records task keys, dependencies, and corresponding artifact digests. Each task category has its own keys. Before reusing an existing record, check its dependency fingerprints and lookup results against the current snapshot.

- **Source snapshots and parsing.** Use source bytes, the syntax version, and the parser version. Parsing produces function node fingerprints and source location maps. Edits that only change locations can reuse downstream semantic results.
- **Function checking.** Use the function AST fingerprint, checker version, semantic and diagnostic options, and fingerprints of interface entries read. Reusable diagnostic locations are relative to function nodes and are mapped to the current source snapshot when reported.
- **Machine code and generic instances.** Use the checked IR or the fingerprint of the instantiable definition, the instance's types and compile-time values, the layout and internal symbol information read, the target platform and ABI, the backend implementation version, and code generation options. When debug information is enabled, include the current source map used to generate it.
- **Linking.** Use the ordered digests of object files and libraries, the linker and its version, the target ABI, and linker arguments.
- **Published ABI verification.** Use the publication manifest, release baseline, artifact digests of exported implementations, boundary cases, and verification tool versions.

Changes to the cache format use a new namespace. The build writes artifacts to a temporary location, verifies their digests, publishes them atomically, and then commits the index. Concurrent executions of the same task can reuse a published digest. Failed tasks retain only diagnostics with identifiable locations, and temporary artifacts must never be reused as successful results.

## Automatic Cache Reclamation

Active builds hold leases on artifacts. Workspaces, project lockfiles, and recent build results can serve as roots for reclamation. When a capacity or retention threshold is reached, retain artifacts reachable from those roots and reclaim unreferenced objects. Coordinate reclamation with publication to protect inputs to active tasks and artifacts still being published. Diagnostic commands should report storage usage, roots, and reasons for reclamation.

## Reproducible Builds

With source, dependencies, toolchain, target, options, and declared environment inputs pinned, canonical IR, object files, and final linked artifacts must be byte-for-byte identical. The build configuration explicitly fixes toolchain random seeds, time inputs, and path mappings. Debug information and build identifiers use stable encodings. Acceptance cases build from empty caches in two independent build directories and compare digests. They also check that artifacts from a warm cache match the cold build results.
