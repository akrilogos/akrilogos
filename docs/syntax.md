# Core Syntax

This document defines the prototype's core syntax, including enums with scalar payloads and exhaustive branching. The examples use ordinary function call syntax for built-in arithmetic operations and library interfaces.

## Lexical Rules

Source files use UTF-8. Identifiers match `[A-Za-z_][A-Za-z0-9_]*` and are case-sensitive. Lifetime tokens match `'[A-Za-z_][A-Za-z0-9_]*`, and their names must also avoid keywords. A `typed_integer` consists of digits followed immediately by one of the suffixes `u8`, `u16`, `u32`, `u64`, or `usize`. Decimal literals begin with a nonzero digit, except for `0` itself. Prefixes `0b`, `0o`, and `0x` select binary, octal, and hexadecimal and require at least one digit. Hexadecimal digits can use either case. A single underscore may appear between two digits, as in `1_000usize`, `0b1010_0101u8`, `0o755u16`, or `0xFF_EEu32`. The scanner takes the longest match for each token. The integer suffix must end the token, so `12u32x` is a lexical error. Literals must fit the range of the target type, and the compilation target determines the width of `usize`.

A `typed_float` starts with an optional minus sign and one or more decimal digits. It may have a fractional part with a dot and one or more digits, followed by an optional exponent. The exponent starts with `e` or `E`, has an optional sign, and ends with one or more digits. Finish the token with the suffix `f32` or `f64`, as in `-0.5f32`, `6.02e23f64`, or `1f64`. The compiler rounds the literal to the specified IEEE 754 format and rejects literals that overflow to infinity.

ASCII spaces, tabs, CR, and LF, along with comments starting with `//` and extending to the end of the line, can separate tokens. Newlines inside multiline string literals are part of the literal syntax. Module declarations, imports, foreign function declarations, binding declarations, assignments, expression statements, and jumps end with a semicolon. Control flow statements end with the matching closing brace. The keywords are `pub extern unsafe fn enum mod use crate from effects comptime own mut unit let var if match else loop while break continue return region copy move borrow borrow_mut true false`.

A double-quoted string literal can contain UTF-8 text directly, as in `"你好，世界！"`. Within the quotes, `\"` represents a double quote, `\\` a backslash, `\0` a NUL byte, `\n` LF, `\r` CR, and `\t` a tab. Raw line breaks and unknown escapes are lexical errors.

A multiline string literal starts with two backslashes (`\\`). Everything after the marker through the end of that line is literal UTF-8 text, including spaces, quotes, backslashes, and `//`. If the immediately following line also starts with two backslashes after optional spaces or tabs, append one LF and then its text. CRLF, LF, and CR all serve as line endings. The final line ending is excluded from the value. An empty marked line contributes no text of its own. Write any closing delimiter or semicolon on a separate line. Multiline literals produce the same `Str` values as quoted literals.

## EBNF

Quotation marks denote literal symbols, square brackets denote optional items, braces denote zero or more repetitions, and parentheses group items. Quoted square brackets and parentheses are source tokens. The lexical rules define `ident`, `lifetime`, `typed_integer`, and `string_literal`. Write an empty parameter list as `()`. Omit the square brackets when there are no type or lifetime arguments. Comma-delimited lists may end with one trailing comma after their last item. A trailing comma tells `ak fmt` to format the list with one item per line.

```ebnf
program     = { module | import | enum_decl | function | foreign_fn } ;
enum_decl   = [ "pub" ] "enum" ident "{" variant { "," variant } [ "," ] "}" ;
variant     = ident [ "(" plain_type ")" ] ;
module      = [ "pub" ] "mod" ident ";" ;
import      = "use" ( "crate" | ident ) "::" ident { "::" ident } ";" ;
function    = [ "pub" ] "fn" ident [ formals ] "(" [ params ] ")" "->" type [ origins ] [ effect_set ] block ;
foreign_fn  = [ "pub" ] "extern" '"c"' "fn" ident [ formals ] "(" [ params ] ")" "->" type [ origins ] [ effect_set ] ";" ;
origins     = "from" "(" ident { "," ident } [ "," ] ")" ;
effect_set  = "effects" "(" ident { "," ident } [ "," ] ")" ;
formals     = "[" formal { "," formal } [ "," ] "]" ;
formal      = lifetime | ident ":" ident ;
params      = param { "," param } [ "," ] ;
param       = [ "comptime" ] ident ":" type ;
type        = plain_type | "own" ident | "&" lifetime [ "mut" ] plain_type
            | "&" lifetime "mut" "[" "u8" "]" ;
plain_type  = ident | "unit" ;
block       = "{" { statement } "}" ;
statement   = ( "let" | "var" ) ident [ ":" type ] "=" expr ";"
            | place "=" expr ";" | expr ";"
            | "return" [ expr ] ";" | ( "break" | "continue" ) ";"
            | if_stmt
            | "match" expr "{" match_arm { match_arm } "}"
            | "match" "split_bytes_mut" "(" "move" "(" ident ")" "," expr [ "," ] ")" "{" split_arm split_arm "}"
            | "loop" block | "while" expr block | "region" lifetime block ;
if_stmt     = "if" expr block [ "else" ( block | if_stmt ) ] ;
match_arm   = match_pattern { "," match_pattern } block ;
match_pattern = ( ident "::" ident | "." ident ) [ "(" ident [ "," ] ")" ] ;
split_arm   = "Split" "(" ident "," ident [ "," ] ")" block | "OutOfBounds" block ;
expr        = conjunction { "or" conjunction } ;
conjunction = unary { "and" unary } ;
unary       = "!" unary | primary ;
primary     = "(" expr ")" | if_expr
            | place | "copy" "(" place ")" | "move" "(" ident ")"
            | "unsafe" "{" expr "}"
            | ( "borrow" | "borrow_mut" ) "[" lifetime "]" "(" ident ")"
            | "&" ident
            | ident [ actuals ] "(" [ args ] ")"
            | "view_len" "(" ident [ "," ] ")" | "load_byte" "(" ident "," expr [ "," ] ")"
            | "store_byte" "(" ident "," expr "," expr [ "," ] ")"
            | ident "::" ident [ "(" expr ")" ]
            | typed_integer | typed_float | string_literal | "true" | "false" | "unit" ;
if_expr     = "if" expr "{" expr "}" "else" ( "{" expr "}" | if_expr ) ;
place       = ident | "*" ident ;
actuals     = "[" actual { "," actual } [ "," ] "]" ;
actual      = lifetime | plain_type ;
args        = arg { "," arg } [ "," ] ;
arg         = [ "comptime" ] expr ;
```

