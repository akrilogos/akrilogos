# 核心语法

本章定义原型的核心语法，包括带标量载荷的枚举和穷尽分支。示例中的内建算术操作和库接口使用普通函数调用形式。

## 词法

源文件使用 UTF-8。标识符匹配 `[A-Za-z_][A-Za-z0-9_]*`，区分大小写。生命周期标记匹配 `'[A-Za-z_][A-Za-z0-9_]*`，其名称同样避开关键字。`typed_integer` 由 `0` 或以非零数字开头的十进制数字序列，以及紧接的类型后缀组成，例如 `0u32` 和 `16usize`。首版后缀为 `u8`、`u16`、`u32`、`u64` 和 `usize`。扫描器按最长匹配读取记号。整数后缀后必须结束该记号，`12u32x` 触发词法错误。字面量须在目标类型的取值范围内，`usize` 的宽度由目标决定。

ASCII 的空格、制表、CR 和 LF，以及以 `//` 开始到行末的注释可以分隔词法单元。换行只分隔词法单元。模块声明、导入、外部函数声明、绑定声明、赋值、表达式语句和跳转以分号结束，控制流语句由匹配的右花括号结束。关键字为 `pub extern fn enum mod use crate from effects comptime own mut unit let var if match else loop break continue return region copy move borrow borrow_mut true false`。

## EBNF

引号表示字面符号，方括号表示可选项，花括号表示零次或多次重复，圆括号用于分组。带引号的方括号和圆括号是源码记号。`ident`、`lifetime` 和 `typed_integer` 由词法定义。空的形参列表写作 `()`。无类型或生命周期实参时省略方括号。列表以逗号分隔。

```ebnf
program     = { module | import | enum_decl | function | foreign_fn } ;
enum_decl   = [ "pub" ] "enum" ident "{" variant { "," variant } "}" ;
variant     = ident [ "(" plain_type ")" ] ;
module      = [ "pub" ] "mod" ident ";" ;
import      = "use" ( "crate" | ident ) "::" ident { "::" ident } ";" ;
function    = [ "pub" ] "fn" ident [ formals ] "(" [ params ] ")" "->" type [ origins ] [ effect_set ] block ;
foreign_fn  = [ "pub" ] "extern" '"c"' "fn" ident [ formals ] "(" [ params ] ")" "->" type [ origins ] [ effect_set ] ";" ;
origins     = "from" "(" ident { "," ident } ")" ;
effect_set  = "effects" "(" ident { "," ident } ")" ;
formals     = "[" formal { "," formal } "]" ;
formal      = lifetime | ident ":" ident ;
params      = param { "," param } ;
param       = [ "comptime" ] ident ":" type ;
type        = plain_type | "own" ident | "&" lifetime [ "mut" ] plain_type ;
plain_type  = ident | "unit" ;
block       = "{" { statement } "}" ;
statement   = ( "let" | "var" ) ident ":" type "=" expr ";"
            | place "=" expr ";" | expr ";"
            | "return" expr ";" | ( "break" | "continue" ) ";"
            | "if" expr block "else" block
            | "match" expr "{" match_arm { match_arm } "}"
            | "loop" block | "region" lifetime block ;
match_arm   = ident "::" ident [ "(" ident ")" ] block ;
expr        = "copy" "(" place ")" | "move" "(" ident ")"
            | ( "borrow" | "borrow_mut" ) "[" lifetime "]" "(" ident ")"
            | "&" ident
            | ident [ actuals ] "(" [ args ] ")"
            | ident "::" ident [ "(" expr ")" ]
            | typed_integer | "true" | "false" | "unit" ;
place       = ident | "*" ident ;
actuals     = "[" actual { "," actual } "]" ;
actual      = lifetime | plain_type ;
args        = arg { "," arg } ;
arg         = [ "comptime" ] expr ;
```

`let` 固定绑定，`var` 允许重赋值。`if` 条件类型为 `bool`，真、假两条路径都写出区块。无需执行操作的路径使用空区块。`loop` 从循环体开始执行，`break` 退出最近一层循环，`continue` 进入该层下一轮，正常走到循环体末尾也进入下一轮。每条能够离开函数的路径都须显式 `return`。无结果操作使用类型和值 `unit`，表达式语句只接受 `unit` 类型。语法中的 `*ref` 指定借用目标，`copy(*ref)` 读取其值。绑定名不能直接作为值使用。 [核心语言模型](language-core.md)

