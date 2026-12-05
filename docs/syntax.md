# Core Syntax

This document defines the prototype's core syntax, including enums with scalar payloads and exhaustive branching. The examples use ordinary function call syntax for built-in arithmetic operations and library interfaces.

## Lexical Rules

Source files use UTF-8. Identifiers match `[A-Za-z_][A-Za-z0-9_]*` and are case-sensitive. Lifetime tokens match `'[A-Za-z_][A-Za-z0-9_]*`, and their names must also avoid keywords. An `integer_literal` consists of digits optionally followed immediately by one of the suffixes `u8`, `u16`, `u32`, `u64`, or `usize`. Decimal literals begin with a nonzero digit, except for `0` itself. Prefixes `0b`, `0o`, and `0x` select binary, octal, and hexadecimal and require at least one digit. Hexadecimal digits can use either case. A single underscore may appear between two digits, as in `1_000usize`, `0b1010_0101u8`, `0o755u16`, or `0xFF_EEu32`. The scanner takes the longest match for each token. When present, the integer suffix must end the token, so `12u32x` is a lexical error. Literals must fit the range of the target type, and the compilation target determines the width of `usize`.

For a suffixless integer, the compiler uses the unsigned integer type supplied by a binding annotation, assignment target, function result, call parameter, or enum payload. A call parameter supplies its declared type after applying explicit generic arguments. For example, `let byte: u8 = 255;` uses `u8`, and `less_u32(count, 16)` uses `u32` for `16`. An expected type also applies inside parentheses, value-producing `if` branches, and `unsafe` expressions. A suffixless integer defaults to `u32` when its context supplies no concrete unsigned type. Use a suffix or annotation to select a different type in that case. Each literal is range-checked at its own span, and a suffix always fixes the literal's type.

A `typed_float` starts with an optional minus sign and one or more decimal digits. It may have a fractional part with a dot and one or more digits, followed by an optional exponent. The exponent starts with `e` or `E`, has an optional sign, and ends with one or more digits. Finish the token with the suffix `f32` or `f64`, as in `-0.5f32`, `6.02e23f64`, or `1f64`. The compiler rounds the literal to the specified IEEE 754 format and rejects literals that overflow to infinity.

ASCII spaces, tabs, CR, and LF, along with comments starting with `//` and extending to the end of the line, can separate tokens. Module declarations, imports, foreign function declarations, binding declarations, assignments, expression statements, and jumps end with a semicolon. Control flow statements end with the matching closing brace. The keywords are `pub extern unsafe fn enum mod use crate from effects comptime own mut unit let var if match else loop while break continue return region move borrow borrow_mut true false`.

A double-quoted string literal can contain UTF-8 text directly, as in `"你好，世界！"`. Within the quotes, `\"` represents a double quote, `\\` a backslash, `\0` a NUL byte, `\n` LF, `\r` CR, and `\t` a tab. Raw line breaks and unknown escapes are lexical errors.

Convert older `\\`-prefixed strings by removing each line's marker, escaping quotes and backslashes in the text, and joining the lines with `\n` inside double quotes. Preserve spaces after each marker and use `\t` for tabs in the text.

## EBNF

Quotation marks denote literal symbols, square brackets denote optional items, braces denote zero or more repetitions, and parentheses group items. Quoted square brackets and parentheses are source tokens. The lexical rules define `ident`, `lifetime`, `integer_literal`, and `string_literal`. Write an empty parameter list as `()`. Omit the square brackets when there are no type or lifetime arguments. Comma-delimited lists may end with one trailing comma after their last item. A trailing comma tells `ak fmt` to format the list with one item per line.

```ebnf
program     = { module | import | enum_decl | function | foreign_fn } ;
enum_decl   = [ "pub" ] "enum" ident "{" variant { "," variant } [ "," ] "}" ;
variant     = ident [ "(" plain_type { "," plain_type } [ "," ] ")" ] ;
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
type        = plain_type | "own" ident [ type_args ]
            | "&" lifetime [ "mut" ] plain_type [ type_args ]
            | "&" lifetime "mut" "[" "u8" "]" ;
plain_type  = ident | "unit" ;
type_args   = "[" plain_type { "," plain_type } [ "," ] "]" ;
block       = "{" { statement } "}" ;
statement   = ( "let" | "var" ) ident [ ":" type ] "=" expr ";"
            | place "=" expr ";" | expr ";"
            | "return" expr ";" | ( "break" | "continue" ) ";"
            | if_stmt
            | "match" expr "{" { match_arm } "}"
            | "loop" block | "while" expr block | "region" lifetime block
            | "comptime" "for" ident "in" integer_literal ".." integer_literal block ;
if_stmt     = "if" expr block [ "else" ( block | if_stmt ) ] ;
match_arm   = match_pattern block ;
match_pattern = "." ident [ "(" ident { "," ident } [ "," ] ")" ] ;
expr        = conjunction { "or" conjunction } ;
conjunction = variant_test { "and" variant_test } ;
variant_test = unary [ "is" "." ident ] ;
unary       = "!" unary | primary ;
primary     = "(" expr ")" | if_expr
            | place | "move" "(" ident ")"
            | "unsafe" "{" expr "}"
            | ( "borrow" | "borrow_mut" ) [ "[" lifetime "]" ] "(" ident ")"
            | "&" ident
            | ident [ actuals ] "(" [ args ] ")"
            | "view_len" "(" ident [ "," ] ")" | "load_byte" "(" ident "," expr [ "," ] ")"
            | "store_byte" "(" ident "," expr "," expr [ "," ] ")"
            | ident "::" ident [ "(" args ")" ]
            | integer_literal | typed_float | string_literal | "true" | "false" | "unit" ;
if_expr     = "if" expr "{" expr "}" "else" ( "{" expr "}" | if_expr ) ;
place       = ident | "*" ident ;
actuals     = "[" actual { "," actual } [ "," ] "]" ;
actual      = lifetime | plain_type ;
args        = arg { "," arg } [ "," ] ;
arg         = expr ;
```

