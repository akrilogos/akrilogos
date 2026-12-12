# Akrilogos 入门指南

本指南带你从第一个程序开始，逐步了解 Akrilogos 的包、类型、所有权、借用、效果和标准库。它面向第一次接触本语言的读者。完整语法与静态规则见[核心语法](syntax.md)和[核心语言模型](language-core.md)。

Akrilogos 是一种系统编程语言。它让资源所有权、借用范围和外部效果出现在源代码与函数接口中，并由编译器静态检查。语言和工具也提供结构化诊断、规范化格式与可重放验证，便于人和代码生成工具共同维护程序。

## 安装与创建项目

需要 Rust 工具链和本地 C/LLVM 工具链。项目编译原生可执行文件时需要 Clang 15 或更新版本，以及目标平台对应的系统链接工具。

从 Akrilogos 仓库安装命令行工具：

```bash
cargo install --path . --locked
```

确保 Cargo 的二进制目录位于 `PATH`，然后创建项目：

```bash
ak new hello
cd hello
```

项目包含 `Ak.toml` 清单和 `src/main.ak` 入口文件。常用命令如下：

```bash
ak check
ak run
ak build --release
```

`ak check` 执行静态检查，`ak run` 构建并运行主程序，`ak build` 生成可执行文件。命令默认从当前目录向上查找 `Ak.toml`。需要指定清单时使用 `--manifest-path`。运行 `ak help` 或 `ak help <命令>` 查看命令选项。

也可以直接检查或构建独立源文件：

```bash
ak check path/to/file.ak
ak run path/to/file.ak
ak build path/to/file.ak -o ./program
```

## 编写第一个程序

Akrilogos 源文件使用 `.ak` 扩展名。一个最小入口如下：

```ak
fn main() -> u32 {
    return 0;
}
```

`main` 返回 `u32` 时，该值成为进程退出状态。也可以返回 `unit`，此时退出状态为 0。用 `ak run` 运行项目，或用 `ak build` 后运行生成的可执行文件。

下面的示例调用标准输出接口：

```ak
use std::io::println_to;
use std::io::release_stdout;

fn main(output: own Stdout) -> u32 effects(block, foreign, io, nondeterministic) {
    let printed = println_to(borrow(output), "Hello, World!");
    release_stdout(move(output));
    return if printed { 0 } else { 1 };
}
```

`use` 导入需要的标准库函数。入口参数 `own Stdout` 表明程序拥有标准输出句柄。`borrow(output)` 暂时借用句柄供 `println_to` 使用，之后 `move(output)` 把句柄交给释放函数。`effects(...)` 声明函数及其调用可能产生的效果。效果集合必须覆盖函数体和被调用函数的要求。

