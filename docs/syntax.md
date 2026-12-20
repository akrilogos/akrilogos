# Core Syntax

This document defines the prototype's core syntax, including enums with scalar and owned resource payloads, exhaustive branching, and arithmetic expressions. Dot and cross products are named library functions.

## Lexical Rules

Source files use UTF-8. Identifiers match `[A-Za-z_][A-Za-z0-9_]*` and are case-sensitive. Lifetime tokens match `'[A-Za-z_][A-Za-z0-9_]*`, and their names must also avoid keywords. An `integer_literal` consists of digits optionally followed immediately by one of the suffixes `u8`, `u16`, `u32`, `u64`, or `usize`. Decimal literals begin with a nonzero digit, except for `0` itself. Prefixes `0b`, `0o`, and `0x` select binary, octal, and hexadecimal and require at least one digit. Hexadecimal digits can use either case. A single underscore may appear between two digits, as in `1_000usize`, `0b1010_0101u8`, `0o755u16`, or `0xFF_EEu32`. The scanner takes the longest match for each token. When present, the integer suffix must end the token, so `12u32x` is a lexical error. Literals must fit the range of the target type, and the compilation target determines the width of `usize`.

For a suffixless integer, the compiler uses the numeric type supplied by a binding annotation, assignment target, function result, call parameter, enum payload, or other operand. For example, both `1 + count` and `count + 1` use `u16` arithmetic when `count` is a `u16`. A call parameter supplies its declared type after applying explicit generic arguments. For example, `let byte: u8 = 255;` uses `u8`, and `less_u32(count, 16)` uses `u32` for `16`. An expected type also applies inside parentheses, value-producing `if` branches, and `unsafe` expressions. If the context supplies a floating-point type, the compiler rounds the literal to that format. For example, `2 * v` uses `f32` for `2` when `v` has `f32` components, and `let half: f64 = 1 / 2;` computes `0.5f64`. A suffixless integer defaults to `u32` when its context supplies no numeric type. Use a suffix or annotation to select a different type in that case. Compile-time-known integer addition, subtraction, and multiplication are checked for overflow and rejected when the result does not fit the inferred type. Runtime operations retain wrapping semantics. Each literal is range-checked at its own span, and a suffix always fixes the literal's type.

A `typed_float` starts with one or more decimal digits. It may have a fractional part with a dot and one or more digits, followed by an optional exponent. The exponent starts with `e` or `E`, has an optional sign, and ends with one or more digits. Finish the token with the suffix `f32` or `f64`, as in `0.5f32`, `6.02e23f64`, or `1f64`. A leading minus is the unary `-` operator. The compiler rounds the literal to the specified IEEE 754 format and rejects literals that overflow to infinity.

ASCII spaces, tabs, CR, and LF, along with comments starting with `//` and extending to the end of the line, can separate tokens. Module declarations, imports, foreign function declarations, binding declarations, assignments, expression statements, and jumps end with a semicolon. Control flow statements end with the matching closing brace. The hard keywords are exactly `pub`, `extern`, `unsafe`, `fn`, `enum`, `mod`, `use`, `crate`, `from`, `effects`, `comptime`, `own`, `mut`, `unit`, `let`, `var`, `if`, `match`, `else`, `loop`, `while`, `break`, `continue`, `return`, `region`, `move`, `borrow`, `borrow_mut`, `yield`, `true`, and `false`. The lexer maps only exact matches to `Keyword` tokens. All other words are `Ident` tokens, and parser rules may recognize them in particular positions.

`struct`, `trait`, and `impl` are ordinary identifiers recognized as declaration words at top level. `for` and `in` are ordinary identifiers recognized in loop headers and implementation headers. The parser recognizes `for ident in expr block` for slices and `comptime for ident in integer_literal .. integer_literal block` for compile-time ranges. Function declarations recognize `async` immediately before `fn` and `coroutine` immediately before `fn`. `yields` and optional `resumes` are read only in coroutine signatures. These words remain available as identifiers elsewhere. In expressions, `is` is read after a comparison expression and before `.ident`, while `and` and `or` are read between their respective operands. They are ordinary identifiers outside those operator positions. In a postfix expression, `await` is recognized only as an identifier immediately following `.`.

`yield` is a hard keyword. In an async or coroutine body, a statement beginning with `yield` takes no value before `;`, or parses an expression as its yielded value. The `yield -> { expr }` expression form is available only in a task body, and the type checker further requires it to be inside a coroutine function. The keyword cannot name a binding or function. This keeps a statement beginning with `yield` from changing between an identifier expression and a suspension based on task context.

