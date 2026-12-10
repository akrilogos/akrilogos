pub enum SpawnThread { Started, AlreadyRunning, Failed(u32) }
pub enum ThreadStatus { Empty, Running, Finished }
pub enum ThreadExit { Empty, Returned(u32), Failed(u32) }
pub enum BufferThreadExit { Empty, Returned, Failed(u32) }
pub enum DetachThread { Empty, Detached, Failed(u32) }

extern "c" fn ak_std_empty_thread() -> own Thread effects(foreign);
extern "c" fn ak_std_spawn_thread['t, 'a](thread: &'t mut Thread, allocator: &'a Allocator, entry: ThreadEntry, input: u32, stack_size: usize) -> u32 effects(allocate, foreign, nondeterministic, spawn);
extern "c" fn ak_std_thread_status['t](thread: &'t Thread) -> u32 effects(foreign, nondeterministic, sync);
extern "c" fn ak_std_join_thread['r](thread: own Thread, output: &'r mut u32) -> u32 effects(block, foreign, nondeterministic, release, sync);
extern "c" fn ak_std_detach_thread['t](thread: &'t mut Thread) -> u32 effects(foreign, nondeterministic, release);

extern "c" fn ak_std_empty_buffer_thread() -> own BufferThread effects(foreign);
extern "c" fn ak_std_spawn_buffer_thread['t, 'a, 'b](thread: &'t mut BufferThread, allocator: &'a Allocator, entry: BufferThreadEntry, input: &'b mut ByteBuffer, stack_size: usize) -> u32 effects(allocate, foreign, nondeterministic, spawn);
extern "c" fn ak_std_buffer_thread_status['t](thread: &'t BufferThread) -> u32 effects(foreign, nondeterministic, sync);
extern "c" fn ak_std_detach_buffer_thread['t](thread: &'t mut BufferThread) -> u32 effects(foreign, nondeterministic, release);
extern "c" fn ak_std_join_buffer_thread['b, 'e](thread: own BufferThread, output: &'b mut ByteBuffer, error: &'e mut u32) -> u32 effects(block, foreign, nondeterministic, release, sync);

pub fn empty_thread() -> own Thread effects(foreign) {
    return unsafe { ak_std_empty_thread() };
}

pub fn spawn['t, 'a](thread: &'t mut Thread, allocator: &'a Allocator, entry: ThreadEntry, input: u32) -> SpawnThread effects(allocate, foreign, nondeterministic, spawn) {
    return spawn_with_stack(move(thread), allocator, entry, input, 0);
}

pub fn spawn_with_stack['t, 'a](thread: &'t mut Thread, allocator: &'a Allocator, entry: ThreadEntry, input: u32, stack_size: usize) -> SpawnThread effects(allocate, foreign, nondeterministic, spawn) {
    let status = unsafe { ak_std_spawn_thread(move(thread), allocator, entry, input, stack_size) };
    return decode_spawn(status);
}

fn decode_spawn(status: u32) -> SpawnThread {
    if primitive_eq_u32(status, 0) {
        return SpawnThread::Started;
    }
    if primitive_eq_u32(status, 4294967295) {
        return SpawnThread::AlreadyRunning;
    }
    return SpawnThread::Failed(status);
}

pub fn status['t](thread: &'t Thread) -> ThreadStatus effects(foreign, nondeterministic, sync) {
    let state = unsafe { ak_std_thread_status(thread) };
    return decode_status(state);
}

fn decode_status(state: u32) -> ThreadStatus {
    if primitive_eq_u32(state, 0) {
        return ThreadStatus::Empty;
    }
    if primitive_eq_u32(state, 1) {
        return ThreadStatus::Running;
    }
    return ThreadStatus::Finished;
}

pub fn detach['t](thread: &'t mut Thread) -> DetachThread effects(foreign, nondeterministic, release) {
    let status = unsafe { ak_std_detach_thread(move(thread)) };
    return decode_detach(status);
}

fn decode_detach(status: u32) -> DetachThread {
    if primitive_eq_u32(status, 0) {
        return DetachThread::Detached;
    }
    if primitive_eq_u32(status, 4294967295) {
        return DetachThread::Empty;
    }
    return DetachThread::Failed(status);
}

pub fn join(thread: own Thread) -> ThreadExit effects(block, foreign, nondeterministic, release, sync) {
    var output = 0;
    let status = unsafe { ak_std_join_thread(move(thread), borrow_mut(output)) };
    if primitive_eq_u32(status, 0) {
        return ThreadExit::Empty;
    }
    if primitive_eq_u32(status, 1) {
        return ThreadExit::Returned(output);
    }
    return ThreadExit::Failed(output);
}

pub fn empty_buffer_thread() -> own BufferThread effects(foreign) {
    return unsafe { ak_std_empty_buffer_thread() };
}

