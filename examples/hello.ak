use std::io::println_to;
use std::io::release_stdout;

fn main(output: own Stdout) -> u32 effects(block, foreign, io, nondeterministic) {
    let printed = println_to(borrow(output), "Hello, World!");
    release_stdout(move(output));
    return if printed { 0 } else { 1 };
}
