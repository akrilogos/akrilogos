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

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct VariantDecl {
    pub name: String,
    pub payload: Option<String>,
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

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Function {
    pub public: bool,
    pub name: String,
    pub formals: Vec<Formal>,
    pub params: Vec<Param>,
    pub result: Type,
    pub origins: Vec<String>,
    pub effects: Vec<String>,
    pub body: Option<Block>,
    pub span: Span,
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
    pub patterns: Vec<MatchPattern>,
    pub body: Block,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MatchPattern {
    pub qualifier: MatchQualifier,
    pub variant: String,
    pub bindings: Option<Vec<String>>,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum MatchQualifier {
    Explicit(String),
    Inferred,
    Bare,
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
pub struct Arg {
    pub comptime: bool,
    pub value: Expr,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum ExprKind {
    Unsafe(Box<Expr>),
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
        args: Vec<Arg>,
    },
    Variant {
        ty: String,
        variant: String,
        payload: Option<Box<Expr>>,
    },
    Integer {
        digits: String,
        ty: String,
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

pub(crate) const BYTE_VIEW_ADAPTER: &str = "ak_std_view_bytes_mut";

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
