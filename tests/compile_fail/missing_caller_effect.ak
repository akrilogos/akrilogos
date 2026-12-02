fn write_output() -> unit effects(io) {
    return unit;
}

fn forward() -> unit effects(io) {
    return write_output();
}

fn main() -> unit {
    return forward();
}
