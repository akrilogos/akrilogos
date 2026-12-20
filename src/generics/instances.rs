//! Validate concrete obligations without emitting LLVM. Follow the same
//! compile-time branches as lowering, including exits from unrolled loops.
//! A work queue makes same-key recursion finite and keeps growing chains off
//! the native call stack.
use super::*;
use crate::{
    diagnostics::{Diagnostic, Span},
    lexer::integer_value,
    project::ConstantError,
};
use std::collections::{BTreeSet, VecDeque};

type Checked<T = ()> = Result<T, Box<Diagnostic>>;

struct Work<'a> {
    functions: &'a Functions<'a>,
    info: &'a [InferredTypes],
    pending: VecDeque<(Instance, Span)>,
    seen: BTreeSet<Instance>,
    counts: Vec<usize>,
}

impl Work<'_> {
    fn enqueue(&mut self, instance: Instance, site: Span) -> Checked {
        let index = instance.function;
        if !self.seen.insert(instance.clone()) {
            return Ok(());
        }
        self.counts[index] += 1;
        if self.counts[index] > MAX_INSTANCES {
            let function = self.functions.definitions[index];
            let mut error = Diagnostic::error(
                function.span,
                "T002",
                format!(
                    "more than {MAX_INSTANCES} compile-time specializations of `{}`",
                    function.name
                ),
            );
            error.add_related(site, "this call requires another specialization");
            return Err(Box::new(error));
        }
        self.pending.push_back((instance, site));
        Ok(())
    }
}

pub(crate) fn check_instances(functions: &Functions<'_>, info: &[InferredTypes]) -> Checked {
    let mut work = Work {
        functions,
        info,
        pending: VecDeque::new(),
        seen: BTreeSet::new(),
        counts: vec![0; info.len()],
    };
    // Check all independently instantiable definitions, including library
    // entry points when the current build happens to request an executable.
    for (index, (function, checked)) in functions.definitions.iter().zip(info).enumerate() {
        if function.body.is_some()
            && checked.runtime_parameters.is_empty()
            && !function.params.iter().any(|p| p.comptime)
            && !checked.generic_callees.is_empty()
        {
            work.enqueue(
                Instance {
                    function: index,
                    types: vec![],
                    constants: vec![],
                },
                function.span,
            )?;
        }
    }
    while let Some((instance, site)) = work.pending.pop_front() {
        let function = functions.definitions[instance.function];
        let Some(body) = &function.body else { continue };
        let checked = &info[instance.function];
        let types = instance.type_map(function, checked);
        if !types.is_empty() {
            for ty in checked
                .expression_types
                .values()
                .chain(checked.place_types.values())
                .chain(checked.projection_bases.values())
            {
                check_complexity(functions, ty, &types, site)?;
            }
        }
        let mut visitor = Visitor {
            work: &mut work,
            file: function.span.file,
            checked,
            constants: instance.constant_map(function),
            scalar_types: constant_types(&types, checked),
            types,
        };
        if let Err(mut diagnostic) = visitor.block(body) {
            if !instance.types.is_empty() || !instance.constants.is_empty() {
                diagnostic.add_related(site, "specialization requested here");
            }
            return Err(diagnostic);
        }
    }
    Ok(())
}

struct Visitor<'a, 'w> {
    work: &'w mut Work<'a>,
    file: usize,
    checked: &'a InferredTypes,
    types: TypeMap<'a>,
    constants: BTreeMap<&'a str, u64>,
    scalar_types: Cow<'a, BTreeMap<usize, Type>>,
}

#[derive(Default)]
struct Flow {
    next: bool,
    breaks: bool,
    continues: bool,
}

impl Flow {
    fn merge(&mut self, other: Flow) {
        self.next |= other.next;
        self.breaks |= other.breaks;
        self.continues |= other.continues;
    }
}

