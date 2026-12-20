use crate::diagnostics::Span;
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Program {
    pub functions: Vec<Function>,
    pub enums: Vec<EnumDecl>,
    pub structs: Vec<StructDecl>,
    pub traits: Vec<TraitDecl>,
    pub trait_impls: Vec<TraitImpl>,
    pub modules: Vec<ModuleDecl>,
    pub imports: Vec<Import>,
    pub(crate) needs_std_bytes: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TraitDecl {
    pub name: String,
    pub public: bool,
    pub methods: Vec<TraitMethod>,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TraitMethod {
    pub name: String,
    pub signature: Function,
    pub dispatch_function: String,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct TraitImpl {
    pub trait_name: String,
    pub formals: Vec<Formal>,
    pub for_type: Type,
    pub methods: Vec<ImplMethod>,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ImplMethod {
    pub name: String,
    pub function_name: String,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StructDecl {
    pub name: String,
    pub public: bool,
    pub formals: Vec<Formal>,
    pub fields: Vec<StructField>,
    pub span: Span,
}

impl StructDecl {
    /// Vector coordinates are independent of field declaration order.
    pub(crate) fn vector_layout(&self, dimension: usize) -> Option<Vec<usize>> {
        if self.fields.len() != dimension {
            return None;
        }
        ["x", "y", "z", "w"]
            .get(..dimension)?
            .iter()
            .map(|name| self.fields.iter().position(|field| field.name == *name))
            .collect()
    }

    /// Map row-major matrix coordinates to the actual field declaration order.
    pub(crate) fn matrix_layout(&self) -> Option<(usize, Vec<usize>)> {
        let count = self.fields.len();
        let side = (1..=10).find(|n| n * n == count)?;
        let mut indices = vec![None; count];
        for (index, field) in self.fields.iter().enumerate() {
            let [b'm', row @ b'0'..=b'9', col @ b'0'..=b'9'] = field.name.as_bytes() else {
                return None;
            };
            let (row, col) = (usize::from(row - b'0'), usize::from(col - b'0'));
            if row >= side || col >= side {
                return None;
            }
            indices[row * side + col] = Some(index);
        }
        Some((side, indices.into_iter().collect::<Option<_>>()?))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct StructField {
    pub name: String,
    pub ty: Type,
    pub span: Span,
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
    /// Synthetic interface signature lowered through a coherent static implementation.
    pub trait_method: Option<(String, String)>,
    pub span: Span,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Deserialize, Serialize)]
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

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Deserialize, Serialize)]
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
    Type { name: String, bounds: Vec<String> },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Param {
    pub name: String,
    pub ty: Type,
    pub comptime: bool,
    pub span: Span,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Deserialize, Serialize)]
pub enum Type {
    Plain(String),
    Struct {
        id: usize,
        name: String,
        args: Vec<Type>,
    },
    /// Parsed generic type application, resolved to a nominal declaration by the checker.
    Applied {
        name: String,
        args: Vec<Type>,
    },
    Array {
        element: Box<Type>,
        length: u32,
    },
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
    Slice {
        lifetime: String,
        mutable: bool,
        element: Box<Type>,
    },
    Ref {
        lifetime: String,
        mutable: bool,
        target: TypeName,
    },
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
pub struct TypeName {
    pub name: String,
    pub args: Vec<Type>,
    pub nominal: Option<Nominal>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
pub enum Nominal {
    Struct(usize),
    Enum(usize),
}

impl TypeName {
    pub(crate) fn as_type(&self) -> Type {
        let name = self.name.clone();
        let args = self.args.clone();
        match self.nominal {
            Some(Nominal::Struct(id)) => Type::Struct { id, name, args },
            Some(Nominal::Enum(id)) => Type::Enum { id, name },
            None if args.is_empty() => Type::Plain(name),
            None => Type::Applied { name, args },
        }
    }
}

impl Type {
    pub(crate) fn as_name(&self) -> Option<TypeName> {
        let (name, args, nominal) = match self {
            Self::Plain(name) => (name, vec![], None),
            Self::Enum { id, name } => (name, vec![], Some(Nominal::Enum(*id))),
            Self::Struct { id, name, args } => (name, args.clone(), Some(Nominal::Struct(*id))),
            Self::Applied { name, args } => (name, args.clone(), None),
            _ => return None,
        };
        Some(TypeName {
            name: name.clone(),
            args,
            nominal,
        })
    }
}

impl fmt::Display for TypeName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.name)?;
        if !self.args.is_empty() {
            write!(
                formatter,
                "[{}]",
                self.args
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            )?;
        }
        Ok(())
    }
}

impl fmt::Display for Type {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Plain(name) | Self::Enum { name, .. } => formatter.write_str(name),
            Self::Struct { name, args, .. } if args.is_empty() => formatter.write_str(name),
            Self::Struct { name, args, .. } | Self::Applied { name, args } => write!(
                formatter,
                "{name}[{}]",
                args.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Array { element, length } => write!(formatter, "{element}[{length}]"),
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
            Self::Slice {
                lifetime,
                mutable,
                element,
            } => {
                let qualifier = if *mutable { "mut " } else { "" };
                if lifetime.is_empty() || lifetime.starts_with('@') {
                    write!(formatter, "&{qualifier}[{element}]")
                } else {
                    write!(formatter, "&'{lifetime} {qualifier}[{element}]")
                }
            }
            Self::Ref {
                lifetime,
                mutable,
                target,
            } => {
                let qualifier = if *mutable { "mut " } else { "" };
                if lifetime.is_empty() || lifetime.starts_with('@') {
                    write!(formatter, "&{qualifier}{target}")
                } else {
                    write!(formatter, "&'{lifetime} {qualifier}{target}")
                }
            }
        }
    }
}

impl Type {
    pub(crate) fn lifetime(&self) -> Option<&str> {
        match self {
            Self::Ref { lifetime, .. } | Self::Slice { lifetime, .. } => Some(lifetime),
            _ => None,
        }
    }

    pub(crate) fn slice_element(&self) -> Option<&Type> {
        match self {
            Self::Slice { element, .. } => Some(element),
            _ => None,
        }
    }

    pub(crate) fn is_mut_byte_slice(&self) -> bool {
        matches!(self, Self::Slice { mutable: true, element, .. }
            if matches!(element.as_ref(), Self::Plain(name) if name == "u8"))
    }

    pub(crate) fn is_exclusive(&self) -> bool {
        matches!(
            self,
            Self::Ref { mutable: true, .. } | Self::Slice { mutable: true, .. }
        )
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Block {
    pub statements: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum SliceIteration {
    #[default]
    Value,
    Shared,
    Exclusive,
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
    ForSlice {
        #[serde(default)]
        mode: SliceIteration,
        name: String,
        slice: Expr,
        body: Block,
        span: Span,
    },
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
    pub token_offset: usize,
    pub name: String,
    pub deref: bool,
    pub projections: Vec<Projection>,
    pub span: Span,
}

impl Place {
    pub(crate) fn indices(&self) -> impl DoubleEndedIterator<Item = &Expr> {
        self.projections
            .iter()
            .filter_map(|projection| match projection {
                Projection::Index(index) => Some(index.as_ref()),
                Projection::Field(_) => None,
            })
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Projection {
    Field(String),
    Index(Box<Expr>),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Actual {
    Lifetime(String),
    Type(Type),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Expr {
    /// Function-local identity, stable across whitespace and comment edits.
    pub id: usize,
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum ExprKind {
    Unsafe(Box<Expr>),
    Await(Box<Expr>),
    Yield(Box<Expr>),
    TaskFailure(Box<Expr>),
    StartTask {
        allocator: Box<Expr>,
        task: Box<Expr>,
        failure: Box<Expr>,
    },
    ByteView {
        operation: ByteViewOp,
        actuals: Vec<Actual>,
        args: Vec<Expr>,
    },
    Slice {
        operation: SliceOp,
        actuals: Vec<Actual>,
        args: Vec<Expr>,
    },
    ThreadEntry(String),
    Copy(Place),
    Field {
        base: Box<Expr>,
        name: String,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Struct {
        name: String,
        type_args: Vec<Type>,
        fields: Vec<(String, Expr)>,
    },
    Array(Vec<Expr>),
    ViewPlace(String),
    Move(Place),
    Borrow {
        mutable: bool,
        lifetime: String,
        place: Place,
    },
    Call {
        name: String,
        actuals: Vec<Actual>,
        args: Vec<Expr>,
        token_offset: usize,
    },
    AssociatedCall {
        name: String,
        member: String,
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
    Negate(Box<Expr>),
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Conditional {
        logical: bool,
        condition: Box<Expr>,
        yes: Box<Expr>,
        no: Box<Expr>,
    },
    TemporaryBorrow {
        mutable: bool,
        place: Place,
    },
    IsVariant {
        value: Box<Expr>,
        variant: String,
        variant_span: Span,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    MatrixMultiply,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl BinaryOp {
    pub(crate) fn is_equality(self) -> bool {
        matches!(self, Self::Equal | Self::NotEqual)
    }

    pub(crate) fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Equal
                | Self::NotEqual
                | Self::Less
                | Self::LessEqual
                | Self::Greater
                | Self::GreaterEqual
        )
    }
}

impl Expr {
    pub(crate) fn can_suspend(&self) -> bool {
        match &self.kind {
            ExprKind::Await(_) | ExprKind::Yield(_) => true,
            ExprKind::Unsafe(value)
            | ExprKind::Not(value)
            | ExprKind::Negate(value)
            | ExprKind::TaskFailure(value)
            | ExprKind::IsVariant { value, .. } => value.can_suspend(),
            ExprKind::StartTask {
                allocator,
                task,
                failure,
                ..
            } => allocator.can_suspend() || task.can_suspend() || failure.can_suspend(),
            ExprKind::Conditional {
                condition, yes, no, ..
            } => condition.can_suspend() || yes.can_suspend() || no.can_suspend(),
            ExprKind::Binary { left, right, .. } => left.can_suspend() || right.can_suspend(),
            ExprKind::Struct { fields, .. } => fields.iter().any(|(_, value)| value.can_suspend()),
            ExprKind::AssociatedCall { args, .. } => args.iter().any(Self::can_suspend),
            ExprKind::Array(values) => values.iter().any(Self::can_suspend),
            ExprKind::Field { base, .. } => base.can_suspend(),
            ExprKind::Index { base, index } => base.can_suspend() || index.can_suspend(),
            ExprKind::Copy(place)
            | ExprKind::Move(place)
            | ExprKind::Borrow { place, .. }
            | ExprKind::TemporaryBorrow { place, .. } => place.indices().any(Self::can_suspend),
            ExprKind::ByteView { args, .. }
            | ExprKind::Slice { args, .. }
            | ExprKind::Call { args, .. }
            | ExprKind::Variant { payload: args, .. } => args.iter().any(Self::can_suspend),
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

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub enum ByteViewOp {
    Create,
    Len,
    Load,
    Store,
    Split,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub enum SliceOp {
    FromShared,
    FromMutable,
    Len,
    Subslice,
    SplitAt,
    Fill,
    Copy,
}

impl SliceOp {
    pub(crate) fn named(name: &str) -> Option<Self> {
        Some(match name {
            "slice_from_ref" => Self::FromShared,
            "slice_from_mut" => Self::FromMutable,
            "slice_len" => Self::Len,
            "slice_subslice" => Self::Subslice,
            "split_slice_at" => Self::SplitAt,
            "slice_fill" => Self::Fill,
            "slice_copy" => Self::Copy,
            _ => return None,
        })
    }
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

/// Encode an integer literal at its inferred type, including numeric generic instances.
pub(crate) fn integer_literal_bits(value: u64, ty: &str) -> u64 {
    match ty {
        "f32" => u64::from((value as f32).to_bits()),
        "f64" => (value as f64).to_bits(),
        _ => value,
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