A double-quoted string literal can contain UTF-8 text directly, as in `"你好，世界！"`. Within the quotes, `\"` represents a double quote, `\\` a backslash, `\0` a NUL byte, `\n` LF, `\r` CR, and `\t` a tab. Raw line breaks and unknown escapes are lexical errors.

Convert older `\\`-prefixed strings by removing each line's marker, escaping quotes and backslashes in the text, and joining the lines with `\n` inside double quotes. Preserve spaces after each marker and use `\t` for tabs in the text.

## EBNF

Quotation marks denote literal symbols, square brackets denote optional items, braces denote zero or more repetitions, and parentheses group items. Quoted square brackets and parentheses are source tokens. The lexical rules define `ident`, `lifetime`, `integer_literal`, and `string_literal`. Write an empty parameter list as `()`. Omit the square brackets when there are no type or lifetime arguments. Comma-delimited lists may end with one trailing comma after their last item. A trailing comma tells `ak fmt` to format the list with one item per line.

```ebnf
program     = { declaration } ;
declaration = module | import | enum_decl | struct_decl | trait_decl | impl_decl | function | foreign_fn ;
trait_decl  = [ "pub" ] "trait" ident "{" { method_sig ";" } "}" ;
impl_decl   = "impl" [ formals ] ident "for" type "{" { method_sig block } "}" ;
method_sig  = "fn" ident [ formals ] "(" [ params ] ")" "->" type [ origins ] [ effect_set ] ;
enum_decl   = [ "pub" ] "enum" ident "{" variant { "," variant } [ "," ] "}" ;
variant     = ident [ "(" payload_type { "," payload_type } [ "," ] ")" ] ;
payload_type = plain_type | owned_type ;
struct_decl = [ "pub" ] "struct" ident [ formals ] "{" [ field { "," field } [ "," ] ] "}" ;
field       = ident ":" type ;
module      = [ "pub" ] "mod" ident ";" ;
import      = "use" ( "crate" | ident ) "::" ident { "::" ident } ";" ;
function    = [ "pub" ] (
                [ "async" ] "fn" ident [ formals ] "(" [ params ] ")" "->" type [ origins ]
              | "coroutine" "fn" ident [ formals ] "(" [ params ] ")" "->" type "yields" plain_type [ "resumes" plain_type ] [ origins ]
              ) [ effect_set ] block ;
foreign_fn  = [ "pub" ] "extern" foreign_abi "fn" ident [ formals ] "(" [ params ] ")" "->" type [ origins ] [ effect_set ] ";" ;
foreign_abi = '"c"' | '"builtin"' | '"system"' | '"system-vararg"' ;
origins     = "from" "(" ident_list ")" ;
effect_set  = "effects" "(" ident_list ")" ;
ident_list  = ident { "," ident } [ "," ] ;
formals     = "[" formal { "," formal } [ "," ] "]" ;
formal      = lifetime | ident [ ":" ident { "+" ident } ] ;
params      = param { "," param } [ "," ] ;
param       = [ "comptime" ] ident ":" type ;
type        = nominal_type | owned_type | array_type | reference_type | slice_type ;
nominal_type = plain_type [ type_args ] ;
owned_type  = "own" ident [ type_args ] ;
array_type  = ( nominal_type | owned_type ) array_suffix { array_suffix } ;
array_suffix = "[" integer_literal "]" ;
reference_type = "&" [ lifetime ] [ "mut" ] plain_type [ type_args ] ;
slice_type  = "&" [ lifetime ] [ "mut" ] "[" type "]" ;
plain_type  = ident | "unit" ;
type_args   = "[" type { "," type } [ "," ] "]" ;
block       = "{" { statement } "}" ;
statement   = simple_statement | compound_statement ;
simple_statement = binding_statement | assignment_statement | expression_statement | jump_statement ;
binding_statement = ( "let" | "var" ) ident [ ":" type ] "=" expr ";" ;
assignment_statement = place "=" expr ";" ;
expression_statement = expr ";" ;
jump_statement = "return" expr ";" | "yield" [ expr ] ";" | ( "break" | "continue" ) ";" ;
compound_statement = if_statement | match_statement | loop_statement | while_statement
                   | region_statement | for_statement | comptime_for_statement ;
if_statement = "if" expr block [ "else" ( block | if_statement ) ] ;
match_statement = "match" expr "{" { match_arm } "}" ;
loop_statement = "loop" block ;
while_statement = "while" expr block ;
region_statement = "region" lifetime block ;
for_statement = "for" [ "borrow" | "borrow_mut" ] ident "in" expr block ;
comptime_for_statement = "comptime" "for" ident "in" integer_literal ".." integer_literal block ;
match_arm   = match_pattern block ;
match_pattern = "." ident [ "(" ident { "," ident } [ "," ] ")" ] ;
expr        = disjunction ;
disjunction = conjunction { "or" conjunction } ;
conjunction = variant_test { "and" variant_test } ;
variant_test = comparison [ "is" "." ident ] ;
comparison  = additive { comparison_op additive } ;
comparison_op = "==" | "!=" | "<" | "<=" | ">" | ">=" ;
additive    = multiplicative { ( "+" | "-" ) multiplicative } ;
multiplicative = unary { ( "*" | "/" | "@" ) unary } ;
unary       = "!" unary | "-" unary | postfix ;
postfix     = primary { postfix_suffix } ;
postfix_suffix = "." ident | "[" expr "]" | "[" expr ".." expr "]" ;
primary     = "(" expr ")" | if_expr | "yield" "->" "{" expr "}"
            | "start_task" "(" expr "," expr "," "return" expr [ "," ] ")"
            | "[" [ args ] "]" | struct_literal | [ "*" ] ident
            | "move" "(" place ")"
            | "unsafe" "{" expr "}"
            | ( "borrow" | "borrow_mut" ) [ "[" lifetime "]" ] "(" place ")"
            | "&" ident
            | ident [ actuals ] "(" [ args ] ")"
            | ident "::" ident [ [ actuals ] "(" [ args ] ")" ]
            | integer_literal | typed_float | string_literal | "true" | "false" | "unit" ;
struct_literal = ident [ type_args ] "{" [ field_init { "," field_init } [ "," ] ] "}" ;
if_expr     = "if" expr "{" expr "}" "else" ( "{" expr "}" | if_expr ) ;
place       = [ "*" ] ident { place_suffix } ;
place_suffix = "." ident | "[" expr "]" ;
field_init  = ident ":" expr ;
actuals     = "[" actual { "," actual } [ "," ] "]" ;
actual      = lifetime | type ;
args        = expr { "," expr } [ "," ] ;
```

