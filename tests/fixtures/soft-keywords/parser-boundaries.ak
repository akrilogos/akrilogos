fn use_await_as_name(await: u32, value: u32) -> u32 {
    let field_like = value.await;
    return await;
}

fn add(a: u32, b: u32) -> u32 { return a; }
coroutine fn conversation() -> u32 yields u32 resumes u32 {
    return add(yield -> { 1u32 }, 1u32);
}
