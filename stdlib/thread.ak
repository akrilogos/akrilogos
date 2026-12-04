use std::bytes::system_allocator;

pub enum SpawnThread { Started, AlreadyRunning, Failed(u32) }
pub enum ThreadExit { Empty, Returned(u32), Failed(u32) }
pub enum DetachThread { Empty, Detached, Failed(u32) }

extern "c" fn ak_std_empty_thread() -> own Thread effects(foreign);
extern "c" fn ak_std_spawn_thread['t, 'a](thread: &'t mut Thread, allocator: &'a Allocator, entry: ThreadEntry, input: u32, stack_size: usize) -> u32 effects(allocate, foreign, nondeterministic, spawn);
extern "c" fn ak_std_join_thread['r](thread: own Thread, output: &'r mut u32) -> u32 effects(block, foreign, nondeterministic, release, sync);
extern "c" fn ak_std_detach_thread['t](thread: &'t mut Thread) -> u32 effects(foreign, nondeterministic, release);

pub fn empty_thread() -> own Thread effects(foreign) {
    return unsafe { ak_std_empty_thread() };
}

pub fn spawn['t, 'a](thread: &'t mut Thread, allocator: &'a Allocator, entry: ThreadEntry, input: u32) -> SpawnThread effects(allocate, foreign, nondeterministic, spawn) {
    return spawn_with_stack['t, 'a](move(thread), allocator, entry, input, 0usize);
}

pub fn spawn_with_stack['t, 'a](thread: &'t mut Thread, allocator: &'a Allocator, entry: ThreadEntry, input: u32, stack_size: usize) -> SpawnThread effects(allocate, foreign, nondeterministic, spawn) {
    let status = unsafe { ak_std_spawn_thread['t, 'a](move(thread), allocator, entry, input, stack_size) };
    if primitive_eq_u32(status, 0u32) {
        return SpawnThread::Started;
    }
    if primitive_eq_u32(status, 4294967295u32) {
        return SpawnThread::AlreadyRunning;
    }
    return SpawnThread::Failed(status);
}

pub fn detach['t](thread: &'t mut Thread) -> DetachThread effects(foreign, nondeterministic, release) {
    let status = unsafe { ak_std_detach_thread['t](move(thread)) };
    if primitive_eq_u32(status, 0u32) {
        return DetachThread::Detached;
    }
    if primitive_eq_u32(status, 4294967295u32) {
        return DetachThread::Empty;
    }
    return DetachThread::Failed(status);
}

pub fn join(thread: own Thread) -> ThreadExit effects(block, foreign, nondeterministic, release, sync) {
    var status = 0u32;
    var output = 0u32;
    region 'out {
        status = unsafe { ak_std_join_thread['out](move(thread), borrow_mut['out](output)) };
    }
    if primitive_eq_u32(status, 0u32) {
        return ThreadExit::Empty;
    }
    if primitive_eq_u32(status, 1u32) {
        return ThreadExit::Returned(output);
    }
    return ThreadExit::Failed(output);
}
