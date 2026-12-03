# Akrilogos

Akrilogos 是原生面向 AI 生成、修改和验证的系统编程语言。源码、模块接口和机器可读的诊断共同构成工具契约。给定待修改的函数和它直接依赖的接口，工具应能判断改动需要满足哪些约束，并依据可复现的检查结果继续修改。

- **原生面向 AI**。为每个核心操作提供一种规范写法、显式接口、稳定的规则编号和结构化诊断。
- **无隐式语义**。类型、复制、移动、借用、解引用、释放和错误控制流在源码中可见。
- **无语法糖**。核心构造各有独立语义，格式化器输出规范写法。
- **无 GC**。所有权决定资源责任，释放是显式操作。
- **强静态约束**。编译器检查类型、所有权、借用及接口声明，按明确的语言规则接受或拒绝程序。
- **强局部隔离与局部语义可预测性**。给定函数体和直接依赖接口，可以确定它能读写哪些状态、消耗哪些资源、返回引用来自哪里，以及它和下游调用可能产生哪些外部效果。
- **运行性能不输 C**。在同目标、同语义、同算法的发布基准上逐项对照 C。静态所有权、生命周期和效果约束在编译后擦除。
- **编译快**。以函数为检查和代码生成粒度，用分层接口和精确依赖限制重编译范围。
- **自动化验证闭环**。候选改动经过规范检查、受影响的测试和必要的构建验证。诊断回到下一轮修改，验证结果绑定到实际检查的输入。

设计以语言规范为基线。 [设计文档索引](docs/README.md) · [核心语法](docs/syntax.md) · [自动化验证](docs/verification.md)

## 原型命令

仓库中的编译器原型提供以下入口。

```bash
cargo test
cargo run -- check path/to/file.ak
cargo run -- check --json path/to/file.ak
cargo run -- build path/to/file.ak -o ./program
cargo run -- build --release path/to/file.ak -o ./program
cargo run -- build --emit-llvm path/to/file.ak -o ./program.ll
cargo run -- fmt path/to/file.ak
cargo run -- snapshot path/to/file.ak > case.json
cargo run -- replay case.json
```

`fmt` 将保留注释的规范格式写到标准输出。JSON 诊断中的路径相对于运行命令的工作目录。`snapshot` 保存单文件源码、目标 `usize` 位宽和预期诊断报告，`replay` 可直接用保存的源码重检。

命令行使用宿主 `usize` 位宽。嵌入前端时，可通过 `check_source_with_options` 指定目标位宽和示例环境提供的资源类型，例如核心语法中的 `Item`。能力授予和带消费契约的外部原语接口仍待实现。

## 编译与运行

`check` 和 `build` 接受一个根文件，并加载其显式声明的源码模块。`build` 先运行静态检查，再将源码模块一起编译为宿主平台的可执行文件。原生构建需要 PATH 上的 Clang 15 或更新版本，以及系统链接工具。`--release` 启用 LLVM 的 `-O2` 优化。`--emit-llvm` 将整个程序输出为一份文本 LLVM IR，可用于检查没有入口的程序，也可以在已有兼容入口时交给 Clang 链接。这种模式无需安装 Clang。省略 `-o` 时，产物默认写到根文件所在目录，沿用根文件主名和目标产物的扩展名。

