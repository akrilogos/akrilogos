# Modules and ABI

The module system uses three interface layers. Each has its own canonical serialization and fingerprints. Dependents record only the entries they actually use. Extension declaration snippets in this document illustrate contracts. See the core EBNF for the initial version. [Core syntax](syntax.md)

## Source Interface

Other modules can access exported items only through explicit imports. Name resolution, type checking, borrow checking, and effect checking read the source interface for these items. The source interface exposes the following information.

- Public types, visible members, constants, and generic constraints.
- Complete function signatures, lifetime parameters, compile-time parameters, and resource release and ownership contracts.
- The `from` lists for returned borrows, upper bounds on external effects, and parameters that carry capabilities with their associated permissions.

Module-private state resides in explicitly owned instances. Loading a module only establishes visibility for names and interfaces. Changes to ordinary function bodies leave the source interface intact. Expanding effects or changing return origins or capability permissions changes the source interface fingerprint and triggers rechecks of the corresponding dependents. Canonical serialization ignores whitespace, source locations, and declaration reorderings without semantic impact. Parameter order, layout-relevant field order, and any other semantically significant ordering must be preserved.

### Cross-Module Generic Definitions

The source interface publishes generic signatures and uses stable definition IDs to locate separately published instantiable definitions. The checker reads the source interface when checking callers' signatures. Instance generation also reads the checked generic body and digests of its direct dependencies. A changed definition fingerprint invalidates only instances that use it and artifacts that actually depend on those instances. If a generic body calls an ordinary private function, instances reference it through a stable internal symbol. The instantiable definition supplies the symbol and any required linking metadata. [Builds and caching](build-and-cache.md)

The current prototype's public enum interfaces include all variants and their ordered field types. Adding a variant requires dependents to update exhaustive matches. Changing the number, type, or order of payload fields affects constructors and patterns.

## Layout Interface

The layout interface records the target information needed for code generation, including size, alignment, field offsets, enum tags, machine representations of parameters and results, calling conventions, and linker symbols. The compiler may adjust the layout of ordinary public types. A change in the fingerprint rebuilds machine code that uses the affected layout entries.

Opaque types cross module boundaries only through handles or pointers with fully defined layouts. The defining module knows the object's size and internal fields. External layouts require explicit representation attributes such as the extension's `repr(c)`, with alignment, field offsets, and calling conventions specified for the target platform.

Native code in the prototype represents a payload-free enum with a 32-bit tag. If the largest variant has one field, the tag is followed by one 64-bit payload slot. For larger variants, the tag is followed by an aligned array of 64-bit slots sized to the largest variant’s field count. Fields occupy slots in declaration order. Tags are numbered from zero in variant declaration order. Reordering variants causes code that depends on the layout to be regenerated with the program. C imports use the types specified in the next section.

An Akrilogos parameter of type `&'r mut [u8]` exposes exclusive permission and lifetime `'r` in its source signature. On Linux x86-64 or arm64, its layout entry is a pointer and a `u32` count passed by value as a `{ ptr, i32 }` aggregate using LLVM's default calling convention. C imports cannot declare view parameters or results. [Mutable byte views](mutable-byte-views.md#native-lowering)

## C Imports

On 64-bit Linux x86-64 or arm64 and macOS x86-64 or arm64, the prototype uses the target's C calling convention. Akrilogos `u32`, `u64`, and `usize` correspond to C `uint32_t`, `uint64_t`, and `size_t`, respectively. Akrilogos `f32` and `f64` correspond to C `float` and `double`. An Akrilogos return type of `unit` corresponds to C `void`. An `&'r u8` corresponds to `const uint8_t *`, with one readable byte guaranteed for the duration of the call.

Binding authors must match the C declaration to the target symbol's actual signature. The C implementation or adapter may read only the promised object range, must honor the shared borrow's read-only permission, and must stop using the pointer when it returns. The declared upper bound on effects must cover the implementation's behavior. Akrilogos checks the caller's types, borrows, and effects and requires an explicit `unsafe { expr }` around raw C calls. Native integration tests verify the calling convention and data transfer on both sides. [C import syntax](syntax.md#c-imports)

Standard library adapters bundled with the compiler can pass `Allocator`, `ByteBuffer`, `File`, and standard stream resources through private C declarations. Native code represents owned values as opaque pointers. A resource borrow passes the address of the slot that holds the owned value. The adapter stops accessing the slot before the call ends and updates the handle in the slot only through an exclusive borrow. Private adapters can also pass `uint32_t *` through `&'r mut u32` to write out a byte position or count during the call. [Standard library interfaces](../stdlib/README.md#stdbytes)

Collection adapters also use opaque resource handles. The compiler checks the collection's type arguments. The C adapter receives fixed-width scalar representations and can write out elements through `&'r mut u64`. [Collection interfaces](../stdlib/README.md#stdcollections)

After importing `std::io`, the native `main` entry point may declare at most one each of `own Stdin`, `own Stdout`, and `own Stderr` and return `unit` or `u32`. Native startup code passes the corresponding standard stream handles to the entry point. A shared borrow grants I/O permission for the corresponding stream, and reads and writes remain subject to effect checking. Ordinary rules for consuming owned resources apply to the handles. [Standard stream interfaces](../stdlib/README.md#stdio)

## Published ABI

Only explicitly published ABI export symbols carry a cross-version binary compatibility guarantee within their declared scope. The publication manifest must freeze the target platform, calling convention, symbols, parameter and result layouts, error codes, ownership, foreign borrow durations, threading rules, effect upper bounds, and capability origins. Release cases within the same ABI version must pass compatibility checks. Breaking changes require a new version and corresponding symbols. Ordinary source interfaces have independent fingerprints.

A publication manifest describes the following C boundary example. Both functions use the target's C ABI and represent handles as fixed-width `uint64_t` values.

```c
#include <stddef.h>
#include <stdint.h>

int32_t ak_v1_open(uint64_t fs, const uint8_t *path, size_t len, uint64_t *out_handle);
void ak_v1_close(uint64_t handle);
```

- The platform entry point explicitly grants the filesystem capability `fs`, which the caller retains during the call. The bridge accesses files within the scope of that capability.
- `path` points to `len` bytes of UTF-8 valid for the duration of the call. `out_handle` points to a writable `uint64_t` valid for the same call. The manifest requires the two memory regions to be disjoint. The bridge limits foreign borrows to the current call.
- Return code `0` indicates success, and the caller receives the nonzero handle written to the output slot. Return code `1` indicates an invalid path, and `2` indicates failure to open the resource. On failure, the output slot retains its original value, and the bridge is responsible for releasing any resources it acquired.
- The caller must call `ak_v1_close` exactly once on the thread that acquired the handle. Closing consumes the handle. Akrilogos expresses the same obligation with an `own` resource, and C callers follow the contract in the publication manifest.

Foreign code, raw pointers, and unchecked memory access enter the safe core through explicit capabilities and wrappers. A wrapper declares the effects the foreign code may produce and the resources it may access. Callers rely on that contract. The wrapper converts foreign failures into explicit returns and forbids exception unwinding or nonlocal jumps across safe functions. The compiler checks layouts and signatures that can be compared statically. ABI cases verify the contract between foreign implementations and their callers. [Automated verification](verification.md)
