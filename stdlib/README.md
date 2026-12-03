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

原生入口 `main` 可以接收 `own Stdin`、`own Stdout`，每种至多一个，按参数顺序传入。程序通过共享借用把读写权限传给下游函数，再用 `release_stdin`、`release_stdout` 消费句柄。两个消费操作都要求 `foreign`，底层流由 C 运行时管理。需要确认输出成功的调用方应在消费句柄前调用 `flush_output`。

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

输出可能被缓冲。程序可检查 `flush_output` 或 `flush_stdout` 的返回值以发现刷新时的写入错误。批量写入的返回值只描述本次调用期间流接受的前缀。后续刷新失败时，已实际送达的字节数未知。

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

原生构建支持 Linux x86-64。手动链接 `build --emit-llvm` 生成的 `std::bytes` 或 `std::io` 程序时，将 [io.c](io.c) 一起传给 Clang。
