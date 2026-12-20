# Design Documents

[入门指南 Markdown 版](guide-zh.md)

- [Design overview](overview.md) defines the core principles and trade-offs.
- [Core syntax](syntax.md) defines the lexical rules, EBNF, and examples for the initial target subset.
- [Core language model](language-core.md) defines values, resources, borrowing, effects, generics, and compile-time arguments.
- [Modules and ABI](modules-and-abi.md) defines module interfaces, cross-module generic definitions, and the published ABI.
- [Builds and caching](build-and-cache.md) defines incremental dependencies, cached artifacts, and reproducible builds.
- [Automated verification](verification.md) defines machine-readable diagnostics, conformance cases, and the workflow for verifying changes.
- [Prototype roadmap](prototype-roadmap.md) defines the delivery criteria for each phase, benchmarks for build feedback, and criteria for runtime performance against C.
- [Mutable byte views](mutable-byte-views.md) covers indexed access to borrowed buffers, checked splits into disjoint ranges, and the native benchmark.
- [Slices](slices.md) covers generic contiguous views, element indexing, sub-slicing, checked disjoint splits, and batch operations.

## Document Status

The rules in these documents serve as the design baseline. Items explicitly marked as extensions describe future directions, and declaration syntax in extension sections appears in illustrative snippets. The core EBNF for the initial version is in [Core syntax](syntax.md). Each static rejection rule should have a stable ID and at least one pair of acceptance and rejection cases. Rule changes must update the semantics, examples, diagnostics, and associated verification cases together. [Automated verification](verification.md)
