# Core Language Model

## Types and Values

Functions, types, value bindings, and lifetimes resolve in their respective namespaces. A local binding comes into scope after its initializer finishes. A lifetime name is valid within its declared scope. Visible declarations in the same namespace must have distinct names.

An expression's type must match the type of its declaration, assignment target, parameter, or return value, as applicable. A local binding declared with `let` or `var` can omit its type annotation. The compiler then infers the binding's type from its initializer, including ownership and reference lifetimes. A suffixless integer literal uses the expected unsigned integer type when available and defaults to `u32` otherwise. In a scalar `if` expression without an outer expected type, a branch with a known type can provide the type for the other branch. Function parameters and `let` bindings cannot be reassigned, while `var` bindings can. Arguments are evaluated from left to right. Assignment evaluates the right-hand side before writing to the left-hand side. Every path that can exit a function must explicitly return a value matching its signature. Static type or control flow mismatches cause rejection. [Core syntax](syntax.md) · [Rule IDs](verification.md#diagnostic-contract)

Plain types include `unit`, `bool`, unsigned integers, and the IEEE 754 floating-point types `f32` and `f64`. The compilation environment can supply fixed versions of primitives and named types. Library interfaces declare resource types and their consumption contracts. Plain scalars, other copyable values, and shared references can be read by name. A copied reference preserves its permissions and lifetime. Named operations implement arithmetic, conversions, and comparisons. Each operation defines its inputs, outputs, and failure semantics.

A string literal has type `Str` and refers to immutable UTF-8 bytes stored for the lifetime of the program. Evaluating it requires no effects or runtime allocation. A `Str` value can be bound, copied, borrowed, passed to a function, or returned. Its length counts bytes, including any embedded NUL bytes.

## Local State and Effects

A function can access state from its parameters, local state created by the current call, and visible immutable constants. A shared borrow permits reads of reachable ordinary memory only. An exclusive borrow permits modification of its target, and an owned value gives control over its resource. These permissions govern state access. Safe functions cannot directly access mutable global state, thread-local state, the process environment, or hidden shared caches. To preserve state across calls, the caller holds it and passes it explicitly. Direct access to mutable global state or environment inputs triggers `E002`.

`effects(…)` declares an upper bound on the external effects a function may produce. Effects of primitives in the body and all declared effects of each callee must be included in the current function's declaration. Checking a call reads the direct callee's signature. Recursive calls use the declared upper bound, and generic instances use the fixed upper bound of their declaration. Type permissions express access to ordinary local memory and borrowed targets. The effect list records the following boundary operations.

| Effect | Operations covered |
| --- | --- |
| `allocate` | Obtain dynamic storage from an explicitly supplied allocator |
| `block` | Wait for external operations, synchronization events, or tasks |
| `foreign` | Enter external code whose function body the compiler cannot check |
| `io` | Interact with external resources such as files, networks, and devices |
| `nondeterministic` | Read a clock, an external random source, or other inputs that cannot be replayed from parameters and explicitly passed state |
| `release` | Release a resource or return dynamic storage |
| `spawn`, `sync` | Create native threads or child processes, observe completion, and wait for them |

An operation can have multiple effects. For example, waiting to read a file through a foreign interface can declare `block`, `foreign`, `io`, and `nondeterministic` together. Concurrent operations in extensions are subject to the same upper-bound checks.

Effect declarations constrain what a call may do. Performing an external operation also requires holding the necessary named capability or resource. Integers, addresses, and ordinary values cannot construct these types. Capabilities are granted explicitly at the runtime entry point, passed by the caller, or derived through constrained primitives. A primitive's interface specifies the parameters that carry its required capabilities and the associated access permissions. Missing effects, unknown entries, or noncanonical declarations trigger `E001`. Failure to provide a capability that satisfies the contract, or use of a capability with an invalid origin, triggers `E002`. [Diagnostic contract](verification.md#diagnostic-contract) · [Published ABI](modules-and-abi.md#published-abi)

## Values, Ownership, and Release

`own T` denotes ownership of a resource of type `T` and carries sole responsibility for releasing it. `move(binding)` takes the entire owned value and clears the original binding. Initialization, assignment, passing by value, and returning can only use expressions that produce owned values, such as `move(binding)` or a factory call that returns `own T`. A library interface declares the type of a resource's payload and its release contract.

- Reading a moved-out value or trying to copy an owned value triggers `O001`.
- Before reassigning a `var` that owns a resource, explicitly move out or release the old resource. Writing to a binding that still holds a resource triggers `O002`. Whether the assignment is permitted depends on the binding's state at the time of the write.
- Release is performed by a function that takes `own T` and declares a consumption contract. For example, call `dispose_buffer(move(buffer))` to return a buffer. An ordinary function that receives a resource assumes responsibility for it as well. A library primitive with the resource's contract performs the final release. Library operations that allocate take an allocator as a parameter. If a returned resource depends on the allocator's storage lifetime, the interface must express that dependency. The initial version allows returning only owned resources that can independently hold the state needed for release.
- For every `return`, `break`, `continue`, and normal block exit, check the owned values that actually go out of scope on that edge. A loop also exits the previous iteration's body before starting the next one. Still holding a resource triggers `O003`. At branch joins and loop back edges, owned bindings that remain in scope must agree on whether they hold a resource. A mismatch triggers `O004`. Checks use the edges reachable from the control flow graph's entry. Both the true and false branches of a condition are checked. Loops use a finite dataflow state.

Resource failure paths in the initial version follow explicit control flow, and hidden exception unwinding is a forbidden control transfer. Scope exit relinquishes local storage and borrow permissions. The task extension also releases scoped task frames through the allocator supplied at construction, covered by the enclosing function’s `release` effect. Explicit consumption operations release resources. If an extended release interface can fail while leaving the resource valid, the failure branch must return the owned value, and the caller remains responsible for releasing it. Error and success branches follow the same resource rules. Simple failure paths can use `bool` and explicit branching. Enum variants can carry scalar fields and concrete owned resources. Exhaustive `match` arms bind the fields in declaration order and take ownership of the resources in the selected variant. [Enum syntax](syntax.md#enums-and-exhaustive-branching)

This example uses the library interface `dispose_buffer(buffer: own Buffer) -> unit effects(release)`. The owned buffer carries the allocator state needed to return its storage. Removing the release operation triggers `O002` at the assignment. Keeping the operation while omitting the function's effect declaration triggers `E001` at the call.

```ak
fn replace_buffer(old: own Buffer, replacement: own Buffer) -> own Buffer effects(release) {
    var current: own Buffer = move(old);
    dispose_buffer(move(current));
    current = move(replacement);
    return move(current);
}
```

## Borrowing and Lifetimes

`&'r T` is a read-only borrow, and `&'r mut T` is an exclusive mutable borrow. `region 'r { … }` introduces an explicit lexical lifetime. Use `borrow['r](binding)` or `borrow_mut['r](binding)` to create a borrow. The `binding` must be initialized when borrowed, must be declared before entering the region, and must have storage that spans the entire region. Supported plain values, including scalar type parameters bounded by `Copy`, and the payloads of owned resources can be borrowed. User enum values and thread entry values cannot be borrowed. The reference type specifies the lifetime and target type. Mutable borrowing requires the source binding to be declared with `var`. Named reborrowing is an extension.

- An object can have multiple simultaneous shared borrows or at most one exclusive borrow. While a shared borrow is active, shared permissions allow reads. Overwriting, moving, or releasing the object through another path is forbidden. While an exclusive borrow is active, only the exclusive reference can access the target. Conflicts trigger `B002`.
- `*ref` explicitly reads the borrowed target, and `*ref = expr` explicitly writes it. Both operations require a plain, copyable target type. Writing also requires exclusive permission. `*ref` cannot transfer a resource payload. An exclusive reference can be transferred within the same lifetime with `move(ref)`, which clears the original binding. Using the cleared exclusive reference again triggers `B002`. In the initial version, an exclusive reference binding is initialized only once.
- A reference created in a local region can only be stored in a binding declared in that region or passed to a function that accepts the same lifetime argument. References with a parameter lifetime can be stored in bindings local to the current call. Reference origins and lifetimes must be verifiable. Missing lifetimes, references that outlive their scope, and unsupported escapes trigger `B001`.
- A borrow starts when the creation operation runs. The region bounds its lifetime, and its permissions end earlier when no remaining control flow path may use a reference to that borrow. Copies, moves, and references returned through `from` carry the borrow with them. Reference arguments remain in use through the call, including while subsequent arguments are evaluated. The checker merges possible origins at joins and accounts for later loop iterations. Each reentry into a region inside a loop has independent borrow state. Scoped native thread calls hold their borrowed permissions until both callbacks finish and the worker is joined. Task frames currently accept scalar, `Copy`, and resource-free enum arguments and results.

Every reference in a function signature specifies a declared lifetime parameter. A call can use a visible local region, one of the caller's own lifetime parameters, or a lifetime inferred for a temporary borrow. A given lifetime argument must match exactly at all corresponding parameter and result positions.

Write `borrow(binding)` or `borrow_mut(binding)` directly in the argument position of a function call with omitted generic arguments. The checker infers a lifetime from the receiving reference parameter. Arguments evaluate from left to right. A temporary borrow starts at its argument and stays live through subsequent arguments and the receiving call. Later arguments cannot overwrite, release, or move an owner through a path that conflicts with an earlier argument. A conflicting operation can run after a nested call has finished using its temporary borrow. When the binding holds a reference, the call borrows the referent again. Reborrowing an exclusive reference does not require the reference binding itself to be declared with `var`. Mutable byte views instead use the view operations and their operand rules. A shared reborrow works with either kind of reference, and an exclusive reborrow requires an exclusive reference. The original exclusive reference can be used again after the call returns. A shared reborrow blocks exclusive access to the source reference during subsequent argument evaluation, and an exclusive reborrow also blocks shared access. When a reference parameter gets a temporary borrow, all arguments for that lifetime parameter must be temporary borrows. Use a named region for a borrow that shares a named lifetime or flows into the call result.

```ak
fn retain['r](value: &'r u32) -> &'r u32 from(value) {
    return value;
}

fn read_retained(value: u32) -> u32 {
    region 'read {
        let view: &'read u32 = retain['read](borrow['read](value));
        return *view;
    }
}
```

A function can return a shared or exclusive reference from a parameter of the corresponding type and lifetime. Mutable byte views can cross module boundaries as arguments only. Returning an exclusive reference from a binding transfers it with `move`. `from` lists the allowed origins. The list must cover the origins on every return path. The callee's `from` maps a call result to the union of the origins of the listed actual arguments, including across module boundaries. A loan carried by the result stays active until its last reachable use. An argument omitted from `from` does not extend its loan through the result. Local copies preserve origins, and branch joins take the union of possible origins. An invalid origin or origin list triggers `B001`. Even when both parameters use the same lifetime, a function that declares only `from(left)` cannot return a reference from `right`. Storing references in user aggregates and general cross-thread borrowing are extensions.

## Native Concurrency

`&worker` produces a thread entry value based on the signature and declared effects of an Akrilogos function with a body. Entries have no compile-time parameters. They can be passed by value and explicitly copied.

| Entry type | Worker signature | Allowed effects |
| --- | --- | --- |
| `ThreadEntry` | `fn(u32) -> u32` | None |
| `BufferThreadEntry` | `fn(own ByteBuffer) -> own ByteBuffer` | `allocate`, `foreign`, `release` |
| `ScopedThreadEntry` | `fn['a](&'a mut u32) -> unit` | None |
| `AtomicThreadEntry` | `fn['a](&'a AtomicU32) -> unit` | `foreign`, `nondeterministic`, `sync` |
| `MutexThreadEntry` | `fn['a](&'a MutexU32) -> unit` | `block`, `foreign`, `nondeterministic`, `sync` |
| `ChannelThreadEntry` | `fn['a](&'a ChannelU32) -> unit` | `foreign`, `nondeterministic`, `sync` |

Entry signatures, effects, ownership, and borrowing are checked by the language. The standard library specifies creation, completion, and the ordering of synchronized accesses. See the [native concurrency specification](native-concurrency.md) for the memory and resource lifetime rules.

### Transfer and sharing bounds

`T: Send` requires that ownership of `T`, including its release obligation, can move to another thread. `T: Sync` requires that a shared reference to `T` can be used by multiple threads. A worker sharing `&T` needs `T: Sync`. Handing a worker an exclusive `&mut T` needs `T: Send` and a borrow that remains valid throughout that worker's use. The ownership and lifetime checks still apply. The bound itself creates no worker and extends no borrow.

Scalars, `Str`, and the current `Copy` type parameters satisfy both bounds. Enums require every payload of every variant to satisfy the requested bound. The standard containers require their type arguments to satisfy the bound. The checker recognizes native resource contracts for `Allocator`, `ByteBuffer`, the thread handles, and the synchronization resources in `std::thread`. Other native resources require an explicit contract before they can satisfy either bound.

A type parameter with either bound can appear as the target of a reference or be used in another generic call's type arguments. For example, `fn observe['a, T: Sync](value: &'a T) -> unit { return unit; }` accepts a scoped borrow of a shareable resource. A type-only check such as `verify[Message]()` can constrain an enum through `fn verify[T: Send]() -> unit { return unit; }`. Current value parameters and results written as a bare type parameter still require `Copy`. The compiler erases `Send` and `Sync` type arguments after checking. The native worker adapters still require the entry signatures listed above.

## Generics and Compile-Time Parameters

Calls can omit the generic argument list when the argument types and expected result type determine all type parameters, and the arguments determine all lifetime parameters. For example, `let list: own ArrayList[u8] = empty_array_list();` determines the element type from the binding annotation. A generic parameter shared by multiple arguments takes its type from known argument types or the expected result before suffixless integers default to `u32`. If both arguments have type `T`, `first(1u8, 2)` and `first(1, 2u8)` both infer `T = u8`. Repeated uses of a generic parameter must agree. Supply the full list explicitly when an argument cannot be inferred. Value generics support `T: Copy`. Reference and type-only generics also support the transfer and sharing bounds above. The generic body is checked once under its declared constraints. Instantiation checks whether the arguments satisfy those constraints. Generic functions are monomorphized by runtime type and compile-time value. Lifetimes and type arguments used only for transfer and sharing bounds are erased after static checking. Cross-module instances depend on the instantiable definition and the interface and layout information it uses. [Modules and ABI](modules-and-abi.md) · [Builds and caching](build-and-cache.md)

A parameter marked `comptime` requires a compile-time value at every call. Parameter types include `bool`, unsigned integers, `f32`, and `f64`. Compile-time expressions include scalar literals, reads of compile-time parameters and `comptime for` indices, `less_u32` and `add_wrapping_u32` with compile-time operands, and Boolean operators and scalar `if` expressions whose operands are compile-time values. The compiler evaluates the argument before selecting a specialization. An invalid argument triggers `T002`.

A specialized function can call another specialization of itself. For example, `visit(add_wrapping_u32(depth, 1), state)` specializes the next depth when `depth` is a compile-time parameter. During code generation, when an `if` condition can be evaluated at compile time, only the selected branch is emitted. The checker checks both branches for types and effects. When it can evaluate the condition, it uses the selected branch for control flow, ownership, borrow liveness, and task reachability. Conditions that depend on a compile-time parameter are resolved during specialization. Code generation reuses identical instances and reports `T002` if one function would require more than 1024 compile-time specializations in a build.

## Native Memory Operations Extension

- **Layout.** Provide fixed-length arrays and structs with explicit representation and alignment. Expose size, alignment, and field offsets to compile-time queries and assertions for the selected target. [Layout interface](modules-and-abi.md#layout-interface)
- **Addressing and storage.** Provide raw pointers, explicit address conversion and offset operations, and primitives for accessing and initializing storage. Define the rules for pointer origin, bounds, alignment, and initialization. A program can implement an allocator over a caller-supplied region and decide when and where objects are placed there.
- **Access permissions.** Unchecked accesses require an explicit capability scoped to the relevant memory region and access permissions. An integer address alone grants no authority. Creating a checked reference from a raw pointer requires establishing that the storage is live and sufficiently large and aligned, that it holds a valid initialized value of the target type, and that access through any aliases satisfies the borrow rules for the reference's lifetime.
- **Hardware access.** Provide explicit-width volatile reads and writes for memory-mapped I/O, with target contracts for supported widths, alignment, and access ordering. Define atomic operations with explicit memory ordering and target-specific barriers. Each operation has its own guarantees. The compiler preserves the required volatile accesses and ordering through optimization.
