# 标准库接口

## `std::num`

将下列函数名中的 `T` 换成 `u8`、`u16`、`u32`、`u64` 或 `usize`。两个参数均为 `T`，例如 `min_u32(42u32, 7u32)` 返回 `7u32`。

| 函数 | 结果 |
| --- | --- |
| `eq_T`、`lt_T` | `bool`，分别比较相等和严格小于 |
| `min_T`、`max_T` | `T`，返回较小值或较大值 |
| `wrapping_add_T`、`wrapping_sub_T`、`wrapping_mul_T` | `T`，按类型位宽回绕 |
| `saturating_add_T`、`saturating_sub_T` | `T`，溢出时返回类型最大值，下溢时返回零 |

## `std::ascii`

输入为 `u32` 字符码。以下分类函数返回 `bool`。

- `is_ascii` 检查 0 至 127。
- `is_ascii_alphabetic`、`is_ascii_uppercase`、`is_ascii_lowercase` 分别检查字母、大写字母和小写字母。
- `is_ascii_digit`、`is_ascii_hexdigit`、`is_ascii_alphanumeric` 分别检查十进制数字、十六进制数字和字母数字。
- `is_ascii_whitespace` 检查空格及字符码 9 至 13。

`to_ascii_uppercase` 和 `to_ascii_lowercase` 返回 `u32`。转换范围为 ASCII 字母，其余字符码原样返回。

## `std::mem`

`replace['r, T](slot, value)` 将 `value` 写入 `&'r mut T` 并返回旧值。`swap['r, T](left, right)` 交换两个 `&'r mut T` 指向的值并返回 `unit`。两者都要求 `T: Copy`，由编译器检查独占借用。

## `std::io`

原生构建支持 Linux x86-64。读写和刷新函数要求调用方声明 `effects(block, foreign, io, nondeterministic)`。缓冲读取还要求 `allocate`。

原生入口 `main` 可以接收 `own Stdin`、`own Stdout` 和 `own Stderr`，每种至多一个，按参数顺序传入。程序通过共享借用把读写权限传给下游函数，再用 `release_stdin`、`release_stdout` 和 `release_stderr` 消费句柄。消费操作要求 `foreign`，底层流由 C 运行时管理。需要确认输出成功的调用方应在消费句柄前调用 `flush_output` 或 `flush_error`。

| 接收显式句柄的函数 | 对应的原型接口 |
| --- | --- |
| `read_byte_from['s](stream: &'s Stdin)` | `read_byte()` |
| `read_to_end_from['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32)` | `read_stdin_to_end` |
| `write_byte_to['s](stream: &'s Stdout, byte: u32)` | `write_byte` |
| `write_u32_to['s](stream: &'s Stdout, value: u32)` | `write_u32` |
| `write_u64_to['s](stream: &'s Stdout, value: u64)` | `write_u64` |
| `flush_output['s](stream: &'s Stdout)` | `flush_stdout()` |

显式句柄接口沿用下文的返回值和效果。原型接口为既有调用方保留，直接访问进程标准流。

| 返回枚举的接口 | 变体 |
| --- | --- |
| `read_byte_result['s](stream: &'s Stdin) -> ReadByte` | `Byte(u32)` 包含 0 至 255 的字节值，`Eof` 表示流结束，`IoError` 表示读取失败 |
| `read_to_end['s, 'b, 'a](stream: &'s Stdin, buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> ReadToEnd` | `Complete`、`IoError`、`LimitExceeded`、`AllocationFailed` 分别对应下文的 0 至 3 |