`let` creates a binding that cannot be reassigned, while `var` permits reassignment. Without an annotation, the initializer determines the binding's type, including ownership and reference lifetimes. A binding name `x` used as a value means `copy(x)`. Transferring owned resources and exclusive references requires `move(x)`. A borrowed place `*ref` used as a value means `copy(*ref)` and requires a reference to a copyable value. Every path that can leave a function requires an explicit `return`. Operations with no result use the type and value `unit`. Write `return;` as shorthand for `return unit;`. Expression statements accept only expressions of type `unit`. [Core language model](language-core.md)

An `if` condition has type `bool`. Omitting `else` is equivalent to writing `else {}`. An `else if` places another `if` inside the `else` block, so its condition is evaluated only when the preceding condition is false.

In value position, `if small { 64usize } else { 256usize }` evaluates the `bool` condition once and yields the result of the selected branch. An `else` branch is required, and both branches must produce the same type from `bool`, the unsigned integers, `f32`, and `f64`. Each branch contains one expression. A statement that begins with `if` uses the statement grammar.

The Boolean operators bind in the order `!`, `and`, then `or`, from tightest to loosest. Use parentheses to group expressions. `and` and `or` associate to the left and evaluate their left operand first. `and` evaluates the right operand only when the left operand is true, and `or` evaluates it only when the left operand is false. Both operands must have type `bool`. The words `and` and `or` remain available as identifiers outside the operator position. The compiler checks the effects and tracks the ownership and borrows of each possible path. These forms produce runtime expressions under the current `comptime` rules.

A `loop` starts by executing its body. A `while` evaluates its `bool` condition before each iteration, including the first. `while cond { ... }` is equivalent to `loop { if cond { ... } else { break; } }`. `break` exits the innermost loop. Both `continue` and reaching the end of the body start the next iteration, which rechecks the condition in a `while`.

