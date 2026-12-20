mod api;
use api::Box;
use api::Measure;
use api::Inspect;
use api::inspect;
use api::Convert;
use api::dispatch;
use api::plus_one;
use api::identity;
struct Point {
    n: u32
}

impl Measure for Point {
    fn measure(value: Self) -> u32 {
        return value.n * 2;
    }
}

impl Convert for Point {
    fn choose[U: Copy](p: Self, yes: U, no: U) -> U {
        return if p.n > 0 { yes } else { no };
    }
}

fn main() -> u32 {
    let p = Point { n: 8 };
    let x = identity(Box[Box[Point]] { item: Box { item: p } });
    let y = dispatch(x);
    let z = Convert::choose[u32](p, 4, 9);
    return if plus_one(2.0f32) == 3.0f32 and inspect(borrow(p)) == 8 { y + z + dispatch(20u32) } else { 99 };
}

impl Inspect for Point {
    fn inspect(p: &Self) -> u32 {
        return *p.n;
    }
}
