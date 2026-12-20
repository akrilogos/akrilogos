# Slices

A slice borrows contiguous storage. Use `&[T]` for shared reads and `&mut [T]` for exclusive reads and writes. Both carry a pointer and a `u32` element count. Creating, passing, sub-slicing and splitting a view take constant time and allocate no element storage. Writes update the original array or buffer.

Run [examples/slices.ak](../examples/slices.ak) with `ak run examples/slices.ak`. Its generic function splits an array at a runtime position and copies the first half into the second.

## Borrow an array

Pass `borrow(array)` or `borrow_mut(array)` directly to a function. The temporary borrow lasts through the call. Use a named region when the view must survive the call or be stored in a local binding. Declare the array before entering the region.

```ak
fn sum(items: &[u32]) -> u32 {
    var total = 0;
    for item in items {
        total = total + item;
    }
    return total;
}

fn main() -> u32 {
    var data: u32[4] = [1, 2, 3, 4];
    region 'r {
        let first: &mut [u32] = slice_from_mut['r](data, 0, 2);
        let last: &[u32] = slice_from_ref['r](data, 2, 4);
        slice_fill(first, 9);
        first[1] = last[0];
    }
    return sum(borrow(data));
}
```

The final array is `[9, 3, 3, 4]`. The program returns 19. The binding `first` can be immutable because the view itself grants write access. Creating it requires writable storage.

| Expression | View |
| --- | --- |
| `borrow['r](a)` or `slice_from_ref['r](a)` | All elements of an array or existing slice, shared |
| `borrow_mut['r](a)` or `slice_from_mut['r](a)` | All elements of a writable array or exclusive slice, exclusive |
| `slice_from_ref['r](a, lo, hi)` | Shared range `[lo, hi)` |
| `slice_from_mut['r](a, lo, hi)` | Exclusive range `[lo, hi)` |
| `borrow(view)` or `borrow_mut(view)` | Temporary reborrow for a call. Exclusive reborrowing requires an exclusive view |

The same constructors work on a slice parameter. The new bounds are relative to the start of that slice. Borrowing a range in a shorter region keeps the parent available after the last use of the new view.

The checker can compare constant half-open ranges with one another and with individual indices. The two views above can be live together because their ranges meet at 2. The checker rejects overlapping ranges if either access is exclusive. Unknown bounds conservatively borrow the whole source. Use a checked split for a variable boundary.

## Index, iterate and take a sub-slice

- `slice_len(items)` returns a `u32` count. Indices and bounds have type `u32` and count elements, including for structures and nested arrays.
- `items[i]` reads a value. `items[i] = value` requires an exclusive view. An index must be less than the length. A failed check traps.
- `for item in items { ... }` evaluates the source once and visits its elements in order. It holds a shared borrow until loop exit, including across `continue` and suspension. `break` ends the loop. Use `for borrow_mut item in items` for in-place updates.
- `items[lo..hi]` is shorthand for `slice_subslice(items, lo, hi)`. Both bounds are required. Shared views can be copied. To transfer an exclusive view into a sub-slice, write `move(items)[lo..hi]`. Compute any bounds that need the old view before moving it.
- Every range must satisfy `lo <= hi <= len`. The checker rejects known invalid bounds on fixed-array constructors. A failed runtime range check traps. Empty ranges, including `items[len..len]`, are valid.

Length, sub-slicing, splitting and borrowed iteration work without a `Copy` bound. Reading or iterating by value, filling and copying require `Copy` elements.

### Borrow each element

Use `for borrow item in items` for a shared reference and `for borrow_mut item in items` for an exclusive reference. The latter requires an exclusive slice. Each reference lives for just one iteration. An array element is borrowed as a row slice, so nested loops can work directly on a grid. Owned resources stay in their original slots.

```ak
fn increment(items: &mut [u32]) -> unit {
    for borrow_mut item in items {
        *item = *item + 1;
    }
    return unit;
}
```

## Split at a runtime position

```ak
fn duplicate_half[T: Copy](items: &mut [T], middle: u32) -> bool {
    match split_slice_at(move(items), middle) {
        .Split(left, right) {
            return slice_copy(right, left);
        }
        .OutOfBounds {
            return false;
        }
    }
}
```

A split requires both arms. When `middle <= len`, the checker knows that `[0, middle)` and `[middle, len)` cannot overlap. It preserves this fact when a child is split again. Both children keep their source's permissions and lifetime. Splitting at zero or at the length produces an empty child. A larger position selects `.OutOfBounds` without accessing memory.

Use `split_slice_at(items, middle)` for a shared view. An exclusive binding must be moved and is consumed on both outcomes. A one-off split can take a temporary borrow directly, as in `match split_slice_at(borrow_mut(data), middle)`. Its children cannot escape the arm. Use a named borrow for a sub-slice that you want to keep. After the last reachable use of every derived view, the backing storage is available again.

## Batch operations

| Operation | Contract |
| --- | --- |
| `slice_fill(dst, value)` | Evaluate the value once and write it to every element of an exclusive view. Returns `unit`. |
| `slice_copy(dst, src)` | Copy all source elements to the beginning of an exclusive destination. Return `true` on success and leave any remaining destination elements unchanged. If the destination is too short, return `false` without writing. |

The source of a copy may be shared or exclusive. Both operands must have the same `Copy` element type. An empty source always fits. The checker requires a proof of disjointness, such as different allocations, non-overlapping constant ranges, or siblings of a checked split. Conflicting accesses report `B002`.

The built-ins need no imports. The [standard library](../stdlib/README.md#stdslice-and-stdarray) also provides `slice_is_empty` and `slice_chunk_count`.

## Return a borrowed view

Each elided parameter lifetime is independent. A result with an elided lifetime takes its lifetime from the declared origin. A local annotation can infer the lifetime from its initializer.

```ak
fn tail[T](items: &mut [T], start: u32) -> &mut [T] from(items) {
    let end = slice_len(items);
    return move(items)[start..end];
}

fn prefix['r, T](items: &'r [T], end: u32) -> &'r [T] from(items) {
    return items[0..end];
}
```

Use a named lifetime such as `'r` to relate multiple parameters explicitly. The `from(...)` clause lists allowed origins across module boundaries. Returning a view of a local array, letting a temporary borrow escape, or returning a view from an undeclared origin reports `B001`. See [borrowing and lifetimes](language-core.md#borrowing-and-lifetimes).

## Native layout and byte compatibility

Native Akrilogos calls pass and return a `{ ptr, i32 }` header. Typed element offsets use the target layout, including padding. Copies lower to LLVM `memcpy` after the capacity check. Byte fills use `memset` and other fills use typed stores. Iteration checks the cursor against the length once per loop header.

The existing [byte operations](mutable-byte-views.md) work with `&mut [u8]`. A view from `view_bytes_mut` also supports generic slice operations. The checked `load_byte` and `store_byte` interfaces keep their original out-of-bounds results. [C imports](modules-and-abi.md#c-imports) accept only exclusive byte slices among slice types, as a pointer and byte count. They cannot return slices.