标准库中的 `println` 也可以使用进程标准输出的原型接口。显式流句柄版本适合需要清楚表达资源传递的代码。更多接口见[标准库参考](../stdlib/README.md#stdio)。

## 值、类型与控制流

变量用 `let` 或 `var` 声明。`let` 绑定不可重新赋值，`var` 绑定可以重新赋值。类型通常由初始值推断，也可以显式标注。

```ak
fn increment(value: u32) -> u32 {
    let step: u32 = 1;
    var current = value;
    current = add_wrapping_u32(current, step);
    return current;
}
```

整数类型包括 `u8`、`u16`、`u32`、`u64` 和目标相关宽度的 `usize`。浮点类型为 `f32` 和 `f64`。Akrilogos 的核心语法用标准库函数表达算术操作，例如 `add_wrapping_u32` 表示模 2³² 加法。

条件语句与值表达式都支持 `if`：

```ak
fn larger(left: u32, right: u32) -> u32 {
    return if less_u32(left, right) { right } else { left };
}
```

`match` 对枚举进行穷尽分支。每个变体必须且只能出现一次：

```ak
enum ReadResult {
    Byte(u8),
    End,
    Failed
}

fn byte_or_zero(result: ReadResult) -> u32 {
    match result {
        .Byte(value) { return value; }
        .End { return 0; }
        .Failed { return 0; }
    }
}
```

编译器会检查所有分支的类型、控制流和资源责任。

## 所有权与资源释放

拥有的资源使用 `own` 标记，例如 `own ByteBuffer`。资源在任一时刻有明确的所有者。将资源传给另一个函数或从函数返回时，使用 `move(name)` 显式转移所有权：

```ak
fn forward(buffer: own ByteBuffer) -> own ByteBuffer {
    return move(buffer);
}
```

转移之后，原绑定不再可用。每个可达的函数出口都必须履行仍持有的资源释放责任。标准库提供与资源对应的释放函数，例如 `release_byte_buffer`。这让资源管理发生在静态检查期间，而不是依赖垃圾回收器。

复制类型（例如整数和布尔值）读取时会复制值。拥有的资源与独占引用不能隐式复制，必须明确转移。

## 借用与区域

借用让函数暂时访问资源而不取得所有权。`&'r T` 是共享引用，`&'r mut T` 是独占引用。共享借用允许读取，独占借用允许修改，并要求在其有效期间没有冲突访问。

```ak
fn read_value['r](value: &'r u32) -> u32 {
    return *value;
}

fn use_value(value: u32) -> u32 {
    return read_value(borrow(value));
}
```

区域用 `region 'name { ... }` 为借用指定明确的生命周期范围。编译器根据最后一次可达使用跟踪借用活跃期，并拒绝与之冲突的访问。函数返回引用时，签名需要用 `from(parameter)` 指出结果可能来自哪些参数。完整规则和示例见[借用与生命周期](language-core.md#borrowing-and-lifetimes)。

## 函数接口与效果

函数签名描述参数、返回类型、所有权、生命周期来源和效果。调用者只能依赖接口中公开的信息，编译器会据此检查跨模块调用。

效果写在函数签名末尾，例如：

```ak
fn write_message(output: &'r Stdout, text: Str) -> bool effects(block, foreign, io, nondeterministic) {
    return println_to(output, text);
}
```

可用效果包括分配、释放、阻塞、外部调用、输入输出、非确定性、同步等。调用带有效果要求的函数时，当前函数的效果上限必须覆盖这些要求。调用 C 函数还必须放在 `unsafe { ... }` 中，并声明 `foreign` 效果。`unsafe` 用于标出需要调用者或包装函数保证的边界条件。

## 模块与包依赖

源模块通过 `mod` 声明。每个模块对应一个源文件，公开给外部模块的函数或模块使用 `pub`：

```ak
mod math;
use math::answer;

fn main() -> u32 {
    return answer();
}
```

依赖包在 `Ak.toml` 中声明。路径依赖指向本地包，Git 依赖固定到完整提交哈希。依赖包的公开根模块位于 `src/lib.ak`，使用依赖键导入公开项目。仓库 README 的[命令行与依赖说明](../README.md#command-line)包含清单格式与工作流。

## 标准库

标准库以 `std::` 开头，通过 `use` 显式导入。当前模块包括数字与数学、字节缓冲区、文件、网络、HTTP、密码学、集合、线程、进程和标准输入输出等。模块能力与平台要求见[标准库接口参考](../stdlib/README.md)。

示例：

```ak
use std::num::min_u32;

fn smaller(left: u32, right: u32) -> u32 {
    return min_u32(left, right);
}
```

## 格式化、诊断与验证

`ak fmt path/to/file.ak` 将源代码写成规范格式并保留注释。`ak check --json` 输出机器可读诊断，适合编辑器与自动化工具消费。规则编号稳定，可用来定位对应的语义约束。

`ak snapshot` 记录一次检查的源文件和诊断，`ak replay` 使用保存的输入重新执行检查，适合复现问题和验证修复。包级快照会保存加载到的项目源码，因此重放不依赖原始工作树。详见[自动化验证](verification.md)。

## 下一步

- 阅读[核心语法](syntax.md)了解完整语法、模块、C 导入与异步任务。
- 阅读[核心语言模型](language-core.md)了解所有权、借用、效果、泛型和并发。
- 阅读[模块与 ABI](modules-and-abi.md)和[构建与缓存](build-and-cache.md)了解接口与构建行为。
- 查看仓库中的 [examples](../examples/) 和 [stdlib](../stdlib/) 目录，阅读可运行代码与标准库实现。

本指南描述当前原型中已经实现的使用方式。设计文档中标注为 extension 或 roadmap 的内容属于后续方向，不能视为当前编译器已支持的功能。