pub fn spawn_buffer['t, 'a, 'b](thread: &'t mut BufferThread, allocator: &'a Allocator, entry: BufferThreadEntry, input: &'b mut ByteBuffer) -> SpawnThread effects(allocate, foreign, nondeterministic, spawn) {
    return spawn_buffer_with_stack(move(thread), allocator, entry, move(input), 0);
}

pub fn spawn_buffer_with_stack['t, 'a, 'b](thread: &'t mut BufferThread, allocator: &'a Allocator, entry: BufferThreadEntry, input: &'b mut ByteBuffer, stack_size: usize) -> SpawnThread effects(allocate, foreign, nondeterministic, spawn) {
    let status = unsafe { ak_std_spawn_buffer_thread(move(thread), allocator, entry, move(input), stack_size) };
    return decode_spawn(status);
}

pub fn buffer_status['t](thread: &'t BufferThread) -> ThreadStatus effects(foreign, nondeterministic, sync) {
    return decode_status(unsafe { ak_std_buffer_thread_status(thread) });
}

pub fn detach_buffer['t](thread: &'t mut BufferThread) -> DetachThread effects(foreign, nondeterministic, release) {
    return decode_detach(unsafe { ak_std_detach_buffer_thread(move(thread)) });
}

pub fn join_buffer['b](thread: own BufferThread, output: &'b mut ByteBuffer) -> BufferThreadExit effects(block, foreign, nondeterministic, release, sync) {
    var error = 0u32;
    let status = unsafe { ak_std_join_buffer_thread(move(thread), move(output), borrow_mut(error)) };
    if primitive_eq_u32(status, 0) {
        return BufferThreadExit::Empty;
    }
    if primitive_eq_u32(status, 1) {
        return BufferThreadExit::Returned;
    }
    return BufferThreadExit::Failed(error);
}

pub enum ParallelThread { Completed, Failed(u32) }

extern "c" fn ak_std_parallel_u32['l, 'r](entry: ScopedThreadEntry, left: &'l mut u32, right: &'r mut u32) -> u32 effects(block, foreign, nondeterministic, spawn, sync);

pub fn parallel_u32['l, 'r](entry: ScopedThreadEntry, left: &'l mut u32, right: &'r mut u32) -> ParallelThread effects(block, foreign, nondeterministic, spawn, sync) {
    let status = unsafe { ak_std_parallel_u32(entry, move(left), move(right)) };
    return decode_parallel(status);
}

fn decode_parallel(status: u32) -> ParallelThread {
    if primitive_eq_u32(status, 0) {
        return ParallelThread::Completed;
    }
    return ParallelThread::Failed(status);
}

pub enum AtomicU32Result { Empty, Value(u32) }

extern "c" fn ak_std_new_atomic_u32['a](allocator: &'a Allocator, initial: u32) -> own AtomicU32 effects(allocate, foreign);
extern "c" fn ak_std_release_atomic_u32(atomic: own AtomicU32) -> unit effects(foreign, release);
extern "c" fn ak_std_atomic_u32_load['a, 'o](atomic: &'a AtomicU32, output: &'o mut u32) -> u32 effects(foreign, nondeterministic, sync);
extern "c" fn ak_std_atomic_u32_fetch_add['a, 'o](atomic: &'a AtomicU32, value: u32, output: &'o mut u32) -> u32 effects(foreign, nondeterministic, sync);
extern "c" fn ak_std_parallel_atomic_u32['a](entry: AtomicThreadEntry, atomic: &'a AtomicU32) -> u32 effects(block, foreign, nondeterministic, spawn, sync);

pub fn new_atomic_u32['a](allocator: &'a Allocator, initial: u32) -> own AtomicU32 effects(allocate, foreign) {
    return unsafe { ak_std_new_atomic_u32(allocator, initial) };
}

pub fn release_atomic_u32(atomic: own AtomicU32) -> unit effects(foreign, release) {
    unsafe { ak_std_release_atomic_u32(move(atomic)) };
    return unit;
}

pub fn atomic_u32_load['a](atomic: &'a AtomicU32) -> AtomicU32Result effects(foreign, nondeterministic, sync) {
    var output = 0u32;
    let result = unsafe { ak_std_atomic_u32_load(atomic, borrow_mut(output)) };
    return decode_atomic(result, output);
}

pub fn atomic_u32_fetch_add['a](atomic: &'a AtomicU32, value: u32) -> AtomicU32Result effects(foreign, nondeterministic, sync) {
    var output = 0u32;
    let result = unsafe { ak_std_atomic_u32_fetch_add(atomic, value, borrow_mut(output)) };
    return decode_atomic(result, output);
}

fn decode_atomic(result: u32, output: u32) -> AtomicU32Result {
    if primitive_eq_u32(result, 0) {
        return AtomicU32Result::Empty;
    }
    return AtomicU32Result::Value(output);
}

pub fn parallel_atomic_u32['a](entry: AtomicThreadEntry, atomic: &'a AtomicU32) -> ParallelThread effects(block, foreign, nondeterministic, spawn, sync) {
    return decode_parallel(unsafe { ak_std_parallel_atomic_u32(entry, atomic) });
}