The expression rules follow precedence from the lowest level, `or`, to the highest level, postfix access. In an identifier-led expression, `name[T](...)` is a generic call, `Name[T] { ... }` is a generic struct literal, and `name[index]` is indexing. An immediately following `(` selects the generic call, `{` selects the struct literal, and otherwise the brackets are indexing or slicing. After a named or owned type, a bracket containing an integer literal is an array suffix and a bracket containing types is a type-argument list. After `&`, brackets enclose a slice element type.

Some declaration words are contextual identifiers rather than lexical keywords. `struct`, `trait`, and `impl` start declarations only at top level, while `for` and `in` are recognized inside loop and implementation headers. A primary beginning with an identifier is a call when followed by `(`. A bracketed generic actual list selects a call only when it is followed by `(`. A struct literal with fields is recognized when the brace begins with `ident :`. An empty struct literal is recognized for a known struct name in expression position. In `if` and `match` headers, a following brace can instead begin the control-flow body or arm list. Parenthesize an empty struct literal in a control header when its closing brace meets the next block brace.

Assignment and expression statements can begin with the same name or dereference. A statement is an assignment only when a complete `place` is followed by a single `=` token. `==` always remains an expression operator. `.await` is read as a suspension suffix and may occur at most once in a postfix chain.

`Poll`, `Timeout`, and `CoroutineState` use the same `nominal_type` syntax as other named types. Their type arguments must be plain type names. `Poll` and `Timeout` take one argument, and `CoroutineState` takes two. A generic struct uses its own declaration to determine the number and bounds of its type arguments. The parser and type checker reject unknown names, incorrect arities, and invalid argument types. `payload_type` remains limited to `plain_type` or `owned_type`, so references and task step types are not enum payload types.