从 `std::io` 导入函数及其结果类型，例如 `use std::io::ReadByte;`。使用 `match` 处理每个变体。限长读取的前缀保留与重试语义适用于两种返回形式。 [枚举与穷尽分支](../docs/syntax.md#枚举与穷尽分支)

| 函数 | 结果 |
| --- | --- |
| `read_byte() -> u32` | 从标准输入读一个字节。0 至 255 表示字节，256 表示流结束，257 表示读取错误 |
| `read_is_eof(result: u32) -> bool` | 检查结果是否为流结束 |
| `read_is_error(result: u32) -> bool` | 检查结果是否为读取错误 |
| `write_byte(byte: u32) -> bool` | 将值为 0 至 255 的字节写入标准输出。值超出范围或写失败时返回 `false` |
| `write_u32(value: u32) -> bool` | 以十进制写入标准输出。成功时返回 `true` |
| `write_u64(value: u64) -> bool` | 以十进制写入标准输出。成功时返回 `true` |
| `flush_stdout() -> bool` | 刷新标准输出缓冲区。成功时返回 `true` |

`read_stdin_to_end['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, limit: u32) -> u32` 将标准输入追加到缓冲区。上限按追加后的总字节数计算，包含缓冲区中已有的字节。

| 返回值 | 含义 |
| --- | --- |
| 0 | 已读到 EOF，恰好达到上限也算成功 |
| 1 | 标准输入读取错误 |
| 2 | 缓冲区已有长度超过上限，或到达上限时还有数据 |
| 3 | 扩容失败 |

失败时保留原有字节和已追加的前缀。达到上限或扩容失败时，下一个尚未追加的字节仍可读取。

`write_bytes_to['s, 'b](stream: &'s Stdout, buffer: &'b ByteBuffer, offset: u32, count: u32) -> u32` 向标准输出写入指定范围，返回流接受的字节数。范围无效或长度为零时返回 0。

`read_bytes_from(stream, buffer, allocator, count) -> ReadBytes` 追加至多 `count` 字节，可能阻塞直到读满、遇到 EOF 或发生错误。`Complete` 表示读满，`Eof` 表示提前到达 EOF。读取失败和提前到达 EOF 都保留已追加的前缀，调用方可用调用前后的长度差计算读取量。`LimitExceeded` 表示目标长度超过 `u32` 上限，此时输入位置不变。`IoError` 和 `AllocationFailed` 分别报告读取和扩容失败。扩容失败时，下一字节仍可读取。零长度请求返回 `Complete`。

`write_output_bytes(stream, buffer, offset, count) -> WriteBytes` 写入 stdout，`write_error_bytes` 用相同的参数和结果写入 stderr。结果为 `Complete`、`ShortWrite(u32)` 或 `OutOfBounds`。短写载荷是本次调用接受的前缀长度，包括零。合法的空范围返回 `Complete`。

输出可能被缓冲。程序可检查 `flush_output`、`flush_error` 或 `flush_stdout` 的返回值以发现刷新时的写入错误。批量写入的返回值只描述本次调用期间流接受的前缀。后续刷新失败时，已实际送达的字节数未知。

标准输出连接到管道且读端关闭时，写入或刷新遵循进程的 `SIGPIPE` 处理策略。默认策略会终止进程。如果进程忽略该信号，写入失败通过返回值报告。

## `std::bytes`

`Allocator` 和 `ByteBuffer` 是不透明资源。程序通过 `own` 持有它们，通过显式借用访问，并用对应的释放函数消费拥有值。

| 函数 | 行为及结果 |
| --- | --- |
| `system_allocator() -> own Allocator` | 取得系统分配器句柄 |
| `release_allocator(allocator: own Allocator) -> unit` | 消费分配器句柄 |
| `empty_byte_buffer() -> own ByteBuffer` | 创建零长度缓冲区，首次写入时才分配存储 |
| `release_byte_buffer(buffer: own ByteBuffer) -> unit` | 消费缓冲区并释放存储 |
| `byte_len['r](buffer: &'r ByteBuffer) -> u32` | 返回字节数 |
| `get_byte['r](buffer: &'r ByteBuffer, offset: u32) -> ByteAt` | 返回 `ByteAt::Byte(u32)` 或 `ByteAt::OutOfBounds`，从 `std::bytes` 显式导入 `ByteAt` 即可匹配 |
| `byte_at['r](buffer: &'r ByteBuffer, offset: u32) -> u32` | 返回 0 至 255 的字节值，越界时返回 256 |
| `append_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, byte: u32) -> bool` | 追加一个字节。字节值超出范围、达到最大长度或扩容失败时返回 `false`，原有字节和长度保持不变 |
| `reserve_bytes['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, capacity: u32) -> bool` | 确保总容量至少达到指定字节数。长度和内容保持原样，扩容失败时返回 `false` |
| `clear_bytes['b](buffer: &'b mut ByteBuffer) -> unit` | 将长度清零，保留容量供后续写入复用 |

所有函数都要求 `foreign`，`append_byte` 和 `reserve_bytes` 还要求 `allocate`，`release_byte_buffer` 还要求 `release`。首次分配时，缓冲区取得系统分配器的状态，用于后续扩容和释放。分配器句柄可先于缓冲区释放。

范围接口以 `offset` 和 `count` 指定字节区间。偏移等于缓冲区长度时，零长度范围有效。

| 函数 | 结果 |
| --- | --- |
| `equal_byte_ranges(left, left_offset, right, right_offset, count) -> ByteRangeComparison` | `Equal`、`NotEqual` 或 `OutOfBounds` |
| `find_byte(buffer, offset, count, byte) -> FindByte` | 首次匹配的绝对偏移 `Found(u32)`、`NotFound`、`OutOfBounds` 或 `InvalidByte` |
| `append_bytes(destination, allocator, source, offset, count) -> AppendBytes` | `Complete`、`OutOfBounds`、`LimitExceeded` 或 `AllocationFailed`。失败时目标的长度和内容保持原样 |

`append_bytes` 对目标使用独占借用，对来源使用共享借用，并声明 `allocate` 和 `foreign`。比较和查找声明 `foreign`。

## `std::fs`

`empty_file() -> own File` 创建一个空句柄。通过独占借用打开和读取文件，最后传给 `close_file` 消费。路径是 `ByteBuffer` 中的完整字节序列，按宿主文件系统规则解析。空路径及含 NUL 的路径返回 `InvalidPath`。

| 函数 | 结果 |
| --- | --- |
| `open_read(file, path) -> OpenFile` | `Opened`、`AlreadyOpen`、`InvalidPath`、`NotFound`、`PermissionDenied`、`AllocationFailed` 或 `IoError`。打开失败后空句柄可重试，已打开的句柄保留原文件及位置 |
| `read_file_to_end(file, buffer, allocator, limit) -> ReadToEnd` | 沿用 `std::io::read_to_end` 的总长度上限、前缀保留和续读语义 |
| `read_file_bytes(file, buffer, allocator, count) -> ReadBytes` | 沿用 `std::io::read_bytes_from` 的读取语义 |
| `close_file(file: own File) -> bool` | 成功关闭或消费空句柄时返回 `true`。关闭报错时返回 `false`，句柄已消费 |

从 `std::io` 导入 `ReadToEnd` 和 `ReadBytes` 进行模式匹配。读取空句柄返回 `IoError`。`empty_file` 声明 `foreign`。打开和读取声明 `allocate`、`block`、`foreign`、`io` 和 `nondeterministic`。关闭声明 `block`、`foreign`、`io`、`nondeterministic` 和 `release`。

## `std::collections`

容器是需要显式释放的拥有资源。类型参数使用当前 `Copy` 泛型支持的类型，包括 `bool`、无符号整数、`usize` 与 `unit`。例如，用 `empty_array_list[u32]()` 创建 `own ArrayList[u32]`。查询使用共享借用，修改使用独占借用。创建空容器不分配存储。首次分配后，容器保存扩容和释放所需的分配器状态。

| 类型 | 创建与释放 | 基础操作 |
| --- | --- | --- |
| `ArrayList[T]` | `empty_array_list`、`release_array_list` | `array_list_len(list)` 返回元素数。 `array_list_reserve(list, allocator, capacity)` 预留总容量，`array_list_append(list, allocator, value)` 追加元素。 `array_list_get(list, index, output)` 按零起始索引读取，`array_list_pop(list, output)` 移出末尾元素。用 `len` 和 `get` 可按顺序遍历。 |
| `HashMap[K, V]` | `empty_hash_map`、`release_hash_map` | `hash_map_len(map)` 返回键数。 `hash_map_put(map, allocator, key, value)` 插入或覆盖，`hash_map_get(map, key, output)` 查找，`hash_map_remove(map, key)` 删除，`hash_map_next(map, cursor, key, value)` 逐项读出键和值。标量键按值比较。 |
| `StringHashMap[V]` | `empty_string_hash_map`、`release_string_hash_map` | `string_hash_map_len`、`string_hash_map_put`、`string_hash_map_get`、`string_hash_map_remove` 沿用标量键版本的参数顺序，键使用共享借用的 `ByteBuffer`。 `string_hash_map_next(map, cursor, key, allocator, value)` 将下一项的键复制到调用方的缓冲区，并写出值。 |

字符串键按完整字节内容比较，支持空键及含 NUL 的键。插入新键时表复制字节，调用方可随后修改或释放输入缓冲区。迭代使用调用方提供的 `u32` 游标，从零开始。遍历顺序未指定，修改表后须从零重新遍历。

除长度和字符串遍历外，表内的基础操作返回 `bool`。`false` 表示分配或容量失败、索引越界、容器为空、键不存在或迭代结束，具体取决于操作。字符串遍历返回 `StringHashMapNext::Entry`、`End` 或 `AllocationFailed`。操作失败时保留原有数据和输出参数，遍历结束时保留游标和输出参数。

各操作都声明 `foreign`。预留、追加、插入和字符串遍历还声明 `allocate`。释放容器和删除字符串键还声明 `release`。

原生构建支持 Linux x86-64。手动链接 `build --emit-llvm` 生成的 `std::bytes`、`std::collections`、`std::fs` 或 `std::io` 程序时，将 [io.c](io.c) 一起传给 Clang。

## `std::process`

Linux x86-64 上可以按路径启动子进程。第一个参数同时用作可执行文件路径和 `argv[0]`。其余参数按添加顺序传入，支持空参数和含空格的参数。路径相对于当前工作目录解析，子进程继承当前环境和标准流。参数直接传给可执行文件，PATH 查找和 shell 展开由调用方决定。

| 接口 | 结果 |
| --- | --- |
| `empty_command()` | 返回空的 `own Command` |
| `push_arg(command, allocator, arg)` | 将借用的 `ByteBuffer` 复制到命令。返回 `Added`、`ContainsNul` 或 `AllocationFailed`。失败时保留原参数列表 |
| `release_command(move(command))` | 释放参数列表。启动调用返回后即可释放 |
| `empty_child()` | 返回空的 `own Child` |
| `spawn(command, child)` | 共享借用命令，独占借用子进程句柄。返回 `Started`、`AlreadyRunning`、`InvalidProgram` 或携带 POSIX 错误码的 `Failed(u32)`。失败时保留原句柄 |
| `wait(move(child))` | 消费句柄并等待子进程退出。返回 `Empty`、`Exited(u32)`、`Signaled(u32)` 或携带 POSIX 错误码的 `Failed(u32)` |

`spawn` 要求 `effects(allocate, block, foreign, io, nondeterministic, spawn)`，`wait` 要求 `effects(block, foreign, nondeterministic, release, sync)`。`AlreadyRunning` 表示句柄仍持有上一次启动的子进程，即使子进程已经退出，也要用 `wait` 回收。

## `std::thread`

Linux x86-64 上可以用 `&worker` 将无效果的 Akrilogos 函数用作线程入口。入口按值接收并返回一个 `u32`。调用可在首次等待前启动多个独立的线程句柄。

| 接口 | 结果 |
| --- | --- |
| `empty_thread()` | 返回空的 `own Thread` |
| `spawn(thread, allocator, entry, input)` | 独占借用线程句柄，共享借用分配器，按值传递 `ThreadEntry` 与输入。返回 `Started`、`AlreadyRunning` 或携带 POSIX 错误码的 `Failed(u32)`。失败时保留原句柄 |
| `join(move(thread))` | 消费句柄并等待线程结束。返回 `Empty`、`Returned(u32)` 或携带 POSIX 错误码的 `Failed(u32)` |

`spawn` 要求 `effects(allocate, foreign, nondeterministic, spawn)`，`join` 要求 `effects(block, foreign, nondeterministic, release, sync)`。`AlreadyRunning` 表示句柄仍持有上一次启动的线程，即使线程已经返回，也要用 `join` 回收。