extern "c" fn ak_std_new_mutex_u32['a](allocator: &'a Allocator, initial: u32) -> own MutexU32 effects(allocate, foreign);
extern "c" fn ak_std_release_mutex_u32(mutex: own MutexU32) -> unit effects(foreign, release);
extern "c" fn ak_std_mutex_u32_with['m](mutex: &'m MutexU32, entry: ScopedThreadEntry) -> u32 effects(block, foreign, nondeterministic, sync);
extern "c" fn ak_std_mutex_u32_load['m, 'o](mutex: &'m MutexU32, output: &'o mut u32) -> u32 effects(block, foreign, nondeterministic, sync);
extern "c" fn ak_std_parallel_mutex_u32['m](entry: MutexThreadEntry, mutex: &'m MutexU32) -> u32 effects(block, foreign, nondeterministic, spawn, sync);

pub fn new_mutex_u32['a](allocator: &'a Allocator, initial: u32) -> own MutexU32 effects(allocate, foreign) {
    return unsafe { ak_std_new_mutex_u32(allocator, initial) };
}

pub fn release_mutex_u32(mutex: own MutexU32) -> unit effects(foreign, release) {
    unsafe { ak_std_release_mutex_u32(move(mutex)) };
    return unit;
}

pub fn mutex_u32_with['m](mutex: &'m MutexU32, entry: ScopedThreadEntry) -> ParallelThread effects(block, foreign, nondeterministic, sync) {
    return decode_parallel(unsafe { ak_std_mutex_u32_with(mutex, entry) });
}

pub enum MutexU32Read { Value(u32), Failed(u32) }

pub fn mutex_u32_load['m](mutex: &'m MutexU32) -> MutexU32Read effects(block, foreign, nondeterministic, sync) {
    var output = 0u32;
    let status = unsafe { ak_std_mutex_u32_load(mutex, borrow_mut(output)) };
    if primitive_eq_u32(status, 0) {
        return MutexU32Read::Value(output);
    }
    return MutexU32Read::Failed(status);
}

pub fn parallel_mutex_u32['m](entry: MutexThreadEntry, mutex: &'m MutexU32) -> ParallelThread effects(block, foreign, nondeterministic, spawn, sync) {
    return decode_parallel(unsafe { ak_std_parallel_mutex_u32(entry, mutex) });
}

pub enum SendU32 { Unavailable, Sent, Full }
pub enum ReceiveU32 { Unavailable, Received(u32), Empty }

extern "c" fn ak_std_new_channel_u32['a](allocator: &'a Allocator) -> own ChannelU32 effects(allocate, foreign);
extern "c" fn ak_std_release_channel_u32(channel: own ChannelU32) -> unit effects(foreign, release);
extern "c" fn ak_std_channel_u32_try_send['c](channel: &'c ChannelU32, value: u32) -> u32 effects(foreign, nondeterministic, sync);
extern "c" fn ak_std_channel_u32_try_receive['c, 'o](channel: &'c ChannelU32, output: &'o mut u32) -> u32 effects(foreign, nondeterministic, sync);
extern "c" fn ak_std_parallel_channel_u32['c](left: ChannelThreadEntry, right: ChannelThreadEntry, channel: &'c ChannelU32) -> u32 effects(block, foreign, nondeterministic, spawn, sync);

pub fn new_channel_u32['a](allocator: &'a Allocator) -> own ChannelU32 effects(allocate, foreign) {
    return unsafe { ak_std_new_channel_u32(allocator) };
}

pub fn release_channel_u32(channel: own ChannelU32) -> unit effects(foreign, release) {
    unsafe { ak_std_release_channel_u32(move(channel)) };
    return unit;
}

pub fn channel_u32_try_send['c](channel: &'c ChannelU32, value: u32) -> SendU32 effects(foreign, nondeterministic, sync) {
    let state = unsafe { ak_std_channel_u32_try_send(channel, value) };
    if primitive_eq_u32(state, 0) {
        return SendU32::Unavailable;
    }
    if primitive_eq_u32(state, 1) {
        return SendU32::Sent;
    }
    return SendU32::Full;
}

pub fn channel_u32_try_receive['c](channel: &'c ChannelU32) -> ReceiveU32 effects(foreign, nondeterministic, sync) {
    var output = 0u32;
    let state = unsafe { ak_std_channel_u32_try_receive(channel, borrow_mut(output)) };
    if primitive_eq_u32(state, 0) {
        return ReceiveU32::Unavailable;
    }
    if primitive_eq_u32(state, 1) {
        return ReceiveU32::Received(output);
    }
    return ReceiveU32::Empty;
}

pub fn parallel_channel_u32['c](left: ChannelThreadEntry, right: ChannelThreadEntry, channel: &'c ChannelU32) -> ParallelThread effects(block, foreign, nondeterministic, spawn, sync) {
    return decode_parallel(unsafe { ak_std_parallel_channel_u32(left, right, channel) });
}
