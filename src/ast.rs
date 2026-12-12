use crate::diagnostics::Span;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Program {
    pub functions: Vec<Function>,
    pub enums: Vec<EnumDecl>,
    pub modules: Vec<ModuleDecl>,
    pub imports: Vec<Import>,
    pub(crate) needs_std_bytes: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct EnumDecl {
    pub name: String,
    pub public: bool,
    pub variants: Vec<VariantDecl>,
    pub span: Span,
}

impl EnumDecl {
    pub(crate) fn owns_resources(&self) -> bool {
        self.variants
            .iter()
            .any(|variant| variant.payload.iter().any(|ty| matches!(ty, Type::Own(_))))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct VariantDecl {
    pub name: String,
    pub payload: Vec<Type>,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ModuleDecl {
    pub name: String,
    pub public: bool,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Import {
    pub from_root: bool,
    pub modules: Vec<String>,
    pub name: String,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum Abi {
    Akrilogos,
    C,
    System,
    Builtin,
    // Trusted system declaration with a single trailing variadic argument.
    SystemVararg,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Function {
    pub public: bool,
    pub abi: Abi,
    pub kind: FunctionKind,
    pub name: String,
    pub formals: Vec<Formal>,
    pub params: Vec<Param>,
    pub result: Type,
    pub origins: Vec<String>,
    pub effects: Vec<String>,
    pub body: Option<Block>,
    pub span: Span,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub enum FunctionKind {
    #[default]
    Sync,
    Async,
    Coroutine(String, String),
}

impl FunctionKind {
    pub(crate) fn is_task(&self) -> bool {
        !matches!(self, Self::Sync)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum TaskStepKind {
    Poll,
    Coroutine(String),
    Timeout,
}

impl TaskStepKind {
    pub(crate) fn variants(&self) -> &'static [&'static str] {
        match self {
            Self::Poll => &["Pending", "Ready", "Terminated"],
            Self::Coroutine(_) => &["Yielded", "Complete", "Terminated"],
            Self::Timeout => &["TimedOut", "Ready"],
        }
    }
}

pub(crate) const TASK_ALLOCATOR: &str = "TaskAllocator";
pub(crate) const TASK_CLOCK: &str = "TaskClock";

pub(crate) fn task_capability(name: &str) -> bool {
    matches!(name, TASK_ALLOCATOR | TASK_CLOCK)
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Formal {
    Lifetime(String),
    Type { name: String, bound: String },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Param {
    pub name: String,
    pub ty: Type,
    pub comptime: bool,
    pub span: Span,
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum Type {
    Plain(String),
    Task {
        kind: FunctionKind,
        output: Box<Type>,
        effects: Vec<String>,
    },
    TaskStep {
        kind: TaskStepKind,
        output: Box<Type>,
    },
    Enum {
        id: usize,
        name: String,
    },
    Own(TypeName),
    ByteView {
        lifetime: String,
    },
    Ref {
        lifetime: String,
        mutable: bool,
        target: TypeName,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct TypeName {
    pub name: String,
    pub args: Vec<String>,
}

impl fmt::Display for TypeName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.name)?;
        if !self.args.is_empty() {
            write!(formatter, "[{}]", self.args.join(", "))?;
        }
        Ok(())
    }
}

impl fmt::Display for Type {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plain(name) | Self::Enum { name, .. } => formatter.write_str(name),
            Self::Task { kind, output, .. } => match kind {
                FunctionKind::Async => write!(formatter, "future returning {output}"),
                FunctionKind::Coroutine(item, _) => write!(
                    formatter,
                    "coroutine yielding {item} and returning {output}"
                ),
                FunctionKind::Sync => unreachable!(),
            },
            Self::TaskStep {
                kind: TaskStepKind::Poll,
                output,
            } => write!(formatter, "Poll[{output}]"),
            Self::TaskStep {
                kind: TaskStepKind::Coroutine(item),
                output,
            } => {
                write!(formatter, "CoroutineState[{item}, {output}]")
            }
            Self::TaskStep {
                kind: TaskStepKind::Timeout,
                output,
            } => write!(formatter, "Timeout[{output}]"),
            Self::Own(name) => write!(formatter, "own {name}"),
            Self::ByteView { lifetime } => write!(formatter, "&'{lifetime} mut [u8]"),
            Self::Ref {
                lifetime,
                mutable,
                target,
            } => {
                let qualifier = if *mutable { "mut " } else { "" };
                write!(formatter, "&'{lifetime} {qualifier}{target}")
            }
        }
    }
}

impl Type {
    pub(crate) fn lifetime(&self) -> Option<&str> {
        match self {
            Self::Ref { lifetime, .. } | Self::ByteView { lifetime } => Some(lifetime),
            _ => None,
        }
    }

    pub(crate) fn is_exclusive(&self) -> bool {
        matches!(
            self,
            Self::Ref { mutable: true, .. } | Self::ByteView { .. }
        )
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Block {
    pub statements: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Stmt {
    Bind {
        name: String,
        mutable: bool,
        ty: Option<Type>,
        value: Expr,
        span: Span,
    },
    Assign {
        place: Place,
        value: Expr,
    },
    Return(Expr, Span),
    Yield(Expr, Span),
    Expr(Expr),
    If {
        condition: Expr,
        yes: Block,
        no: Block,
    },
    Match {
        value: Expr,
        arms: Vec<MatchArm>,
        span: Span,
    },
    Loop(Block),
    Unroll {
        name: String,
        range: std::ops::Range<u32>,
        body: Block,
        span: Span,
    },
    Region {
        lifetime: String,
        body: Block,
        span: Span,
    },
    Break(Span),
    Continue(Span),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MatchArm {
    pub variant: String,
    pub bindings: Option<Vec<String>>,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Place {
    pub name: String,
    pub deref: bool,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Actual {
    Lifetime(String),
    Type(String),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum ExprKind {
    Unsafe(Box<Expr>),
    Await(Box<Expr>),
    Yield(Box<Expr>),
    TaskFailure(Box<Expr>),
    ThreadEntry(String),
    Copy(Place),
    ViewPlace(String),
    Move(String),
    Borrow {
        mutable: bool,
        lifetime: String,
        name: String,
    },
    Call {
        name: String,
        actuals: Vec<Actual>,
        args: Vec<Expr>,
        token_offset: usize,
    },
    Variant {
        ty: String,
        variant: String,
        payload: Vec<Expr>,
    },
    Integer {
        digits: String,
        ty: Option<String>,
        #[serde(default)]
        token_offset: usize,
    },
    Float {
        number: String,
        #[serde(deserialize_with = "deserialize_float_type")]
        ty: FloatTypeName,
    },
    StringLiteral(String),
    Bool(bool),
    Unit,
    Not(Box<Expr>),
    Conditional {
        logical: bool,
        condition: Box<Expr>,
        yes: Box<Expr>,
        no: Box<Expr>,
    },
    TemporaryBorrow {
        mutable: bool,
        name: String,
    },
    IsVariant {
        value: Box<Expr>,
        variant: String,
        variant_span: Span,
    },
}

impl Expr {
    pub(crate) fn can_suspend(&self) -> bool {
        match &self.kind {
            ExprKind::Await(_) | ExprKind::Yield(_) => true,
            ExprKind::Unsafe(value)
            | ExprKind::Not(value)
            | ExprKind::TaskFailure(value)
            | ExprKind::IsVariant { value, .. } => value.can_suspend(),
            ExprKind::Conditional {
                condition, yes, no, ..
            } => condition.can_suspend() || yes.can_suspend() || no.can_suspend(),
            ExprKind::Call { args, .. } | ExprKind::Variant { payload: args, .. } => {
                args.iter().any(Self::can_suspend)
            }
            _ => false,
        }
    }
}

type FloatTypeName = &'static str;

fn deserialize_float_type<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<&'static str, D::Error> {
    match <&str>::deserialize(deserializer)? {
        "f32" => Ok("f32"),
        "f64" => Ok("f64"),
        _ => Err(serde::de::Error::custom("invalid float type")),
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ByteViewOp {
    Create,
    Len,
    Load,
    Store,
    Split,
}

impl ByteViewOp {
    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(match name {
            "view_bytes_mut" => Self::Create,
            "view_len" => Self::Len,
            "load_byte" => Self::Load,
            "store_byte" => Self::Store,
            "split_bytes_mut" => Self::Split,
            _ => return None,
        })
    }
}

pub(crate) fn finite_float_bits(number: &str, ty: &str) -> Option<u64> {
    match ty {
        "f32" => {
            let value: f32 = number.parse().ok()?;
            value.is_finite().then(|| u64::from(value.to_bits()))
        }
        "f64" => {
            let value: f64 = number.parse().ok()?;
            value.is_finite().then(|| value.to_bits())
        }
        _ => unreachable!("unknown float type"),
    }
}