`struct` is an ordinary identifier recognized as a declaration word at top level. A structure has a nominal type and its fields follow declaration order. `Point { x: 1, y: 2 }` initializes every field exactly once. Nested structure values and fixed arrays use the same aggregate literal forms. An empty structure uses `Empty {}`. Array types have a compile-time `u32` literal length, optionally suffixed with `u32`, from zero through 1,000,000. Repeated suffixes describe nested arrays, as in `Point[2][3]`. Array literals infer their element type from a nonempty first element or from an expected array type. Every element must match that type and the declared length. An empty array literal therefore needs an annotated array type.

Reading a field or array element follows the ordinary value rules. A structure or array is `Copy` when every contained field or element is `Copy`. Otherwise use `move(place)` to transfer it. Owned fields and fixed array elements can be moved independently using `move(value.field)` or `move(value[index])`. A moved field can be assigned a replacement before the aggregate leaves scope. All owned parts must be consumed or restored on every control-flow path. Moving an array element requires a compile-time index so the checker can track which element was transferred. Shared and exclusive borrows accept projected places, such as `borrow['r](point.x)` or `borrow_mut['r](points[0])`. The checker treats distinct fields and distinct constant indices as disjoint. Dynamic indices may overlap. Indexing checks constant out-of-range indices during checking and emits a runtime bounds check for dynamic indices. A failed runtime check traps.

Structures and fixed arrays are lowered as LLVM aggregate values in declaration order. Local aggregates use stack storage when a stable address is needed. Their value-passing and return ABI follows the selected LLVM target. This implementation does not yet expose `repr(C)`, explicit alignment, field-offset or size queries, or a stable external aggregate ABI. Borrowing a fixed array produces a shared `&[T]` or exclusive `&mut [T]` slice. The forms `&'r [T]` and `&'r mut [T]` name its lifetime. A slice result requires a `from(...)` clause.

Use `s[lo..hi]` for a shared half-open sub-slice or `move(s)[lo..hi]` to transfer an exclusive view. The bounds are `u32` element offsets. A `for item in s` loop visits `Copy` elements by value. `for borrow item in s` and `for borrow_mut item in s` borrow each element for the current iteration. The exclusive form requires a writable slice. A `match split_slice_at(move(s), at)` has one `.Split(left, right)` arm and one `.OutOfBounds` arm. A shared split uses `split_slice_at(s, at)`. See [slices](slices.md) for checked ranges, borrowing rules and batch operations.

`let` creates a binding that cannot be reassigned, while `var` permits reassignment. Without an annotation, the initializer determines the binding's type, including ownership and reference lifetimes. Use `x` to read a copyable binding. Transferring owned resources and exclusive references requires `move(x)`. Use `*ref` to read through a reference to a copyable value. Every path that can leave a function requires an explicit `return`. Operations with no result use the type and value `unit`. Write `return unit;` to return without a result. Expression statements accept only expressions of type `unit`. [Core language model](language-core.md)

In older source files, replace `return;` with `return unit;`, `copy(x)` with `x`, and `copy(*ref)` with `*ref`. The word `copy` is now an ordinary identifier.

An `if` condition has type `bool`. Omitting `else` is equivalent to writing `else {}`. An `else if` places another `if` inside the `else` block, so its condition is evaluated only when the preceding condition is false.

In value position, `if small { 64usize } else { 256usize }` evaluates the `bool` condition once and yields the result of the selected branch. An `else` branch is required, and both branches must produce the same type from `bool`, the unsigned integers, `f32`, and `f64`. Each branch contains one expression. A statement that begins with `if` uses the statement grammar.

The expression `result is .Complete` evaluates `result` once and returns a `bool` indicating whether the enum value has that variant. A variant can carry a payload. Use `match` to bind the payload. Variant tests are runtime expressions. The word `is` remains available as an identifier outside the operator position.

### Operators and precedence

The table runs from highest to lowest precedence. Parentheses group expressions. Binary operations at the same level associate to the left, so `a / b * c` means `(a / b) * c`. Comparisons also associate to the left, so `a < b < c` groups as `(a < b) < c`. Because the first comparison produces `bool` and ordering operators require numeric operands, that numeric chain fails type checking. Write `a < b and b < c` for a range check, or `(a < b) == false` to compare a comparison result. The two characters of a comparison such as `>=` must be adjacent.

| Operators | Meaning |
| --- | --- |
| `.field`, `[index]`, `[lo..hi]`, `.await` | Field access, indexing, sub-slicing and suspension. A postfix chain allows at most one `.await`. |
| `!`, unary `-` | Boolean negation and numeric negation |
| `*`, `/`, `@` | Multiplication, division, and matrix multiplication |
| `+`, binary `-` | Addition and subtraction |
| `==`, `!=`, `<`, `<=`, `>`, `>=` | Comparison |
| `is .Variant` | Enum variant test |
| `and` | Short-circuit conjunction |
| `or` | Short-circuit disjunction |

