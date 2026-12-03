use std::bytes::byte_len;

pub enum CommandArg { Added, ContainsNul, AllocationFailed }
pub enum SpawnChild { Started, AlreadyRunning, InvalidProgram, Failed(u32) }
pub enum ChildExit { Empty, Exited(u32), Signaled(u32), Failed(u32) }
pub enum ChildPoll { Empty, Running, Exited(u32), Signaled(u32), Failed(u32) }

extern "c" fn ak_std_empty_command() -> own Command effects(foreign);
extern "c" fn ak_std_empty_child() -> own Child effects(foreign);
extern "c" fn ak_std_push_command_arg['c, 'a, 'b](command: &'c mut Command, allocator: &'a Allocator, arg: &'b ByteBuffer) -> u32 effects(allocate, foreign);
extern "c" fn ak_std_release_command(command: own Command) -> unit effects(foreign, release);
extern "c" fn ak_std_spawn_child['c, 'p](command: &'c Command, child: &'p mut Child) -> u32 effects(allocate, block, foreign, io, nondeterministic, spawn);
extern "c" fn ak_std_spawn_child_in['c, 'p, 'd](command: &'c Command, child: &'p mut Child, directory: &'d ByteBuffer) -> u32 effects(allocate, block, foreign, io, nondeterministic, spawn);
extern "c" fn ak_std_wait_child['r](child: own Child, output: &'r mut u32) -> u32 effects(block, foreign, nondeterministic, release, sync);
extern "c" fn ak_std_try_wait_child['p, 'r](child: &'p mut Child, output: &'r mut u32) -> u32 effects(foreign, nondeterministic, release, sync);
extern "c" fn ak_std_kill_child['p, 'r](child: &'p mut Child, output: &'r mut u32) -> u32 effects(block, foreign, nondeterministic, release, sync);

pub fn empty_command() -> own Command effects(foreign) {
    return ak_std_empty_command();
}

pub fn empty_child() -> own Child effects(foreign) {
    return ak_std_empty_child();
}

pub fn push_arg['c, 'a, 'b](command: &'c mut Command, allocator: &'a Allocator, arg: &'b ByteBuffer) -> CommandArg effects(allocate, foreign) {
    let status: u32 = ak_std_push_command_arg['c, 'a, 'b](move(command), copy(allocator), copy(arg));
    if primitive_eq_u32(copy(status), 0u32) {
        return CommandArg::Added;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return CommandArg::ContainsNul;
    } else {}
    return CommandArg::AllocationFailed;
}

pub fn release_command(command: own Command) -> unit effects(foreign, release) {
    ak_std_release_command(move(command));
    return unit;
}

pub fn spawn['c, 'p](command: &'c Command, child: &'p mut Child) -> SpawnChild effects(allocate, block, foreign, io, nondeterministic, spawn) {
    return spawn_result(ak_std_spawn_child['c, 'p](copy(command), move(child)));
}

pub fn spawn_in['c, 'p, 'd](command: &'c Command, child: &'p mut Child, directory: &'d ByteBuffer) -> SpawnChild effects(allocate, block, foreign, io, nondeterministic, spawn) {
    return spawn_result(ak_std_spawn_child_in['c, 'p, 'd](copy(command), move(child), copy(directory)));
}

fn spawn_result(status: u32) -> SpawnChild {
    if primitive_eq_u32(copy(status), 0u32) {
        return SpawnChild::Started;
    } else {}
    if primitive_eq_u32(copy(status), 4294967295u32) {
        return SpawnChild::AlreadyRunning;
    } else {}
    if primitive_eq_u32(copy(status), 4294967294u32) {
        return SpawnChild::InvalidProgram;
    } else {}
    return SpawnChild::Failed(copy(status));
}

pub fn wait(child: own Child) -> ChildExit effects(block, foreign, nondeterministic, release, sync) {
    var status: u32 = 0u32;
    var output: u32 = 0u32;
    region 'out {
        status = ak_std_wait_child['out](move(child), borrow_mut['out](output));
    }
    return exit_result(copy(status), copy(output));
}

pub fn kill['p](child: &'p mut Child) -> ChildExit effects(block, foreign, nondeterministic, release, sync) {
    var status: u32 = 0u32;
    var output: u32 = 0u32;
    region 'out {
        status = ak_std_kill_child['p, 'out](move(child), borrow_mut['out](output));
    }
    return exit_result(copy(status), copy(output));
}

pub fn try_wait['p](child: &'p mut Child) -> ChildPoll effects(foreign, nondeterministic, release, sync) {
    var status: u32 = 0u32;
    var output: u32 = 0u32;
    region 'out {
        status = ak_std_try_wait_child['p, 'out](move(child), borrow_mut['out](output));
    }
    if primitive_eq_u32(copy(status), 4u32) {
        return ChildPoll::Running;
    } else {}
    match exit_result(copy(status), copy(output)) {
        ChildExit::Empty { return ChildPoll::Empty; }
        ChildExit::Exited(code) { return ChildPoll::Exited(copy(code)); }
        ChildExit::Signaled(signal) { return ChildPoll::Signaled(copy(signal)); }
        ChildExit::Failed(error) { return ChildPoll::Failed(copy(error)); }
    }
}

fn exit_result(status: u32, output: u32) -> ChildExit {
    if primitive_eq_u32(copy(status), 0u32) {
        return ChildExit::Empty;
    } else {}
    if primitive_eq_u32(copy(status), 1u32) {
        return ChildExit::Exited(copy(output));
    } else {}
    if primitive_eq_u32(copy(status), 2u32) {
        return ChildExit::Signaled(copy(output));
    } else {}
    return ChildExit::Failed(copy(output));
}
