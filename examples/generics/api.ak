pub trait Measure {
    fn measure(value: Self) -> u32;
}

pub trait Convert {
    fn choose[T: Copy](value: Self, a: T, b: T) -> T;
}

pub struct Box[T] {
    item: T
}

pub fn dispatch[T: Measure + Copy](value: T) -> u32 {
    return Measure::measure(value);
}

pub fn identity[T: Copy](x: T) -> T {
    return x;
}

pub fn plus_one[T: Numeric](value: T) -> T {
    return value + 1;
}

impl Measure for u32 {
    fn measure(value: Self) -> u32 {
        return value;
    }
}

impl[T: Measure + Copy] Measure for Box[T] {
    fn measure(value: Self) -> u32 {
        return Measure::measure(value.item) + 1;
    }
}

pub trait Inspect {
    fn inspect(value: &Self) -> u32;
}

pub fn inspect[T: Inspect](value: &T) -> u32 {
    return Inspect::inspect(value);
}
