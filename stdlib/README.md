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

原生构建支持 Linux x86-64。标准流随进程提供。读写和刷新函数要求调用方声明 `effects(block, foreign, io, nondeterministic)`。缓冲读取还要求 `allocate`。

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

输出可能被缓冲。程序可检查 `flush_stdout` 的返回值以发现刷新时的写入错误。

## `std::bytes`

`Allocator` 和 `ByteBuffer` 是不透明资源。程序通过 `own` 持有它们，通过显式借用访问，并用对应的释放函数消费拥有值。

| 函数 | 行为及结果 |
| --- | --- |
| `system_allocator() -> own Allocator` | 取得系统分配器句柄 |
| `release_allocator(allocator: own Allocator) -> unit` | 消费分配器句柄 |
| `empty_byte_buffer() -> own ByteBuffer` | 创建零长度缓冲区，首次写入时才分配存储 |
| `release_byte_buffer(buffer: own ByteBuffer) -> unit` | 消费缓冲区并释放存储 |
| `byte_len['r](buffer: &'r ByteBuffer) -> u32` | 返回字节数 |
| `byte_at['r](buffer: &'r ByteBuffer, offset: u32) -> u32` | 返回 0 至 255 的字节值，越界时返回 256 |
| `append_byte['b, 'a](buffer: &'b mut ByteBuffer, allocator: &'a Allocator, byte: u32) -> bool` | 追加一个字节。字节值超出范围、达到最大长度或扩容失败时返回 `false`，原有字节和长度保持不变 |

所有函数都要求 `foreign`，`append_byte` 还要求 `allocate`，`release_byte_buffer` 还要求 `release`。首次分配时，缓冲区取得系统分配器的状态，用于后续扩容和释放。分配器句柄可先于缓冲区释放。

原生构建支持 Linux x86-64。手动链接 `build --emit-llvm` 生成的 `std::bytes` 或 `std::io` 程序时，将 [io.c](io.c) 一起传给 Clang。
