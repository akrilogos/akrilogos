pub fn replace['r, T: Copy](slot: &'r mut T, value: T) -> T {
    let previous: T = *slot;
    *slot = value;
    return previous;
}

pub fn swap['r, T: Copy](left: &'r mut T, right: &'r mut T) -> unit {
    let previous: T = *left;
    *left = *right;
    *right = previous;
    return unit;
}
