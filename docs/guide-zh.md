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
    current = current + step;
    return current;
}
```

## 显式边界与受约束推导

函数参数、返回类型、资源所有权和借用权限属于接口契约，必须写在签名中。调用者需要从签名判断传入什么、函数能如何访问它，以及结果如何使用。导入也必须通过 `use` 明确写出，函数不会自动获得未声明的依赖或运行时能力。

局部 `let` 和 `var` 可以根据初始化表达式推断类型。推导必须有唯一且通过检查的结果，不能绕过所有权、借用、生命周期或类型规则。比如前面的 `current` 根据 `value` 推断为 `u32`。

函数省略 `effects(...)` 时，编译器按效果集合为空来检查，相当于要求函数保持无外部效果。这样的函数可以直接调用其他无效果函数。若它调用声明了效果的函数，或执行需要效果的任务操作，编译器会报 `E001`，并在操作处列出缺少的效果。确实需要效果的函数必须在签名列出完整的效果上限，调用者也必须声明覆盖被调用函数的效果。

因此可以省略编译器能够安全推导的局部信息，同时让调用边界和外部行为保持可检查、可见。推导不自动增加权限、不引入依赖，也不改变所有权行为。

整数类型包括 `u8`、`u16`、`u32`、`u64` 和目标相关宽度的 `usize`。浮点类型为 `f32` 和 `f64`。可以直接写 `+`、`-`、`*`、`/` 和一元负号。无符号整数的加、减、乘和取负按类型位宽回绕，例如 `255u8 + 1` 等于 `0u8`。整数除零会在运行时触发陷阱。浮点运算遵循 IEEE 754。数值比较支持 `==`、`!=`、`<`、`<=`、`>` 和 `>=`，返回 `bool`。

条件语句与值表达式都支持 `if`：

```ak
fn larger(left: u32, right: u32) -> u32 {
    return if left < right { right } else { left };
}
```

### 向量和矩阵

[完整示例](../examples/math.ak)可以用 `ak build examples/math.ak -o target/math` 编译。运行时，所有计算结果符合预期就会返回 `0`。

非空结构体的所有字段具有同一数值类型时，两个同类型的值可以逐分量加减乘除，也可以逐分量取负。标量放在左边或右边都可以，运算保留书写顺序。例如 `s / v` 用 `s` 分别除以 `v` 的每个分量。写 `2 * v` 时，编译器根据分量类型推断 `2` 的类型。同类型向量或矩阵支持 `==` 和 `!=`，所有分量都相等时两个值才相等。大小比较使用标量。

```ak
use std::math::vec2;
use std::math::vec3;
use std::math::dot3;
use std::math::cross3;
use std::math::matrix2;
fn main() -> u32 {
    let a = vec3(1.0f32, 0.0f32, 0.0f32);
    let b = vec3(0.0f32, 1.0f32, 0.0f32);
    let v = -a + 2 * b;
    let normal = cross3(a, b);
    let m = matrix2(1.0f32, 2.0f32, 3.0f32, 4.0f32);
    let p = m @ vec2(1, 2);
    if dot3(v, normal) == 0 and p == vec2(5, 11) and (m @ m).m01 == 10 {
        return 0;
    }
    return 1;
}
```

`a * b` 表示逐分量乘法，`a @ b` 表示同类型方阵的行列乘法。字段名 `m01` 表示第 0 行第 1 列。`m @ v` 将向量视为列向量，`v @ m` 将向量视为行向量。向量须按维数使用 `x`、`y`、`z`、`w` 中的前一至四个字段。点积使用 `dot2`、`dot3` 或 `dot4`，三维叉积使用 `cross3`。详见[运算符优先级和类型规则](syntax.md#operators-and-precedence)。

### 枚举与分支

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

## 切片与视图

`&[T]` 共享一段连续元素，`&mut [T]` 独占这段元素并允许写入。切片只保存首地址和 `u32` 元素个数。创建切片、取子切片和分割都不复制元素。用 `borrow(data)` 或 `borrow_mut(data)` 将固定数组临时借给函数。

```ak
fn sum(items: &[u32]) -> u32 {
    var total = 0;
    for item in items {
        total = total + item;
    }
    return total;
}