Operands are evaluated once, left to right. Both operands of `and` and `or` must have type `bool`. The right operand runs only if it can change the result. The compiler checks types, effects, ownership, and borrows on each possible control-flow path.

Arithmetic and comparison require matching numeric types. The scalar types are `u8`, `u16`, `u32`, `u64`, `usize`, `f32`, and `f64`. All six comparisons return `bool`. Equality and inequality also accept two Boolean operands. Integer comparisons and division are unsigned. Integer addition, subtraction, multiplication, and negation wrap at the width of their type. Integer division by zero traps at runtime. Floating-point arithmetic follows IEEE 754, including division by zero. When either operand is NaN, `!=` returns true and every other comparison returns false.

A nonempty struct whose fields all have the same numeric scalar type supports vector arithmetic. For two values of the same struct type, `+`, `-`, `*`, and `/` operate component by component. Either operand can instead be a scalar of the component type. For example, `s / v` divides `s` by each component of `v`. Unary `-` negates every component. Two values of the same numeric struct type compare equal with `==` when all corresponding components compare equal. The result of `!=` is true if any pair differs. Ordering comparisons require scalar operands. These rules also apply after substituting generic struct arguments.

For two matrices, `a @ b` requires values of the same square matrix type. The fields must cover every coordinate `mRC` once, where `R` is a zero-based row and `C` is a zero-based column. Each coordinate uses one decimal digit, supporting 1×1 through 10×10 matrices. Field declaration order does not affect the product. For a 2×2 matrix, `(a @ b).m01` computes `a.m00 * b.m01 + a.m01 * b.m11`. The component product `(a * b).m01` computes `a.m01 * b.m01`.

A square matrix can also multiply a coordinate vector of the same dimension and component type. A coordinate vector has the first one to four fields of `x`, `y`, `z`, `w`, in any declaration order. `m @ v` treats `v` as a column, and `v @ m` treats it as a row. Both expressions return the vector type. For a 2×2 matrix, `(m @ v).x` is `m.m00 * v.x + m.m01 * v.y`, while `(v @ m).x` is `v.x * m.m00 + v.y * m.m10`.

