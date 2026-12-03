fn main() -> unit {
    var value: u32 = 1u32;
    region 'r {
        let shared: &'r u32 = borrow['r](value);
        let exclusive: &'r mut u32 = borrow_mut['r](value);
        let observed: u32 = copy(*shared);
    }
    return unit;
}