impl<'a> Visitor<'a, '_> {
    fn evaluate(&self, expr: &Expr) -> Result<u64, ConstantError> {
        self.work
            .functions
            .evaluate_constant(self.file, &self.constants, &self.scalar_types, expr)
    }

    fn block(&mut self, block: &'a Block) -> Checked<Flow> {
        let mut flow = Flow {
            next: true,
            ..Flow::default()
        };
        for statement in &block.statements {
            if !flow.next {
                break;
            }
            flow.next = false;
            flow.merge(self.statement(statement)?);
        }
        Ok(flow)
    }

    fn statement(&mut self, statement: &'a Stmt) -> Checked<Flow> {
        let mut flow = Flow::default();
        match statement {
            Stmt::Bind { value, .. } | Stmt::Expr(value) | Stmt::Yield(value, _) => {
                self.expr(value)?;
                flow.next = true;
            }
            Stmt::Assign { place, value } => {
                self.expr(value)?;
                for index in place.indices() {
                    self.expr(index)?;
                }
                flow.next = true;
            }
            Stmt::Return(value, _) => self.expr(value)?,
            Stmt::If { condition, yes, no } => {
                self.expr(condition)?;
                match self.evaluate(condition) {
                    Ok(0) => return self.block(no),
                    Ok(_) => return self.block(yes),
                    Err(_) => {
                        flow.merge(self.block(yes)?);
                        flow.merge(self.block(no)?);
                    }
                }
            }
            Stmt::Match { value, arms, .. } => {
                self.expr(value)?;
                for arm in arms {
                    flow.merge(self.block(&arm.body)?);
                }
            }
            Stmt::Unroll {
                name, range, body, ..
            } => {
                let mut advance = true;
                for i in range.clone() {
                    self.constants.insert(name, u64::from(i));
                    let iteration = self.block(body)?;
                    self.constants.remove(name.as_str());
                    flow.next |= iteration.breaks;
                    advance = iteration.next || iteration.continues;
                    if !advance {
                        break;
                    }
                }
                flow.next |= advance;
            }
            Stmt::Loop(body) => flow.next = self.block(body)?.breaks,
            Stmt::ForSlice { slice, body, .. } => {
                self.expr(slice)?;
                self.block(body)?;
                flow.next = true;
            }
            Stmt::Region { body, .. } => return self.block(body),
            Stmt::Break(_) => flow.breaks = true,
            Stmt::Continue(_) => flow.continues = true,
        }
        Ok(flow)
    }

    fn expr(&mut self, expr: &Expr) -> Checked {
        if let Some(&length) = self.checked.array_index_limits.get(&expr.id) {
            if let Ok(value) = self.evaluate(expr) {
                if value >= u64::from(length) {
                    return Err(Box::new(Diagnostic::error(
                        expr.span,
                        "T001",
                        format!("array index {value} is out of bounds for length {length}"),
                    )));
                }
            }
        }
        match &expr.kind {
            ExprKind::Integer {
                digits,
                ty: None,
                token_offset,
            } => {
                if let Some(Type::Plain(name)) = self
                    .checked
                    .integers
                    .get(token_offset)
                    .and_then(|param| self.types.get(param.as_str()))
                {
                    if integer_value(digits)
                        .is_ok_and(|v| v > self.work.functions.integer_max(name))
                    {
                        return Err(Box::new(Diagnostic::error(
                            expr.span,
                            "T001",
                            format!("integer literal out of range for `{name}`"),
                        )));
                    }
                }
            }
            ExprKind::Conditional {
                condition, yes, no, ..
            } => {
                self.expr(condition)?;
                match self.evaluate(condition) {
                    Ok(0) => self.expr(no)?,
                    Ok(_) => self.expr(yes)?,
                    Err(_) => {
                        self.expr(yes)?;
                        self.expr(no)?;
                    }
                }
            }
            ExprKind::Call {
                args, token_offset, ..
            }
            | ExprKind::AssociatedCall {
                args, token_offset, ..
            } => {
                for arg in args {
                    self.expr(arg)?;
                }
                if self.checked.generic_callees.contains_key(token_offset) {
                    self.call(*token_offset, args, expr.span)?;
                }
            }
            ExprKind::Not(x)
            | ExprKind::Negate(x)
            | ExprKind::Unsafe(x)
            | ExprKind::Await(x)
            | ExprKind::Yield(x)
            | ExprKind::TaskFailure(x)
            | ExprKind::Field { base: x, .. }
            | ExprKind::IsVariant { value: x, .. } => self.expr(x)?,
            ExprKind::Binary { left, right, .. }
            | ExprKind::Index {
                base: left,
                index: right,
            } => {
                self.expr(left)?;
                self.expr(right)?;
            }
            ExprKind::StartTask {
                allocator,
                task,
                failure,
            } => {
                self.expr(allocator)?;
                self.expr(task)?;
                self.expr(failure)?;
            }
            ExprKind::ByteView { args, .. }
            | ExprKind::Slice { args, .. }
            | ExprKind::Array(args)
            | ExprKind::Variant { payload: args, .. } => {
                for arg in args {
                    self.expr(arg)?;
                }
            }
            ExprKind::Struct { fields, .. } => {
                for (_, value) in fields {
                    self.expr(value)?;
                }
            }
            ExprKind::Copy(place)
            | ExprKind::Move(place)
            | ExprKind::Borrow { place, .. }
            | ExprKind::TemporaryBorrow { place, .. } => {
                for index in place.indices() {
                    self.expr(index)?;
                }
            }
            ExprKind::Integer { .. }
            | ExprKind::Float { .. }
            | ExprKind::Bool(_)
            | ExprKind::Unit
            | ExprKind::StringLiteral(_)
            | ExprKind::ViewPlace(_)
            | ExprKind::ThreadEntry(_) => {}
        }
        Ok(())
    }

    fn call(&mut self, offset: usize, args: &[Expr], site: Span) -> Checked {
        let functions = self.work.functions;
        let (module, name) = &self.checked.generic_callees[&offset];
        let file = functions.file_for_key(module).expect("checked module");
        let index = functions
            .lookup_function(file, name)
            .expect("checked callee");
        let arguments = &self.checked.calls[&offset];
        for ty in arguments {
            check_complexity(functions, ty, &self.types, site)?;
        }
        let target = resolve_call(functions, self.work.info, index, arguments, &self.types)
            .ok_or_else(|| {
                Diagnostic::error(
                    site,
                    "T002",
                    "cannot resolve a finite static implementation",
                )
            })?;
        let callee = functions.definitions[target.index];
        if callee.body.is_none() {
            return Ok(());
        }
        let mut constants = Vec::new();
        for (p, arg) in callee.params.iter().zip(args) {
            if p.comptime {
                constants.push(self.evaluate(arg).map_err(|error| match error {
                    ConstantError::DivisionByZero(span) => Diagnostic::error(
                        span,
                        "T002",
                        "integer division by zero in comptime argument",
                    ),
                    ConstantError::Overflow(span) => Diagnostic::error(
                        span,
                        "T001",
                        "integer arithmetic overflows its type at compile time",
                    ),
                    ConstantError::Unknown => Diagnostic::error(
                        arg.span,
                        "T002",
                        "comptime argument cannot be evaluated to a constant value",
                    ),
                })?);
            }
        }
        self.work.enqueue(
            Instance {
                function: target.index,
                types: target.runtime_types,
                constants,
            },
            site,
        )
    }
}