fn duplicate_half[T: Copy](items: &mut [T], middle: u32) -> bool {
    match split_slice_at(move(items), middle) {
        .Split(left, right) {
            return slice_copy(right, left);
        }
        .OutOfBounds {
            return false;
        }
    }
}
```

`slice_len(items)` 取得长度，`items[i]` 访问单个元素。子切片 `items[lo..hi]` 包含下界，排除上界。独占切片要用 `move(items)[lo..hi]` 转移访问权。索引或区间越界会触发运行时陷阱。需要处理无效分割点时，用上例中的 `split_slice_at` 匹配失败分支。

编译器能证明分割后的两段互不重叠，即使分割点到运行时才能确定。也可以直接写 `match split_slice_at(borrow_mut(data), middle)`，这时子切片只能在成功分支中使用。对于已知的区间，也可以在 `region 'r` 内直接从同一数组或切片创建 `slice_from_mut['r](data, 0, 3)` 和 `slice_from_ref['r](data, 3, 6)`。区间重叠且存在写权限时，编译器会拒绝同时使用这两段切片。

`slice_fill(dst, value)` 批量填充，`slice_copy(dst, src)` 将整个来源复制到目标开头。目标过短时返回 `false`，保持原有内容。按值读取、按值遍历、填充和复制要求元素满足 `Copy`。

用 `for borrow item in items` 逐个借用元素，就能访问不可复制的资源。用 `for borrow_mut item in items` 可以原地更新独占切片。每次迭代结束时，当前元素的借用也随之结束。

```ak
fn increment(items: &mut [u32]) -> unit {
    for borrow_mut item in items {
        *item = *item + 1;
    }
    return unit;
}
```

返回切片的函数用 `from(items)` 声明来源。可运行的[完整示例](../examples/slices.ak)和[切片操作说明](slices.md)涵盖命名借用、空切片和字节视图互操作。

## 泛型与静态分发

函数和结构体在名字后用方括号声明类型参数。`[T]` 允许传递任意受支持的值类型。函数体只能依赖声明中保证的能力，例如 `T: Copy` 允许重复读取，`T: Integer`、`T: Float` 和 `T: Numeric` 分别允许无符号整数、浮点数和两者的并集。多个约束用 `+` 连接。标准库容器要求 `Scalar`，它涵盖全部数值类型以及 `bool` 和 `unit`。

```ak
struct Pair[T: Numeric] {
    first: T, second: T
}

fn sum[T: Numeric](p: Pair[T]) -> T {
    return p.first + p.second;
}

trait Score {
    fn score(p: &Self) -> u32;
}

impl Score for Pair[u32] {
    fn score(p: &Self) -> u32 {
        return *p.first + *p.second;
    }
}

fn read[T: Score](p: &T) -> u32 {
    return Score::score(p);
}

fn main() -> u32 {
    let pair = Pair { first: 20u32, second: 22 };
    return if sum(pair) == 42 { read(borrow(pair)) } else { 1 };
}
```

这里 `Pair` 的两个字段必须具有相同类型。第一个字段给出了 `u32`，第二个字段的字面量随之推断为 `u32`。调用 `Score::score(p)` 时，编译器根据 `Self` 选择唯一实现，并生成直接调用。也可以写成 `Score::score[Pair[u32]](p)`。

如果没有 `Copy` 保证，按值接收的参数需要用 `move` 转交，例如 `fn identity[T](x: T) -> T { return move(x); }`。若只需查看内容，优先使用借用。泛型实现写作 `impl[T: Score] Score for Box[T] { ... }`。同一接口的实现不能重叠。

单态化按函数或实现方法的声明、保留的类型实参和编译期实参去重。生命周期与仅用于标记的类型参数在检查后擦除。相同实例的递归调用会复用已有符号。每个定义最多生成 1,024 个不同实例。详见[单态化规则](language-core.md#compile-time-values-and-monomorphization)和[跨模块示例](../examples/generics/main.ak)。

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