`let` creates a binding that cannot be reassigned, while `var` permits reassignment. Without an annotation, the initializer determines the binding's type, including ownership and reference lifetimes. Use `x` to read a copyable binding. Transferring owned resources and exclusive references requires `move(x)`. Use `*ref` to read through a reference to a copyable value. Every path that can leave a function requires an explicit `return`. Operations with no result use the type and value `unit`. Write `return unit;` to return without a result. Expression statements accept only expressions of type `unit`. [Core language model](language-core.md)

In older source files, replace `return;` with `return unit;`, `copy(x)` with `x`, and `copy(*ref)` with `*ref`. The word `copy` is now an ordinary identifier.

An `if` condition has type `bool`. Omitting `else` is equivalent to writing `else {}`. An `else if` places another `if` inside the `else` block, so its condition is evaluated only when the preceding condition is false.

In value position, `if small { 64usize } else { 256usize }` evaluates the `bool` condition once and yields the result of the selected branch. An `else` branch is required, and both branches must produce the same type from `bool`, the unsigned integers, `f32`, and `f64`. Each branch contains one expression. A statement that begins with `if` uses the statement grammar.

The expression `result is .Complete` evaluates `result` once and returns a `bool` indicating whether the enum value has that variant. A variant can carry a payload. Use `match` to bind the payload. Variant tests are runtime expressions. The word `is` remains available as an identifier outside the operator position.

The operators bind in the order `!`, `is`, `and`, then `or`, from tightest to loosest. Use parentheses to group expressions, as in `!(result is .Complete)`. `and` and `or` associate to the left and evaluate their left operand first. `and` evaluates the right operand only when the left operand is true, and `or` evaluates it only when the left operand is false. Both operands must have type `bool`. The words `and` and `or` remain available as identifiers outside the operator position. The compiler checks the effects and tracks the ownership and borrows of each possible path. The Boolean operators also support compile-time evaluation when their operands are compile-time values.

