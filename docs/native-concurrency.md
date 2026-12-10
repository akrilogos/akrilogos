# Native Concurrency

This specification covers the current native `std::thread` interface on Linux and macOS, on x86-64 and arm64. The language checks ownership, borrow permissions and lifetimes, and the supported worker signatures and effects. The standard library defines the synchronization and progress guarantees of its operations. An effect declaration by itself grants neither access to memory nor a happens-before edge. [Language core](language-core.md#native-concurrency) · [Thread API](../stdlib/README.md#stdthread)

## Language rules

Two accesses conflict when they overlap in memory and at least one writes. A data race occurs when two threads perform conflicting accesses, at least one access is non-atomic, and neither access happens before the other. A data race is undefined behavior. Happens-before includes execution order within a thread, synchronization edges across threads, and their transitive consequences.

A shared borrow permits overlapping readers. Ordinary memory covered by the shared borrow must remain read-only while the borrow is live. An exclusive borrow permits access through that borrow and its permitted reborrows. Permissions over the same storage cannot be independently exercised while the exclusive borrow is active. Storage must remain valid through all uses of its borrows. Releasing an owned resource requires its outstanding borrows to have ended. The library's opaque synchronization resources permit internally synchronized operations through shared references.

Worker entry values refer to named functions with checked signatures and effects. Standalone workers receive a scalar or take ownership of a buffer. Scoped workers hold the permissions of their arguments throughout the call, including while the caller runs its callback. A source-level early `return` from a callback returns control to the runtime and follows the same cleanup path as any other return.

## Thread synchronization

- Successful start publishes the initialized arguments and the caller's actions sequenced before thread creation to the worker. The worker can run before `spawn` returns. Start alone establishes no ordering from worker actions back to the caller.
- A successful join synchronizes with native thread termination. The worker's actions happen before code sequenced after the join. Joining an empty handle or returning a join error establishes no worker completion guarantee.
- `status` observes the handle without consuming it or waiting. `Empty` means the slot holds no thread. `Running` means completion was not observed by this query. `Finished` means the runtime has recorded that the entry returned. The native thread can still be exiting. The completion observation uses acquire ordering internally. The API offers no result access or release of worker-owned resources through `status`.
- Detaching discharges the caller's obligation to join and clears the slot on success. The worker can still access everything it owns. Detaching supplies no completion guarantee and cannot end a scoped borrow.
- A scoped call runs one callback on the worker and one on the caller. A successful return follows completion of both callbacks and a native join of the worker. The caller can then use the borrowed storage again. Creation failure runs neither callback. An unexpected join error aborts the process because returning could leave the worker with a live pointer into the caller's stack.

## Thread ownership and cleanup

| Path | Owner and last access | Release |
| --- | --- | --- |
| Empty slot | The caller owns an empty token | Consuming it via join allocates and frees nothing |
| Occupied slot or failed start | The existing handle and input slots retain their original contents. The worker never acquires the proposed input | The starter frees any newly allocated thread record. Initialized native attributes are destroyed even when stack validation or creation fails |
| Successful start | The caller owns the handle, the worker owns its execution reference. For a buffer start, the worker owns the input and the caller's input slot becomes empty | The worker must return ownership of its result to the runtime. It can consume or release the original buffer and return a different one |
| Successful join | After native termination, the caller's handle has the sole reference to the record | Native join reclaims execution resources. The join consumes the record. For a buffer result it frees the old output and transfers the returned buffer into the output slot |
| Failed explicit detach | The slot still owns the handle | The caller retains its existing join or detach obligation |
| Detach before worker completion | The slot is cleared. The worker can keep using its input and result storage until it drops its reference | The final reference drop frees the record and any unclaimed buffer, normally on the worker. POSIX reclaims native execution resources on termination |
| Detach after worker completion | The slot holds the last reference | The caller frees the record and any unclaimed buffer. POSIX reclaims the native execution resources after detachment and termination |
| Failed join on a populated slot | Join has consumed the handle. The buffer output stays intact | The runtime detaches and drops the caller's reference, using the same last-owner cleanup as explicit detach. An unexpected failure to detach aborts the process |
| Scoped call | Its descriptors and borrows belong to the caller. The worker stops using them before native join returns | The caller reclaims its stack storage when the call ends. Native join reclaims worker execution resources |

The handle and buffer retain the release function needed for their allocations. Standard library allocators are system-backed. Native callers supplying allocators must keep allocator dependencies alive until the last release and allow the release function to run on either thread. Native callers and foreign code used by workers must preserve borrow permissions, callback ABI, and normal return to the runtime. Native thread exit, cancellation, unwinding, or a nonlocal jump across these frames is outside the callback contract. Terminating the process ends all workers and may bypass callback and resource cleanup.

## Synchronization resources

| Resource | Ordering and access | Release |
| --- | --- | --- |
| `AtomicU32` | Load and fetch-add are indivisible operations in a single sequentially consistent order with the other sequentially consistent operations. Load acquires and fetch-add acquires and releases. When an acquire reads from a release or its release sequence on the same atomic, writes sequenced before the release happen before subsequent accesses on the acquiring thread. Fetch-add wraps modulo 2³² and returns the previous value | The owning thread consumes the handle after all borrows end. An allocation failure produces an empty handle |
| `MutexU32` | The callback receives exclusive permission to the protected value only while the mutex is held. Unlock synchronizes with a subsequent successful lock of the same mutex, including a load through the library. The thread that acquires the lock releases it when the callback returns. Recursive locking has no supported semantics. There is no poisoning protocol | The owner destroys and frees the mutex after the last borrow, with neither holders nor waiters. Failed initialization frees the new allocation. Lock errors return without invoking the callback. An unexpected native unlock or destruction error aborts |
| `ChannelU32` | A successful send atomically inserts one value and a successful receive atomically removes it. Their sequentially consistent operations also provide release/acquire ordering when a receive reads the sent value. Full and empty outcomes describe the slot at the operation, and may cease to hold immediately. The single shared handle has capacity one and uses immediate full/empty results for backpressure | The owner releases the handle after all borrows end. Any queued scalar is discarded. An allocation failure produces an unavailable handle |

Applications are responsible for avoiding deadlock and arranging progress when retrying full or empty mailboxes. The library promises no fairness or starvation bound for mutexes, retry loops, or scheduling. Sequential consistency gives an ordering guarantee. Lock-free execution depends on the target implementation.

## Verification

The release CI matrix runs the optimized C runtime harness and the language integration test on Linux and macOS on x86-64 and arm64. The language test builds an optimized Akrilogos program with the actual standard library and exercises compile-time rejection cases. The harness uses a counting allocator and injects native creation, join, detach, mutex initialization, and lock failures. Gates force both orders of worker completion and handle release. The Linux x86-64 CI job also runs the C harness under ThreadSanitizer.

Run the same host checks from the repository root.

```sh
cargo test --locked --test stdlib checks_owned_and_scoped_native_thread_transfers
clang -std=c11 -Wall -Wextra -Werror -O2 -pthread tests/stdlib_thread/runtime.c -o /tmp/ak-thread-runtime
/tmp/ak-thread-runtime
clang -std=c11 -Wall -Wextra -Werror -O1 -g -pthread -fsanitize=thread tests/stdlib_thread/runtime.c -o /tmp/ak-thread-runtime-tsan
TSAN_OPTIONS=halt_on_error=1 /tmp/ak-thread-runtime-tsan
```
