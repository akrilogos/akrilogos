use std::io::println_to;
use std::io::release_stdout;

fn main(output: own Stdout) -> u32 effects(block, foreign, io, nondeterministic) {
    var printed: bool = false;
    region 'out {
        printed = println_to['out](borrow['out](output), "Hello, World!");
    }
    release_stdout(move(output));
    if copy(printed) {
        return 0u32;
    } else {
        return 1u32;
    }
}
