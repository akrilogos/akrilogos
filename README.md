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

根文件中的入口为 `fn main() -> unit` 或 `fn main() -> u32`。`unit` 对应退出状态 0，`u32` 交由宿主系统按进程退出状态处理。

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

## 与 Rust 对照的运行基准

在装有 Python 3、Cargo、rustc 和 Clang 的 Linux 主机上，从仓库根目录运行。

```bash
python3 benchmarks/run.py
python3 benchmarks/run.py --check
```

四个用例分别测量整数递推、数据依赖的有界搜索、通过共享和可变借用更新状态，以及固定深度的树遍历。整数递推按 1024 步和 16 步合并仿射变换，搜索展开至 16 次尝试，树遍历按深度展开并合并最底层叶节点。借用用例还覆盖 `Copy` 泛型和编译期布尔参数。 [Akrilogos 实现](benchmarks/kernels.ak) · [Rust 实现](benchmarks/kernels.rs)

脚本通过 Akrilogos 的 `build --emit-llvm` 生成 IR，再在同一模块附加仅用于基准的 LLVM 入口。Clang 和 rustc 均按优化级别 3 构建动态库，并分别使用 `-march=native` 和 `-C target-cpu=native` 针对本机 CPU 优化。脚本在同一进程内用相同的 `u32` 种子和轮数交替调用两种实现，每个用例独立校准轮数，最多取 `u32` 的上限，报告两边的耗时中位数、比值及校验值。`AK / Rust` 大于 1 表示 Akrilogos 耗时更长。计时涵盖内核及一次动态库调用。可用 `--samples`、`--target-ms` 和 `--seed` 调整采样，也可用 `--check` 单独运行固定校验向量。 [运行脚本](benchmarks/run.py)

### 内存占用和可执行文件大小

```bash
python3 benchmarks/run.py --footprint
python3 benchmarks/run.py --footprint --check
```

该模式还需要 `strip` 和 Linux 的 `/proc`。脚本使用相同的 C 输入输出驱动，将四个内核分别构建为 Akrilogos 和使用标准库的 Rust 可执行文件。两边均使用优化级别 3 并针对本机 CPU 优化，文件大小按剥离符号后的 ELF 字节数统计。

每个样本启动一个独立进程，每项运行 250,000 轮并校验结果。脚本报告峰值驻留内存（`VmHWM`）和计算完成时的驻留内存（`smaps_rollup` 中的 `Rss`）的中位数，包含启动代码和驻留的共享库页面。