表达式 `&worker` 在函数命名空间中解析 `worker`，并生成 `ThreadEntry`。 [线程接口](../stdlib/README.md#stdthread)

返回引用时必须在结果类型后使用 `from(param, …)` 声明可能的来源，按参数声明顺序列出且每个来源只写一次。非引用结果省略 `from`。效果非空时写 `effects(name, …)`，效果名按 ASCII 升序排列且每项只写一次。省略 `effects` 表示空效果集。 [局部状态与效果](language-core.md#局部状态与效果) · [借用与生命周期](language-core.md#借用与生命周期)

## 源码模块

`check` 和 `build` 从命令行指定的根文件加载模块。在 `src/main.ak` 中，`mod math;` 加载 `src/math.ak`。在 `src/math.ak` 中，`mod vector;` 加载 `src/math/vector.ak`。每个模块在自己的作用域中声明函数和子模块，声明顺序不影响名称解析。

`use math::answer;` 从当前模块沿子模块查找 `answer`，并将该名称引入文件内的函数作用域。`use crate::math::answer;` 从根模块开始查找，也可用 `use crate::answer;` 导入根模块的函数。导入可以引用用 `pub` 声明的函数和枚举。函数和类型各有独立的命名空间，同名公共项使该导入产生歧义。普通模块声明对声明它的模块及其后代可见，`pub mod` 允许路径从此范围之外经过该子模块。导入名须与本模块同一命名空间的其他名称区分。跨模块调用按导出的函数签名检查类型、借用来源和效果。 [模块与 ABI](modules-and-abi.md)

### 标准库

`use std::num::min_u32;` 从编译器内置的标准库模块导入公共函数。每个源码模块都可显式导入。若当前模块声明了 `mod std;` 或 `pub mod std;`，该名称按普通子模块解析。以 `crate::` 开头的路径从项目根模块解析。

标准库导入使用项目入口 `check` 和 `build`。单文件 `snapshot` 和 `replay` 的输入范围仍是单个源码文件。 [标准库接口](../stdlib/README.md)

## C 导入

`extern "c" fn read_byte['r](byte: &'r u8) -> u32 effects(foreign);` 声明一个外部函数。函数名原样作为 C 链接符号，每个项目对同一 C 符号声明一次，`main` 保留给原生入口。外部声明必须包含 `foreign` 效果，调用方须在其上界中涵盖声明的全部效果。

形参支持运行期 `u32`、`u64`、`usize` 和带显式生命周期的共享 `u8` 引用。结果支持这三种整数类型及 `unit`。生命周期形参在机器码中擦除。 [C 边界契约](modules-and-abi.md#c-导入)

## 核心示例

### 显式移动

```ak
fn forward(item: own Item) -> own Item {
    let next: own Item = move(item);
    return move(next);
}
```

`Item` 是由示例环境提供的资源类型。调用方和被调用方分别承担显式接收或转移资源的义务。 [值、所有权与释放](language-core.md#值所有权与释放)

### 词法借用与显式算术

以下是拒绝用例。共享借用贯穿整个 region，其中给 `n` 赋值触发 `B002`。

```ak
fn read_count['r](value: &'r u32) -> u32 {
    return copy(*value);
}

fn clamp_step(start: u32, limit: u32) -> u32 {
    var n: u32 = copy(start);
    loop {
        region 'read {
            let current: u32 = read_count['read](borrow['read](n));
            if less_u32(copy(current), copy(limit)) {
                n = add_wrapping_u32(copy(current), 1u32);
            } else {
                return copy(current);
            }
        }
    }
}
```

对应的接受用例在 region 退出后更新 `n`。本节使用两个具名算术操作，`less_u32(u32, u32) -> bool` 执行无符号比较，`add_wrapping_u32(u32, u32) -> u32` 按模 2³² 计算。

```ak
fn read_count['r](value: &'r u32) -> u32 {
    return copy(*value);
}

fn clamp_step(start: u32, limit: u32) -> u32 {
    var n: u32 = copy(start);
    loop {
        var current: u32 = 0u32;
        region 'read {
            current = read_count['read](borrow['read](n));
        }
        if less_u32(copy(current), copy(limit)) {
            n = add_wrapping_u32(copy(current), 1u32);
        } else {
            return copy(current);
        }
    }
}
```

### 类型与编译期实参

```ak
fn identity[T: Copy](value: T) -> T {
    return copy(value);
}

fn alignment(comptime value: usize) -> usize {
    return copy(value);
}

fn selected_alignment() -> usize {
    return identity[usize](alignment(comptime 16usize));
}
```

调用中的 `[usize]` 和 `comptime 16usize` 分别指定类型参数和编译期值。类型和生命周期实参按声明顺序提供。 [泛型与编译期参数](language-core.md#泛型与编译期参数)

标准库的泛型容器在拥有和借用类型中保留类型实参，例如 `own ArrayList[u32]` 和 `&'r HashMap[u32, bool]`。 [容器接口](../stdlib/README.md#stdcollections)

### 枚举与穷尽分支

枚举至少有一个变体，变体名在枚举内唯一。变体可以携带一个 `bool` 或无符号整数。用 `类型::变体` 构造无载荷值，或用 `类型::变体(表达式)` 构造带载荷值。枚举由声明区分，即使不同模块中的两个枚举名字和变体相同。模块外要构造或匹配公共枚举，需要显式导入类型。

`match` 对被匹配的表达式求值一次，按变体执行一个区块。每个变体必须恰好出现一次。带载荷的分支在区块内引入一个不可重新赋值的绑定。每条分支都参与正常的流程、借用和资源检查。原型支持按值传递和显式复制枚举。枚举载荷限标量，泛型实参、引用和 C 导入沿用各自当前支持的类型范围。

```ak
enum ReadStatus {
    Byte(u32), Eof
}

fn byte_or_zero(result: ReadStatus) -> u32 {
    match copy(result) {
        ReadStatus::Byte(byte) {
            return copy(byte);
        }
        ReadStatus::Eof {
            return 0u32;
        }
    }
}
```
