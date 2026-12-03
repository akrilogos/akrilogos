pub fn replace['r, T: Copy](slot: &'r mut T, value: T) -> T {
    let previous: T = copy(*slot);
    *slot = copy(value);
    return copy(previous);
}

pub fn swap['r, T: Copy](left: &'r mut T, right: &'r mut T) -> unit {
    let previous: T = copy(*left);
    *left = copy(*right);
    *right = copy(previous);
    return unit;
}
