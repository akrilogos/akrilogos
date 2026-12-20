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

A public trait is imported by name, for example `use api::Measure;`. A method is called through that trait's name. The compiler checks implementation coherence across the loaded project. An `impl` needs no separate import. Method signatures, generic bounds, compile-time parameters, return origins and effects participate in the contract. Concrete implementations are selected by nominal type identity, so two modules can each implement the same trait for their own `Point` type. The resulting call targets an internal function. The compiler exports no trait object ABI.

The current prototype's public enum interfaces include all variants and their ordered field types. Adding a variant requires dependents to update exhaustive matches. Changing the number, type, or order of payload fields affects constructors and patterns.

## Layout Interface

The layout interface records the target information needed for code generation, including size, alignment, field offsets, enum tags, machine representations of parameters and results, calling conventions, and linker symbols. The compiler may adjust the layout of ordinary public types. A change in the fingerprint rebuilds machine code that uses the affected layout entries.

Opaque types cross module boundaries only through handles or pointers with fully defined layouts. The defining module knows the object's size and internal fields. External layouts require explicit representation attributes such as the extension's `repr(c)`, with alignment, field offsets, and calling conventions specified for the target platform.

Native code in the prototype represents a payload-free enum with a 32-bit tag. If the largest variant has one field, the tag is followed by one 64-bit payload slot. For larger variants, the tag is followed by an aligned array of 64-bit slots sized to the largest variant’s field count. Fields occupy slots in declaration order. Tags are numbered from zero in variant declaration order. Reordering variants causes code that depends on the layout to be regenerated with the program. C imports use the types specified in the next section.

Akrilogos [slices](slices.md) expose element type, permission and lifetime in their signatures. On supported 64-bit targets, shared and exclusive slice parameters and results pass by value as a `{ ptr, i32 }` aggregate using LLVM's default calling convention. The count is the number of elements. C imports accept only `&mut [u8]` among slice types and expand it into a pointer and a byte count. They cannot return views. [Mutable byte views](mutable-byte-views.md#native-lowering)

## Native I/O and linking

The compiler selects [platform modules](../stdlib/sys/) for the requested target before checking imports. Only bundled modules may import `std::_*` or declare `extern "builtin"`, `extern "system"` and `extern "system-vararg"` functions. Ordinary programs use the typed standard library API with its ownership and effect checks. The internal primitives cover memory access, callbacks, locks and operating system calls. A system variadic declaration gives its last argument a concrete type for checking and lowers it as a variadic argument for the platform ABI.

| Target | Platform interface | Executable with no C inputs, imports, adapters or extra libraries |
| --- | --- | --- |
| Linux x86-64 | `syscall` with the call number in RAX and up to six arguments in RDI, RSI, RDX, R10, R8 and R9 | Static ELF with a compiler-provided `_start` |
| Linux arm64 | `svc #0` with the call number in X8 and up to six arguments in X0 through X5 | Static ELF with a compiler-provided `_start` |
| Windows x86-64 GNU | Win32 functions using the Win64 ABI | Compiler-provided `mainCRTStartup`, Kernel32 and Winsock for sockets |
| macOS x86-64 and arm64 | libSystem functions using the Darwin ABI | Normal system startup and libSystem |

`wasm32-unknown-unknown` is a freestanding sandbox target. Its `.wasm` output exports `main` and has no start function, WASI imports, or operating-system capabilities. The host is responsible for calling the export. Programs that need native C imports, standard I/O, filesystem, networking, threads, or system libraries must use a native target. LLVM lowering and `usize` use the target's 32-bit pointer width.

Linux wrappers interpret negative kernel errors directly. The other platforms translate system errors before the shared stream and filesystem code constructs result values. On normal return from the program entry point, pending stdout bytes get a final flush attempt. Programs that need to report a flush error should check it explicitly.

