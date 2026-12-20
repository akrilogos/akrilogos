# Mutable Byte Views

Mutable byte views give Akrilogos code indexed access to the initialized bytes of a borrowed `ByteBuffer` on the supported 64-bit targets. A checked split divides an exclusive view into two views that can be used together. [Core borrowing model](language-core.md#borrowing-and-lifetimes) · [Buffer interface](../stdlib/README.md#stdbytes)

## Operations

A value of type `&'r mut [u8]` carries exclusive access to a contiguous range of initialized bytes for at most `'r`. The target layout uses a data pointer and a `u32` byte count, matching the existing buffer length type. The compiler tracks the origin and permissions statically.

| Operation | Contract |
| --- | --- |
| `view_bytes_mut['r](buffer)` | Takes an `&'r mut ByteBuffer` by value and returns an `&'r mut [u8]` covering the initialized bytes. Pass a fresh `borrow_mut['r](owner)` or move an existing exclusive reference. The result inherits the reference's root loan and lifetime. The operation declares `effects(foreign)` for the prototype adapter. |
| `view_len(view)` | Reads the length of the live view binding. |
| `load_byte(view, index)` | Returns `std::bytes::ByteLoad`, an ordinary enum with variants `Byte(u8)` and `OutOfBounds`. The `Byte` result requires `index < view_len(view)`. |
| `store_byte(view, index, value)` | Writes a `u8` and returns `true` when the index is valid. Otherwise the store returns `false` without performing a write. |
| `split_bytes_mut(move(view), at)` | Transfers the source permission into the split. With `at <= view_len(view)`, binds the views of `[0, at)` and `[at, len)` in the success arm. With `at > len`, enters the failure arm. Both outcomes consume the source view. |

The indexed operations take a named view binding as a place and evaluate their remaining operands from left to right before checking the index. The binding must remain usable and the root loan stays active until the operation completes. Moving the binding or accessing the root through a competing path during operand evaluation triggers `B002`. Index and split arguments are `u32`. Read, write, length and split operations have no external effects. An empty view has length zero, every indexed access fails, and splitting it at zero produces two empty views.

The five operations are built in. Import `std::bytes::ByteLoad` to name the result type of `load_byte` or match its variants.

```ak
use std::bytes::release_byte_buffer;
use std::num::eq_u32;

fn write_first_bytes['r](left: &'r mut [u8], right: &'r mut [u8]) -> bool {
    if eq_u32(view_len(left), 0u32) {
        return false;
    } else {}
    if eq_u32(view_len(right), 0u32) {
        return false;
    } else {}
    if store_byte(left, 0u32, 11u8) {
        return store_byte(right, 0u32, 22u8);
    } else {}
    return false;
}

fn write_split['r](view: &'r mut [u8], at: u32) -> bool {
    match split_bytes_mut(move(view), at) {
        .Split(left, right) {
            return write_first_bytes['r](move(left), move(right));
        }
        .OutOfBounds {
            return false;
        }
    }
}

fn write_and_release(input: own ByteBuffer, at: u32) -> bool effects(foreign, release) {
    var buffer: own ByteBuffer = move(input);
    region 'bytes {
        let view: &'bytes mut [u8] = view_bytes_mut['bytes](borrow_mut['bytes](buffer));
        let written: bool = write_split['bytes](move(view), at);
        release_byte_buffer(move(buffer));
        return written;
    }
}
```

The built-in split is valid as the scrutinee of `match`. Its success arm introduces two arm-local view bindings with the source lifetime. Its failure arm has no payload. Both arms are required exactly once and use existing match control-flow rules. View bindings are initialized once, including bindings declared with `var`. A view can move into a local binding or a direct Akrilogos call with the same lifetime. An Akrilogos function can also return a view by declaring its origin with `from(parameter)`. Views cannot be stored in aggregates. Byte views support all [generic slice operations](slices.md), including indexing, sub-slicing, iteration, fill and copy.

## Borrow Checking

An exclusive view is affine, like an exclusive reference. It may be moved or abandoned. Moving it clears the original binding. On a successful split, both children keep the same root buffer loan, and the checker records that their ranges are disjoint by construction. A later split subdivides the permission of the view it consumes. The same origin can therefore support disjoint child views, while the root buffer remains exclusively borrowed.

The owner and the original buffer handle stay inaccessible through other paths while any derived view may still be used. The existing liveness analysis must retain the root loan across every live child, moved binding, and call argument. A call argument stays live through evaluation of subsequent arguments and through the call. The split clears the source binding before evaluating `at` and keeps the transferred permission live through the split check. At a control-flow join, a root loan remains active if it can still be used on any incoming path. A split proves disjointness between children of that execution. A view created outside a loop can remain live across a back edge when a later iteration uses it. Views bound inside an iteration go out of scope on exit from that iteration.

After the last use of every view with the same root loan, other paths can access the buffer again. A failed split consumes the source permission. On the failure edge, the root loan ends only if every other view derived from it has no remaining use on that edge. Empty views follow the same static liveness rules as nonempty views. While the root borrow is active, other paths to the buffer cannot read, append to, reserve, clear, move or release it.

The checker uses `B002` for copying an exclusive view, using a moved view, or accessing the root through a competing path. It uses `B001` for an invalid lifetime or escaping view and `T004` for missing, repeated, or malformed split arms. The proposal extends existing rule IDs with new acceptance cases.

## Native Lowering

The compiler reads the opaque `ByteBuffer` handle from the exclusively borrowed slot. An empty slot yields a null pointer and zero length. For allocated buffers, the compiler reads the initialized length at byte offset 16 and returns the data pointer at byte offset 24, matching the [buffer layout](../stdlib/sys/buffer.ak). The resulting range inherits the lifetime of the consumed borrow. The root borrow keeps the buffer alive and prevents changes to its storage while a view is live. A C import takes a view as separate pointer and byte count arguments. C imports cannot return views. [C imports](modules-and-abi.md#c-imports)

Lower indexing to a length comparison followed by a direct byte load or store on success. Lower the split to a single unsigned comparison against the length before computing the child ranges. Perform pointer arithmetic for the right child only when its length is nonzero. Empty views may use a null data pointer, and no indexed load or store may use it. Extend offsets to the target pointer index width before address calculation. Lower the split arms as control flow and represent child views as pointer and length values.

Permit LLVM to remove an indexed check when a dominating fact proves the index in range on every path to the access. For example, a loop with an index starting at zero, advanced once per iteration after a successful `index < len` comparison, establishes the needed range for that view. Keep the observable out-of-bounds result wherever the optimizer cannot establish the condition. Disjointness from a split applies to the two derived byte ranges. The initial lowering can omit LLVM alias metadata. Any later metadata must respect the proven access ranges and LLVM scopes.

Imported Akrilogos functions expose view permission and lifetime in their parameter types. On the supported 64-bit targets, the internal LLVM call passes a `{ ptr, i32 }` view value. The aggregate has size 16, alignment 8, and member offsets 0 and 8. The prototype regenerates callers and callees together. When per-module artifacts are implemented, their dependency fingerprints must include the view parameter layout and calling convention. [Module interfaces](modules-and-abi.md) · [Artifact dependencies](build-and-cache.md)

## Acceptance Cases

| Case | Expected result |
| --- | --- |
| Split at a runtime position, then pass both children to the same function | Accept. Writes through each child change only its portion of the buffer. |
| Split one child again and use all three resulting live views | Accept. Each view accesses only its own range. |
| Split at 0, exactly at the length, and at 0 on a zero-length buffer | Accept. Empty-view loads and stores return their declared failure results. |
| Split the root view past the end, including at `u32::MAX` on a shorter buffer | Take the failure arm without writing to the buffer. A fresh borrow of the owner is permitted in that arm. |
| Split a child past the end, then try to borrow the owner again before using the sibling in the failure arm | Reject the competing borrow with `B002`. A fresh borrow after the sibling's last use is permitted. |
| Read or write at exactly the view length in a nonempty view, using operands with no side effects | Return the declared failure result and leave memory unchanged. |
| Copy a child, use the source after either split outcome, or pass one view twice by move | Reject at the invalid use with `B002`. |
| Move a view into a nested call while evaluating an index or store value for that same view | Reject with `B002`. |
| Borrow the original buffer again in a nested call that computes the split position | Reject with `B002` because the split holds the moved view during position evaluation. |
| Grow, clear, or release the buffer while either child has a later use | Reject with `B002`, including when only a moved descendant remains live or only one branch or a later loop iteration uses it. |
| In each iteration, borrow the buffer, split the view, and finish using both children before `continue` | Accept the fresh borrow on each iteration. |
| Before the loop, create a child view. Inside the loop, use it, then borrow the owner and `continue` | Reject the competing borrow with `B002` because the next iteration can use the child. Replacing `continue` with `break` permits the borrow when the child has no use after the loop. |
| Move, grow, or release the buffer after the last use of every child | Accept inside the same region. |
| Return a child of a locally borrowed buffer, or omit the split failure arm | Reject with `B001` or `T004`, respectively. |

For the first native benchmark, split a buffer into two equal halves and add each byte in the right half to the corresponding byte in the left half modulo 256. Reject a split past the end or unequal half lengths before writing. Use the same input bytes, runtime split position, failure behavior, and output validation in Akrilogos and defined-behavior C. Prepare the buffer and construct the Akrilogos view before timing. Time each kernel from the boundary that receives the data pointer, `u32` length, and runtime `u32` split position, including the split and equal-length checks. The Akrilogos kernel uses its internal view calling convention. Validate the result and output bytes outside the timed interval. Exercise empty buffers and unsuccessful splits in behavior cases. Inspect optimized IR or machine code for direct byte accesses and per-element adapter calls. Check bounds-check elimination and loop vectorization separately. Measure the kernel using the pinned protocol before making a performance claim. [Runtime performance acceptance](prototype-roadmap.md#runtime-performance-acceptance)

Replay the behavior cases with `python3 benchmarks/run_byte_views.py --check`. Run the pinned Clang 23.1.5 protocol with `python3 benchmarks/run_byte_views.py` for release or add `--profile debug` for debug. Pass `--artifacts DIR` to retain the optimized IR and binaries. [Benchmark driver](../benchmarks/run_byte_views.py)