Use `borrow(binding)` or `borrow_mut(binding)` as a direct argument to a function with an inferred reference lifetime. The receiving call bounds the borrow. [Borrowing and lifetimes](language-core.md#borrowing-and-lifetimes)

A `loop` starts by executing its body. A `while` evaluates its `bool` condition before each iteration, including the first. `while cond { ... }` is equivalent to `loop { if cond { ... } else { break; } }`. `break` exits the innermost loop. Both `continue` and reaching the end of the body start the next iteration, which rechecks the condition in a `while`.

A `comptime for attempt in 1..16 { ... }` expands its body once for each value from 1 through 15. Both bounds are `u32` integer literals and the upper bound is exclusive. Each iteration has its own block scope and a read-only `u32` binding that can be passed to a `comptime` parameter. Equal bounds give zero iterations. A lower bound greater than the upper bound triggers `T002`. Within the body, `break` exits the loop, `continue` advances to the next iteration, and `return` exits the function. A range can contain up to 256 iterations, and nested loop expansion is limited to a product of 4096 iterations. For the nesting limit, count an empty range as one.

The expression `&worker` resolves `worker` in the function namespace and produces a `ThreadEntry`. [Thread interface](../stdlib/README.md#stdthread)

Returning a reference requires `from(param, …)` after the result type to declare its possible origins. List them in parameter declaration order, once each. Omit `from` for nonreference results. Write `effects(name, …)` for a nonempty effect set, listing each effect name once in ascending ASCII order. Omitting `effects` denotes an empty set. [Local state and effects](language-core.md#local-state-and-effects) · [Borrowing and lifetimes](language-core.md#borrowing-and-lifetimes)

## Source Modules

`check` and `build` load modules from the root file specified on the command line. In `src/main.ak`, `mod math;` loads `src/math.ak`. In `src/math.ak`, `mod vector;` loads `src/math/vector.ak`. Each module declares functions and submodules in its own scope. Declaration order does not affect name resolution.

`use math::answer;` looks up `answer` through a submodule of the current module and brings the name into the scope of functions in that file. `use crate::math::answer;` starts at the root module, and `use crate::answer;` can import a function from the root module. Imports may refer to functions and enums declared with `pub`. Functions and types have separate namespaces, and public items with the same name make the import ambiguous. An ordinary module declaration is visible to the declaring module and its descendants. `pub mod` lets a path traverse that submodule from outside this scope. An imported name must be distinct from other names in the same namespace in the current module. Cross-module calls are checked for types, borrow origins, and effects against the exported function signature. [Modules and ABI](modules-and-abi.md)

### Standard Library

`use std::num::min_u32;` imports a public function from a standard library module built into the compiler. Each source module can import it explicitly. If the current module declares `mod std;` or `pub mod std;`, the name resolves as an ordinary submodule. Paths beginning with `crate::` resolve from the project root module.

Standard library imports use the project commands `check` and `build`. Use a package snapshot to replay diagnostics involving standard library imports. [Standard library interfaces](../stdlib/README.md)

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
    return *value;
}

fn clamp_step(start: u32, limit: u32) -> u32 {
    var n: u32 = start;
    loop {
        region 'read {
            let view: &'read u32 = borrow['read](n);
            let current: u32 = read_count['read](view);
            if less_u32(current, limit) {
                n = add_wrapping_u32(current, 1u32);
                return read_count['read](view);
            } else {
                return current;
            }
        }
    }
}
```

The following case updates `n` inside the region after the last use of `view`. This section uses two named arithmetic operations. `less_u32(u32, u32) -> bool` performs an unsigned comparison, and `add_wrapping_u32(u32, u32) -> u32` computes modulo 2³².

```ak
fn read_count['r](value: &'r u32) -> u32 {
    return *value;
}

fn clamp_step(start: u32, limit: u32) -> u32 {
    var n: u32 = start;
    loop {
        region 'read {
            let view: &'read u32 = borrow['read](n);
            let current: u32 = read_count['read](view);
            if less_u32(current, limit) {
                n = add_wrapping_u32(current, 1u32);
            } else {
                return current;
            }
        }
    }
}
```

### Type and Compile-Time Arguments

```ak
fn identity[T: Copy](value: T) -> T {
    return value;
}

fn alignment(comptime value: usize) -> usize {
    return value;
}

fn selected_alignment() -> usize {
    return identity(alignment(16usize));
}
```

The argument to `identity` determines its type argument. The parameter declaration of `alignment` requires its argument to be a compile-time value. An explicit list such as `identity[usize]` supplies every type and lifetime argument in declaration order. Remove the `comptime` marker from call arguments in older source files. [Generics and compile-time parameters](language-core.md#generics-and-compile-time-parameters)

The standard library's generic containers retain type arguments in owned and borrowed types, such as `own ArrayList[u32]` and `&'r HashMap[u32, bool]`. [Collection interfaces](../stdlib/README.md#stdcollections)

### Enums and Exhaustive Branching

An enum has at least one variant, and variant names are unique within the enum. A variant may carry any number of fields of type `bool`, an unsigned integer type, `f32`, or `f64`. Write `Type::Variant` for a variant with no fields or `Type::Variant(first, second)` to supply fields in declaration order. The compiler checks the number and type of the arguments and evaluates them left to right. Enum identity comes from its declaration, even when two modules define identical enums. Import a public enum explicitly to name it outside its defining module.

`match` evaluates the expression once and executes one block based on the variant. Each variant must appear in its own arm exactly once. Write `.Variant` without parentheses for a variant with no fields. Write `.Variant(first, second)` to bind each field in declaration order. Each binding is immutable and scoped to its arm. Every arm is subject to the usual control flow, borrowing, and resource checks. Enums can be passed and copied by value.

A `match split_bytes_mut(move(view), at)` has one `.Split(left, right)` arm and one `.OutOfBounds` arm in either order. `view_len`, `load_byte`, and `store_byte` take a binding name as their first argument. `view_bytes_mut['r]` uses ordinary call syntax. [Mutable byte views](mutable-byte-views.md)

In older source files, replace `Type::Variant` with `.Variant` in match arms. Prefix the split patterns `Split(left, right)` and `OutOfBounds` with a dot. Split comma-separated patterns into separate arms with the same body.

```ak
enum ScanResult {
    Token(u8, u32), Invalid(u32), End
}

fn next_offset(result: ScanResult, current: u32) -> u32 {
    match result {
        .Token(kind, end) {
            return end;
        }
        .Invalid(end) {
            return end;
        }
        .End {
            return current;
        }
    }
}
```
