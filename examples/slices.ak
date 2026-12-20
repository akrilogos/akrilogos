// Copy the first half of a buffer into the second half.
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

fn sum(items: &[u32]) -> u32 {
    var total = 0;
    for item in items {
        total = total + item;
    }
    return total;
}

fn main() -> u32 {
    var data: u32[6] = [1, 2, 3, 0, 0, 0];
    if !duplicate_half(borrow_mut(data), 3) {
        return 1;
    }
    region 'r {
        let first = slice_from_mut['r](data, 0, 3);
        let second = slice_from_ref['r](data, 3, 6);
        slice_fill(first, 9);
        first[1] = 8;
        if sum(second[1..3]) != 5 {
            return 2;
        }
    }
    if sum(borrow(data)) != 32 {
        return 3;
    }
    return 0;
}
