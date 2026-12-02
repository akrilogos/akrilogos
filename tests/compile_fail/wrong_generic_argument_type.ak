fn identity[T: Copy](value: T) -> T {
    return copy(value);
}

fn main() -> u32 {
    return identity[u32](true);
}
