pub fn replace['r, T: Copy](slot: &'r mut T, value: T) -> T {
    let previous = *slot;
    *slot = value;
    return previous;
}

pub fn swap['r, T: Copy](left: &'r mut T, right: &'r mut T) -> unit {
    let previous = *left;
    *left = *right;
    *right = previous;
    return unit;
}