The standard library provides [`dot2`, `dot3`, `dot4`, and `cross3`](../stdlib/README.md#stdmath-vector-matrix-and-geometry-apis) in `std::math`.

### Further expression and statement rules

Use `borrow(binding)` or `borrow_mut(binding)` as a direct argument to a function with an inferred reference lifetime. The receiving call bounds the borrow. [Borrowing and lifetimes](language-core.md#borrowing-and-lifetimes)

A `loop` starts by executing its body. A `while` evaluates its `bool` condition before each iteration, including the first. `while cond { ... }` is equivalent to `loop { if cond { ... } else { break; } }`. `break` exits the innermost loop. Both `continue` and reaching the end of the body start the next iteration, which rechecks the condition in a `while`.

A `comptime for attempt in 1..16 { ... }` expands its body once for each value from 1 through 15. Both bounds are `u32` integer literals and the upper bound is exclusive. Each iteration has its own block scope and a read-only `u32` binding that can be passed to a `comptime` parameter. Equal bounds give zero iterations. A lower bound greater than the upper bound triggers `T002`. Within the body, `break` exits the loop, `continue` advances to the next iteration, and `return` exits the function. A range can contain up to 256 iterations, and nested loop expansion is limited to a product of 4096 iterations. For the nesting limit, count an empty range as one.

The expression `&worker` resolves `worker` in the function namespace and produces the entry type matching its signature, including `CBufferCallback`. [Thread interface](../stdlib/README.md#stdthread)

Returning a reference requires `from(param, …)` after the result type to declare its possible origins. List them in parameter declaration order, once each. Omit `from` for nonreference results. Write `effects(name, …)` for a nonempty effect set, listing each effect name once in ascending ASCII order. Omitting `effects` denotes an empty set. [Local state and effects](language-core.md#local-state-and-effects) · [Borrowing and lifetimes](language-core.md#borrowing-and-lifetimes)


## Source Modules

`check` and `build` load modules from the root file specified on the command line. In `src/main.ak`, `mod math;` loads `src/math.ak`. In `src/math.ak`, `mod vector;` loads `src/math/vector.ak`. Each module declares functions and submodules in its own scope. Declaration order does not affect name resolution.

`use math::answer;` looks up `answer` through a submodule of the current module and brings the name into the scope of functions in that file. `use crate::math::answer;` starts at the root module, and `use crate::answer;` can import a function from the root module. Imports may refer to functions, structs, enums and traits declared with `pub`. Implementations participate in static selection across loaded modules. Functions and types have separate namespaces, and public items with the same name make the import ambiguous. An ordinary module declaration is visible to the declaring module and its descendants. `pub mod` lets a path traverse that submodule from outside this scope. An imported name must be distinct from other names in the same namespace in the current module. Cross-module calls are checked for types, borrow origins, and effects against the exported function signature. [Modules and ABI](modules-and-abi.md)

### Standard Library

`use std::num::min_u32;` imports a public function from a standard library module built into the compiler. Each source module can import it explicitly. If the current module declares `mod std;` or `pub mod std;`, the name resolves as an ordinary submodule. Paths beginning with `crate::` resolve from the project root module.

Standard library imports use the project commands `check` and `build`. Use a package snapshot to replay diagnostics involving standard library imports. [Standard library interfaces](../stdlib/README.md)

### Package dependencies

`use math::answer;` imports `answer` from the dependency whose manifest key is `math`, starting at that package's `src/lib.ak`. Only `pub` items and `pub mod` paths are visible. A `mod` declaration in the current file hides a dependency of the same name. `use crate::...` resolves to the root of the package that contains the file, including inside a dependency. [Package dependencies](../README.md#command-line)

## C Imports

`extern "c" fn read_byte['r](byte: &'r u8) -> u32 effects(foreign);` declares a foreign function. The function name is used verbatim as the C linker symbol. Each project declares a given C symbol once, and `main` is reserved for the native entry point. A foreign declaration must include the `foreign` effect, and the caller's upper bound must cover all declared effects.

Every call to a C declaration must appear inside an `unsafe { expr }` expression. The expression yields the value of its operand and applies the ordinary type, ownership, borrow, and effect rules to it. For example, `return unsafe { read_byte['r](borrow['r](byte)) };` calls C using a live borrow. An ordinary Akrilogos wrapper can establish the C function's preconditions and make the call inside its own unsafe expression. Calling that wrapper follows the usual call rules.

Parameters support runtime `u32`, `u64`, `usize`, `f32`, and `f64` values, as well as shared references to `u8` with explicit lifetimes. Additional parameters include `Str`, `&'r mut [u8]`, `&'r mut u32`, `&'r mut u64`, `CBufferCallback`, and owned or borrowed `Native[Tag]` handles. Results support the same numeric types, `own Native[Tag]` and `unit`. Lifetime parameters are erased from machine code. [C boundary contract](modules-and-abi.md#c-imports)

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

The following case updates `n` inside the region after the last use of `view`. The comparison `current < limit` and the addition `current + 1` have the same behavior as `less_u32(current, limit)` and `add_wrapping_u32(current, 1u32)` in the preceding example.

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
            if current < limit {
                n = current + 1;
            } else {
                return current;
            }
        }
    }
}
```

### Vector and matrix expressions

This example defines a dot product, mixes scalars and vectors, and compares an entry of a matrix product. The same expressions work with the corresponding library types.

```ak
struct Vec2 {
    x: f32, y: f32
}

struct Matrix2 {
    m00: f32, m01: f32, m10: f32, m11: f32
}

fn dot2(a: Vec2, b: Vec2) -> f32 {
    return a.x * b.x + a.y * b.y;
}

fn blend(a: Vec2, b: Vec2, t: f32) -> Vec2 {
    return a + t * (b - a);
}

fn transform(m: Matrix2, v: Vec2, offset: Vec2) -> Vec2 {
    return m @ v + offset;
}

fn test_entry(a: Matrix2, b: Matrix2, limit: f32) -> bool {
    return (a @ b).m01 >= -limit;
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

The argument to `identity` determines its type argument. The parameter declaration of `alignment` requires its argument to be a compile-time value. Arithmetic and comparison expressions over compile-time values can also be passed to `comptime` parameters, with operations evaluated using their inferred scalar type. Integer division by zero cannot produce a compile-time argument and reports `T002`. An explicit list such as `identity[usize]` supplies every type and lifetime argument in declaration order. Remove the `comptime` marker from call arguments in older source files. [Generics and compile-time parameters](language-core.md#generics-and-compile-time-parameters)

Generic functions and structs can specify `Integer`, `Float`, or `Numeric` bounds on a type parameter. For example, `struct Pair[T: Numeric] { x: T, y: T }` supports component arithmetic, and `fn sum[T: Numeric](p: Pair[T]) -> T { return p.x + p.y; }` adds its two components. A `Copy` bound alone does not guarantee arithmetic. See [generic types and bounds](language-core.md#type-parameters-and-inference).

### Traits and Generic Implementations

The parser recognizes `trait` and `impl` at declaration boundaries. Methods in a trait end with a semicolon and methods in an implementation have bodies. The target supplies the meaning of `Self` in the implementation. A method's own generic parameters follow its name. Use `+` to require multiple bounds.

```ak
trait Measure {
    fn measure(value: Self) -> u32;
}

struct Box[T] {
    item: T
}

impl Measure for u32 {
    fn measure(value: Self) -> u32 {
        return value;
    }
}

impl[T: Measure + Copy] Measure for Box[T] {
    fn measure(value: Self) -> u32 {
        return Measure::measure(value.item) + 1;
    }
}

fn dispatch[T: Measure](value: T) -> u32 {
    return Measure::measure(move(value));
}

fn main() -> u32 {
    return dispatch(Box { item: 41u32 });
}
```

Here `dispatch` transfers a value of any type implementing `Measure`. The compiler infers `Box[u32]` and resolves both method calls before emitting code. Writing `Measure::measure[Box[u32]](Box { item: 41 })` makes the outer selection explicit. A method taking `&Self` can receive a temporary borrow. A method returning a borrow must name its possible origins with `from(...)`. See [static dispatch](language-core.md#traits-and-static-dispatch) and the [multi-file example](../examples/generics/main.ak).

### Enums and Exhaustive Branching

An enum has at least one variant, and variant names are unique within the enum. A variant may carry any number of fields of type `bool`, an unsigned integer type, `f32`, `f64`, or a concrete resource type such as `own ByteBuffer`. Write `Type::Variant` for a variant with no fields or `Type::Variant(first, second)` to supply fields in declaration order. The compiler checks the number and type of the arguments and evaluates them left to right. Enum identity comes from its declaration, even when two modules define identical enums. Import a public enum explicitly to name it outside its defining module.

`match` evaluates the expression once and executes one block based on the variant. Each variant must appear in its own arm exactly once. Write `.Variant` without parentheses for a variant with no fields. Write `.Variant(first, second)` to bind each field in declaration order. Each binding is immutable and scoped to its arm. Every arm is subject to the usual control flow, borrowing, and resource checks. An enum is copyable when all of its variants have scalar payloads or no payloads. If any variant owns a resource, move the enum out of its binding when passing, returning, or matching it. For example, `match move(slot)` transfers ownership to the bindings of the selected arm. Each owned payload binding must be consumed on every reachable exit from that arm. The same move rule applies to a value currently holding a payload-free variant. A tag test on a named binding preserves ownership. Task signatures and task step types accept copyable enums.

A `match split_bytes_mut(move(view), at)` has one `.Split(left, right)` arm and one `.OutOfBounds` arm in either order. `view_len` takes exactly one view binding name, `load_byte` takes a view binding name and an index expression, and `store_byte` takes a view binding name, an index expression, and a byte expression. For these three built-ins the first argument is a view binding name, not a general expression or `move(binding)`. Their special parsing and view access, borrowing, write, and ownership checks are retained. `view_bytes_mut['r]` uses ordinary call syntax. [Mutable byte views](mutable-byte-views.md)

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

## Async Functions and Coroutines

A direct async or coroutine call supplies the task description in `start_task(allocator, task_call, return failure)`. The operation evaluates the allocator and then the task arguments from left to right. It allocates the frame through the supplied `TaskAllocator` and requires the `allocate` and `release` effects. The third operand is an explicit failure branch. If allocation fails, `return failure` evaluates `failure` and returns its value from the enclosing function. This branch checks the return type and ordinary ownership obligations. Scoped tasks are released during the return, including tasks awaiting their first advance. An async task body starts on the first `poll` or `.await`. Inside an async function, `yield;` suspends execution for one poll. When an awaited child returns pending, the parent returns pending too. On the next poll the parent resumes polling that same child.

```ak
async fn next(value: u32) -> u32 {
    yield;
    return add_wrapping_u32(value, 1);
}

async fn main(allocator: TaskAllocator) -> u32 effects(allocate, release) {
    let task = start_task(allocator, next(41), return 1);
    return task.await;
}
```

An `async fn main` returning `unit` or `u32` is a native entry point. It can request one `TaskAllocator` and one `TaskClock` by declaring parameters of those types. A synchronous `main` can request them as well. Capabilities can be passed to helper functions and child tasks. The native driver stores its root frame on the stack and runs the future on the calling thread. A cooperative yield requests another poll. If a pending future registers a timer deadline, the entry point sleeps until the earliest registered deadline. To drive a future manually, use `match poll(task)` with `.Pending`, `.Ready(value)`, and `.Terminated` arms. Use `.Ready` without a binding for a future returning `unit`.

A `coroutine fn` has separate return and yield types. Each `resume` runs the body until its next `yield` or `return`. After yielding, it resumes at the following statement with its local state intact. Write `yield value;` to suspend and discard the next resume input.

```ak
coroutine fn count(start: u32) -> unit yields u32 {
    var value = start;
    while less_u32(value, 3) {
        yield value;
        value = add_wrapping_u32(value, 1);
    }
    return unit;
}

fn drain(allocator: TaskAllocator) -> unit effects(allocate, release) {
    let counter = start_task(allocator, count(0), return unit);
    loop {
        match resume(counter) {
            .Yielded(value) {}
            .Complete {
                break;
            }
            .Terminated {
                break;
            }
        }
    }
    return unit;
}
```

A coroutine can declare a scalar resume input using `resumes Type` after its yield type. In a value position, `yield -> { value }` evaluates to the input supplied by the next `resume(task, input)` call. The input supplied on the first call is ignored. A statement-form yield discards the next input. Omitting the resume type uses `unit`.

- A task operand is a `let` binding or a `start_task` expression. Each successful construction creates a fresh instance. Task frames have stable addresses and are allocated independently of their parents, so tasks can construct themselves recursively.
- `poll(task)` yields a `Poll[Output]` value. `resume(task)` or `resume(task, input)` yields a `CoroutineState[Yield, Output]` value. These results can be stored, returned, passed to functions, matched exhaustively, and tested with `is .Variant`. A `unit` yield or completion has no payload binding.
- `is_complete(task)` reports whether the task has completed or been cancelled. `cancel(task)` terminates the task and releases its constructed child frames. Cancelling a completed or already cancelled task is allowed. Polling or resuming a completed or cancelled task returns `.Terminated`. Scope exit releases frames created in that scope, including unstarted tasks.
- A named task must be advanced or cancelled on every reachable ordinary exit from its scope. A single `poll` satisfies the obligation on the path where it runs, including when it returns `.Pending`. `let _ = start_task(allocator, work(), return failure);` evaluates the arguments and releases the resulting frame immediately without starting its body.
- Direct `.await`, `join`, `race`, and `timeout` require tasks with no prior advancement or cancellation on any incoming path. In an async function, `.await` can appear inside arguments, conditions, short-circuit expressions and enum payloads. Evaluation proceeds left to right. Short-circuit expressions skip the unselected operand.
- Task parameters and results support scalars, `unit`, copyable enums and type parameters with a `Copy` bound. Task parameters can also carry `TaskAllocator` and `TaskClock`. Coroutine yield and resume types are concrete scalars or `unit`. Task handles are local to the scope that creates them.
- Task effects are checked when advancing the task. Argument evaluation follows the ordinary effect rules. A suspension point requires all owned resources to have been consumed. References and slices may stay live across suspension under the ordinary borrowing and region rules.
- `sleep_ms(clock, duration).await` takes a `TaskClock` and a `u64` duration in milliseconds and requires the `nondeterministic` effect. The standard provider uses the system monotonic clock. Manual `poll` returns `.Pending` before the deadline and the caller decides when to poll again.
- `join(left, right).await` advances two `unit` futures and waits for both to finish. `race(left, right).await` accepts two futures with the same output type, returns the first available result and cancels the other future. Both poll from left to right. These operations accept bindings or `start_task` expressions and are available when their names do not resolve to functions in scope.
- `timeout(clock, task, duration).await` returns a `Timeout[Output]`. It produces `.Ready(value)` if the task completes and `.TimedOut` if the deadline expires and the task is cancelled. When both are ready in the same poll, the task wins. It requires the `nondeterministic` effect.
