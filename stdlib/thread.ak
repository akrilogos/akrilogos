use std::bytes::system_allocator;

pub enum SpawnThread { Started, AlreadyRunning, Failed(u32) }
pub enum ThreadExit { Empty, Returned(u32), Failed(u32) }
pub enum DetachThread { Empty, Detached, Failed(u32) }

extern "c" fn ak_std_empty_thread() -> own Thread effects(foreign);
extern "c" fn ak_std_spawn_thread['t, 'a](thread: &'t mut Thread, allocator: &'a Allocator, entry: ThreadEntry, input: u32, stack_size: usize) -> u32 effects(allocate, foreign, nondeterministic, spawn);
extern "c" fn ak_std_join_thread['r](thread: own Thread, output: &'r mut u32) -> u32 effects(block, foreign, nondeterministic, release, sync);
extern "c" fn ak_std_detach_thread['t](thread: &'t mut Thread) -> u32 effects(foreign, nondeterministic, release);

pub fn empty_thread() -> own Thread effects(foreign) {
    return ak_std_empty_thread();
}

pub fn spawn['t, 'a](thread: &'t mut Thread, allocator: &'a Allocator, entry: ThreadEntry, input: u32) -> SpawnThread effects(allocate, foreign, nondeterministic, spawn) {
    return spawn_with_stack['t, 'a](move(thread), copy(allocator), copy(entry), copy(input), 0usize);
}

pub fn spawn_with_stack['t, 'a](thread: &'t mut Thread, allocator: &'a Allocator, entry: ThreadEntry, input: u32, stack_size: usize) -> SpawnThread effects(allocate, foreign, nondeterministic, spawn) {
    let status: u32 = ak_std_spawn_thread['t, 'a](move(thread), copy(allocator), copy(entry), copy(input), copy(stack_size));
    if primitive_eq_u32(copy(status), 0u32) {
        return SpawnThread::Started;
    } else {}
    if primitive_eq_u32(copy(status), 4294967295u32) {
        return SpawnThread::AlreadyRunning;
    } else {}
    return SpawnThread::Failed(copy(status));
}

pub fn detach['t](thread: &'t mut Thread) -> DetachThread effects(foreign, nondeterministic, release) {
    let status: u32 = ak_std_detach_thread['t](move(thread));
    if primitive_eq_u32(copy(status), 0u32) {
        return DetachThread::Detached;
    } else {}
    if primitive_eq_u32(copy(status), 4294967295u32) {
        return DetachThread::Empty;
    } else {}
    return DetachThread::Failed(copy(status));
}

pub fn join(thread: own Thread) -> ThreadExit effects(block, foreign, nondeterministic, release, sync) {
    var status: u32 = 0u32;
    var output: u32 = 0u32;
    region 'out {
        status = ak_std_join_thread['out](move(thread), borrow_mut['out](output));
    }
    if primitive_eq_u32(copy(status), 0u32) {
        return ThreadExit::Empty;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return ThreadExit::Returned(copy(output));
    } else {}
    return ThreadExit::Failed(copy(output));
}