The Linux and Windows standalone link supplies `memcpy`, `memmove` and `memset` for calls LLVM can introduce. On Windows the standalone entry code also supplies the stack probe used for large local buffers. Mixed builds use normal system startup and linking. The optional [HTTP/2 and HTTP/3 client](../stdlib/README.md#multiplexed-https-client) links libcurl when its calls are reachable. `ak build --emit-llvm` emits a module with its target triple and leaves executable startup and memory helper symbols to the final link. Use `ak build --target aarch64-unknown-linux-gnu --emit-llvm examples/hello.ak -o hello.ll` to inspect the arm64 lowering.

## C Imports

On Linux and macOS x86-64 or arm64 and Windows x86-64 GNU, the prototype uses the target's C calling convention. Akrilogos `u32`, `u64`, and `usize` correspond to C `uint32_t`, `uint64_t`, and `size_t`, respectively. Akrilogos `f32` and `f64` correspond to C `float` and `double`. An Akrilogos return type of `unit` corresponds to C `void`. An `&'r u8` corresponds to `const uint8_t *`, with one readable byte guaranteed for the duration of the call.

Binding authors must match the C declaration to the target symbol's actual signature. The C implementation or adapter may read only the promised object range, must honor the shared borrow's read-only permission, and must stop using the pointer when it returns. The declared upper bound on effects must cover the implementation's behavior. Akrilogos checks the caller's types, borrows, and effects and requires an explicit `unsafe { expr }` around raw C calls. Native integration tests verify the calling convention and data transfer on both sides. [C import syntax](syntax.md#c-imports)

| Additional source parameter | C arguments in declaration order |
| --- | --- |
| `Str` | `const uint8_t *data, size_t len` in UTF-8 bytes, without a guaranteed terminator |
| `&'r mut [u8]` | `uint8_t *data, uint32_t len` covering initialized bytes, possibly null when empty |
| `&'r mut u32`, `&'r mut u64` | `uint32_t *`, `uint64_t *` for one initialized writable integer |
| `own Native[Tag]` | `T *` transferred to C. A result transfers ownership to the caller. |
| `&'r Native[Tag]`, `&'r mut Native[Tag]` | `const T *`, `T *` borrowed for the call. The adapter receives the handle directly. |
| `CBufferCallback` | `uint32_t (*)(uint8_t *, uint32_t, uint32_t, uint64_t)` |

Each handle tag is a single identifier. Choose a library-specific spelling. Equal spellings across modules denote the same tag. The C adapter defines the corresponding struct, its allocation, configuration and cleanup. Every exit must explicitly consume or transfer each owner, including a failed constructor's null handle. Provide a null-safe destructor and unwind partial initialization inside C. Handles have no implicit Send or Sync capability. For dependent native objects, one owner can enforce shutdown order. Keep raw declarations private and expose checked wrappers.

For paths, reject embedded NUL and copy into terminated storage before calling a C string API. Copy borrowed input into owned storage if the library keeps it after return. Byte views can start at any byte boundary. For fixed-size records, divide the byte length by the record size and check the returned count against that capacity. Use aligned storage when required. Pass the count and status separately.

Use `&process` for a synchronous function with signature `fn process['r](data: &'r mut [u8], argument: u32, context: u64) -> u32` and no effects. C may retain the function address for the lifetime of the loaded code. Each invocation supplies exclusive initialized storage for that call, its byte length, an adapter-defined argument and a context value. Concurrent calls require disjoint buffers. The adapter defines the return convention and owns any shared state. Stop and join callbacks before releasing that state. The checker excludes declared effects such as allocation, blocking, synchronization and foreign calls. It cannot prove execution deadlines or bound recursion.

Standard library adapters bundled with the compiler can pass `Allocator`, `ByteBuffer` and other shared resources through private C declarations. Native code represents owned values as opaque pointers. A resource borrow passes the address of the slot that holds the owned value. The adapter stops accessing the slot before the call ends and updates the handle in the slot only through an exclusive borrow. Private adapters can also pass `uint32_t *` through `&'r mut u32` to write out a byte position or count during the call. [Standard library interfaces](../stdlib/README.md#stdbytes)

Collection adapters also use opaque resource handles. The compiler checks the collection's type arguments. The C adapter receives fixed-width scalar representations and can write out elements through `&'r mut u64`. [Collection interfaces](../stdlib/README.md#stdcollections)

After importing `std::io`, the native `main` entry point may declare at most one each of `own Stdin`, `own Stdout`, and `own Stderr` and return `unit` or `u32`. Native startup code passes the corresponding standard stream handles to the entry point. A shared borrow grants I/O permission for the corresponding stream, and reads and writes remain subject to effect checking. Ordinary rules for consuming owned resources apply to the handles. [Standard stream interfaces](../stdlib/README.md#stdio)

### Private runtime pointer contracts

Every slot passed by reference is aligned and initialized for one handle or scalar of its declared C type. An empty resource has an initialized slot containing a null handle. An exclusive slot may be updated during the call. Ordinary adapters do not retain slot addresses. The scoped thread and mutex callbacks below borrow caller storage under explicit duration rules.

| Boundary | Valid storage and lifetime | Transfer and failure |
| --- | --- | --- |
| ByteBuffer queries, range readers and writers | A nonempty handle addresses one allocation with a header and a byte array of `capacity` bytes. Only `[0, length)` is initialized for reads. Range operations check against `length`. Writable scalar outputs require room for one value of the declared type and are used only during the call. | Growth updates the exclusive slot on allocation success and keeps its contents on allocation failure. The buffer retains a copy of the allocator callbacks. By-value release consumes the handle and calls its saved release callback if nonempty. |
| `view_bytes_mut`, `ak_std_byte_data` | The returned pointer borrows the initialized byte prefix. A zero-length mutable view may contain null. The caller holds the appropriate permission and keeps the buffer alive, at the same address, through the last access. | The caller still owns the allocation. A view grants no permission to grow, clear, transfer or release the buffer while the loan is live. |
| `ak_std_reserve_byte_tail`, `ak_std_commit_byte_tail`, `ak_std_append_raw` | A successful reservation exposes exactly the requested writable tail. Write the committed prefix before committing and finish using the returned pointer before invalidating the allocation. A raw append source must supply `count` initialized readable bytes disjoint from the destination allocation. Zero-length append needs no byte storage. | Reservation failure gives a null pointer and leaves the original buffer owned by its slot. A successful reservation may move the allocation while preserving the logical length. Commit publishes the initialized prefix and transfers no allocation. |
| Task allocator and frame constructor | A non-null allocator descriptor and its callbacks stay valid until all frames allocated through it are freed. An allocation callback returns aligned storage of at least the requested size or null. The constructor initializes the state, allocator, argument fields and tracked child slots before publishing the frame. | Allocation failure publishes no frame and takes the enclosing failure return. The caller discharges live language resource obligations. Successful construction gives the generated task owner the frame. Drop cancels live children before returning the frame to its original allocator. |
| Task clock and wake pointer | The clock descriptor remains valid through all operations using it. A non-null wake pointer addresses one initialized, writable, aligned `uint64_t` valid during the poll or runtime call. The runtime may lower its deadline value and does not retain the slot. | The clock and wake slot remain caller-owned. The frame keeps pending deadlines as values. |
| Thread start, join and detach | Start reads initialized handle and allocator slots. Buffer start also requires an exclusive input slot. Join uses caller output storage through the call. Buffer join requires an initialized destination handle so it can release the previous value on success. | Successful buffer start clears the input and transfers its allocation to the worker. Start failure leaves the input and existing handle untouched. Join consumes the handle. Detach clears it on success and keeps it on failure. The record and any unclaimed buffer are released by their final owner. |
| Scoped thread and synchronization callbacks | Scalar workers require distinct writable `uint32_t` objects. Shared synchronization slots stay valid through both callbacks and the native join. Mutex callbacks borrow the protected scalar while locked. No callback may retain these borrowed pointers beyond its invocation. | Start failure runs neither callback. The runtime joins before returning, including when a callback returns early. A scoped join failure after start aborts. Synchronization owners release only after all users and waiters have exited. |

The thread record and synchronization resource ownership rules, including errors and ordering, are defined in [Native concurrency](native-concurrency.md#thread-ownership-and-cleanup).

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