The expression `&worker` resolves `worker` in the function namespace and produces a `ThreadEntry`. [Thread interface](../stdlib/README.md#stdthread)

Returning a reference requires `from(param, …)` after the result type to declare its possible origins. List them in parameter declaration order, once each. Omit `from` for nonreference results. Write `effects(name, …)` for a nonempty effect set, listing each effect name once in ascending ASCII order. Omitting `effects` denotes an empty set. [Local state and effects](language-core.md#local-state-and-effects) · [Borrowing and lifetimes](language-core.md#borrowing-and-lifetimes)

## Source Modules

`check` and `build` load modules from the root file specified on the command line. In `src/main.ak`, `mod math;` loads `src/math.ak`. In `src/math.ak`, `mod vector;` loads `src/math/vector.ak`. Each module declares functions and submodules in its own scope. Declaration order does not affect name resolution.

`use math::answer;` looks up `answer` through a submodule of the current module and brings the name into the scope of functions in that file. `use crate::math::answer;` starts at the root module, and `use crate::answer;` can import a function from the root module. Imports may refer to functions and enums declared with `pub`. Functions and types have separate namespaces, and public items with the same name make the import ambiguous. An ordinary module declaration is visible to the declaring module and its descendants. `pub mod` lets a path traverse that submodule from outside this scope. An imported name must be distinct from other names in the same namespace in the current module. Cross-module calls are checked for types, borrow origins, and effects against the exported function signature. [Modules and ABI](modules-and-abi.md)

### Standard Library

`use std::num::min_u32;` imports a public function from a standard library module built into the compiler. Each source module can import it explicitly. If the current module declares `mod std;` or `pub mod std;`, the name resolves as an ordinary submodule. Paths beginning with `crate::` resolve from the project root module.

Standard library imports use the project commands `check` and `build`. The single-file commands `snapshot` and `replay` still take one source file as input. [Standard library interfaces](../stdlib/README.md)

## C Imports

`extern "c" fn read_byte['r](byte: &'r u8) -> u32 effects(foreign);` declares a foreign function. The function name is used verbatim as the C linker symbol. Each project declares a given C symbol once, and `main` is reserved for the native entry point. A foreign declaration must include the `foreign` effect, and the caller's upper bound must cover all declared effects.

Every call to a C declaration must appear inside an `unsafe { expr }` expression. The expression yields the value of its operand and applies the ordinary type, ownership, borrow, and effect rules to it. For example, `return unsafe { read_byte['r](borrow['r](byte)) };` calls C using a live borrow. An ordinary Akrilogos wrapper can establish the C function's preconditions and make the call inside its own unsafe expression. Calling that wrapper follows the usual call rules.

Parameters support runtime `u32`, `u64`, `usize`, `f32`, and `f64` values, as well as shared references to `u8` with explicit lifetimes. Results support the same numeric types and `unit`. Lifetime parameters are erased from machine code. [C boundary contract](modules-and-abi.md#c-imports)

## Core Examples

### Explicit Moves

```ak
fn forward(item: own Item) -> own Item {
    let next: own Item = move(item);
    return move(next);
}
```

`Item` is a resource type supplied by the example environment. The caller and callee each have explicit obligations when receiving or transferring a resource. [Values, ownership, and release](language-core.md#values-ownership-and-release)

### Borrowing and Explicit Arithmetic

The following case triggers `B002`. The assignment to `n` conflicts with the later read through `view` on the same path.

```ak
fn read_count['r](value: &'r u32) -> u32 {
    return copy(*value);
}

fn clamp_step(start: u32, limit: u32) -> u32 {
    var n: u32 = copy(start);
    loop {
        region 'read {
            let view: &'read u32 = borrow['read](n);
            let current: u32 = read_count['read](copy(view));
            if less_u32(copy(current), copy(limit)) {
                n = add_wrapping_u32(copy(current), 1u32);
                return read_count['read](copy(view));
            } else {
                return copy(current);
            }
        }
    }
}
```

The following case updates `n` inside the region after the last use of `view`. This section uses two named arithmetic operations. `less_u32(u32, u32) -> bool` performs an unsigned comparison, and `add_wrapping_u32(u32, u32) -> u32` computes modulo 2³².

```ak
fn read_count['r](value: &'r u32) -> u32 {
    return copy(*value);
}

fn clamp_step(start: u32, limit: u32) -> u32 {
    var n: u32 = copy(start);
    loop {
        region 'read {
            let view: &'read u32 = borrow['read](n);
            let current: u32 = read_count['read](copy(view));
            if less_u32(copy(current), copy(limit)) {
                n = add_wrapping_u32(copy(current), 1u32);
            } else {
                return copy(current);
            }
        }
    }
}
```

### Type and Compile-Time Arguments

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

In the call, `[usize]` supplies the type argument and `comptime 16usize` supplies the compile-time value. Type and lifetime arguments are supplied in declaration order. [Generics and compile-time parameters](language-core.md#generics-and-compile-time-parameters)

The standard library's generic containers retain type arguments in owned and borrowed types, such as `own ArrayList[u32]` and `&'r HashMap[u32, bool]`. [Collection interfaces](../stdlib/README.md#stdcollections)

### Enums and Exhaustive Branching

An enum has at least one variant, and variant names are unique within the enum. A variant can carry one `bool` or unsigned integer. Use `Type::Variant` to construct a value without a payload or `Type::Variant(expression)` to construct a value with a payload. Enum identity comes from its declaration, even when enums in different modules have identical names and variants. To name a public enum outside its defining module, import it explicitly. A match arm can use `.Variant` or `.Variant(binding)` to resolve the variant directly against the type of the matched expression.

`match` evaluates the expression once and executes one block based on the variant. Each variant must appear exactly once. A branch may list multiple variants without payloads, as in `.Eof, .IoError { return 0u32; }`. The listed variants share one body, and each variant counts separately for duplicate and exhaustiveness checks. An arm with a payload introduces a binding inside the block that cannot be reassigned. Every arm is subject to the usual control flow, borrowing, and resource checks. The prototype supports passing and copying enums by value. Enum payloads are limited to scalars. Generic arguments, references, and C imports each retain their currently supported set of types.

A `match split_bytes_mut(move(view), at)` has one `Split(left, right)` arm and one `OutOfBounds` arm in either order. `view_len`, `load_byte`, and `store_byte` take a binding name as their first argument. `view_bytes_mut['r]` uses ordinary call syntax. [Mutable byte views](mutable-byte-views.md)

```ak
enum ReadStatus {
    Byte(u32), Eof
}

fn byte_or_zero(result: ReadStatus) -> u32 {
    let status = result;
    match status {
        .Byte(byte) {
            return byte;
        }
        .Eof {
            return 0u32;
        }
    }
}
```
