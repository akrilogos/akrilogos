fn and(value: bool) -> bool { return value; }
fn or(value: bool) -> bool { return value; }
fn is(value: bool) -> bool { return value; }
fn await(value: u32) -> u32 { return value; }
fn emit(value: u32) -> u32 { return value; }
fn for(value: u32) -> u32 { return value; }
fn in(value: u32) -> u32 { return value; }
fn async(value: u32) -> u32 { return value; }
fn coroutine(value: u32) -> u32 { return value; }
fn yields(value: u32) -> u32 { return value; }
fn resumes(value: u32) -> u32 { return value; }

fn words(for: u32, in: u32, async: u32, coroutine: u32, yields: u32, resumes: u32,
         await: u32, is: bool, and: bool, or: bool) -> bool {
    return is and and or or;
}

async fn task(value: unit) -> unit {
    let observed: unit = value;
    yield;
    return unit;
}

fn compile_time_words() -> unit { comptime for for in 0..2 {} return unit; }