根文件中的入口 `main` 返回 `unit` 或 `u32`。`unit` 对应退出状态 0，`u32` 交由宿主系统按进程退出状态处理。导入 `std::io` 的程序还可以在入口声明 `own Stdin`、`own Stdout` 和 `own Stderr` 参数，每种至多一个。 [标准流接口](stdlib/README.md#stdio)

在同一目录保存以下两个文件，然后运行 `cargo run -- build main.ak -o ./program`。执行 `./program` 的退出状态为 42。

`main.ak`

```ak
mod math;
use math::answer;
fn main() -> u32 {
    return answer();
}
```

`math.ak`

```ak
pub fn answer() -> u32 {
    return add_wrapping_u32(20u32, 22u32);
}
```

当前后端支持核心标量、局部变量、控制流、跨文件函数调用、词法借用以及泛型和编译期参数实例化。独立编译单元的链接、资源布局和发布 C ABI 属于后续阶段。 [源码模块规则](docs/syntax.md#源码模块)

### 调用 C 库

Linux x86-64 原型支持用 `extern "c" fn` 声明 C 函数。原生构建可重复使用 `--c-source <path>` 编译适配器，并通过 `--link-lib <name>` 链接系统搜索路径中的库。路径相对于当前工作目录，库名填写链接选项 `-l` 后的部分。

安装 zlib 开发头文件和库后，从仓库根目录构建并运行 CRC-32 示例。程序校验空输入和字节 `a` 的结果，成功时以状态码 0 退出。

```bash
cargo run -- build --c-source examples/zlib/crc32.c --link-lib z -o /tmp/akrilogos-crc32 examples/zlib/main.ak
/tmp/akrilogos-crc32
```

示例通过只读借用传入一个字节。C 适配器使用固定读取长度，并依据 `zlib.h` 处理库的类型。 [C 导入规则](docs/syntax.md#c-导入) · [C 边界契约](docs/modules-and-abi.md#c-导入)

## 标准库

用 `use std::<模块>::<函数>;` 导入编译器自带的标准库。例如，`use std::num::min_u32;` 将 `min_u32` 引入当前文件。Linux x86-64 上，`build` 会自动链接所导入标准库模块需要的 C 运行时和线程库。

| 模块 | 接口 |
| --- | --- |
| `std::num` | 五种无符号整数的比较、最小值、最大值、回绕加减乘和饱和加减 |
| `std::ascii` | ASCII 字符分类和大小写转换 |
| `std::mem` | 通过独占借用交换或替换 `Copy` 值 |
| `std::bytes` | 显式分配器、可复用的字节缓冲区、带边界检查的索引、范围比较、查找、批量追加 |
| `std::collections` | 动态数组、标量键哈希表和字符串键哈希表 |
| `std::io` | 标准流句柄、批量读取、写入范围及短写报告 |
| `std::fs` | 按字节路径只读打开文件、限长读取、显式关闭 |
| `std::process` | 构造参数列表、按路径启动子进程、等待退出 |
| `std::thread` | 启动原生线程、等待线程并取得返回值 |

[导入规则](docs/syntax.md#标准库) · [函数签名和返回值](stdlib/README.md)

## 自举实验

自举从一个用 Akrilogos 实现的词法分析器开始。Rust 编译器负责构建它，词法分析器通过标准库缓冲输入、扫描字节并写出记号。Linux x86-64 上可用 Clang 构建，再让词法分析器读取自己的源码。

```bash
cargo build
cargo run -- build bootstrap/lexer.ak -o target/bootstrap-lexer
target/bootstrap-lexer < bootstrap/lexer.ak
cargo test bootstrap_lexer_matches_the_rust_lexer
```

输入为 UTF-8 源码，最多 2³²−2 字节。输出每行记录 `kind start end`，区间按字节计数且右端点不包含在内。类别 0 至 9 依次表示 EOF、标识符、生命周期、带类型的整数、关键字、箭头、路径分隔符、无效记号、C ABI 标记和注释。单字符符号使用其 ASCII 值。关键字和整数后缀可从源码区间取回，整数范围仍由类型检查负责。Rust 测试逐项比较记号类别和区间，语料包含自举词法分析器源码及词法边界用例。 [自举路线](docs/prototype-roadmap.md#阶段五-自举与自实现后端)

退出码 0 表示成功，1 表示读取失败，2 表示输入超出上限，3 表示分配失败，4 表示写入或刷新失败。

## 与 Rust、Go、Zig、C 对照的运行基准

在装有 Python 3、Cargo、rustc、Clang、Go（含 cgo）和 Zig（含 LLVM 后端）的 Linux 主机上，从仓库根目录运行。

```bash
python3 benchmarks/run.py
python3 benchmarks/run.py --check
```

四个用例分别测量整数递推、数据依赖的有界搜索、通过引用或指针更新状态，以及固定深度的树遍历。整数递推按 1024 步和 16 步合并仿射变换，搜索展开至 16 次尝试，树遍历按深度展开并合并最底层叶节点。Akrilogos 的状态更新用例还覆盖共享和可变借用、`Copy` 泛型及编译期布尔参数。 [Akrilogos 实现](benchmarks/kernels.ak) · [Rust 实现](benchmarks/kernels.rs) · [Go 实现](benchmarks/go/kernels.go) · [Zig 实现](benchmarks/kernels.zig) · [C 实现](benchmarks/kernels.c)

脚本为 Akrilogos 生成 LLVM IR，并附加仅用于基准的入口。Akrilogos 和 C 使用 Clang 的 `-O3 -march=native`，Rust 使用 `-C opt-level=3 -C target-cpu=native`，Zig 使用 `-O ReleaseFast -mcpu=native -fllvm`，Go 使用工具链的默认优化与 CPU 目标。

脚本在同一进程内轮换调用顺序，五种实现使用相同的 `u32` 种子和轮数。每个用例按耗时最长的实现校准轮数，最多取 `u32` 的上限。表格报告各实现的耗时中位数、`AK / Rust` 比值及共同的校验值。计时涵盖内核及一次动态库调用，Go 的调用还经过 cgo。可用 `--samples`、`--target-ms` 和 `--seed` 调整采样，也可用 `--check` 单独运行固定校验向量。 [运行脚本](benchmarks/run.py)

### 内存占用和可执行文件大小

```bash
python3 benchmarks/run.py --footprint
python3 benchmarks/run.py --footprint --check
```

该模式还需要 `strip` 和 Linux 的 `/proc`。Akrilogos、Rust、Zig 和 C 共用同一份 C 输入输出驱动，Go 使用标准库实现相同的输入输出协议，并关闭 cgo 构建可执行文件。各语言沿用上述优化和 CPU 设置，文件大小按剥离符号后的 ELF 字节数统计。

每个样本启动一个独立进程，每项运行 250,000 轮并校验结果。脚本报告峰值驻留内存（`VmHWM`）和计算完成时的驻留内存（`smaps_rollup` 中的 `Rss`）的中位数，包含启动代码和驻留的共享库页面。
