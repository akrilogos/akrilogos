use std::collections::{BTreeMap, BTreeSet};

use crate::{
    ast::{Block, Expr, ExprKind, Stmt},
    diagnostics::Span,
    project::Functions,
};

// Each live binding carries a use reachable before its next definition.
type LiveBindings<'a> = BTreeMap<&'a str, Span>;

fn merge_uses<'a>(live: &mut LiveBindings<'a>, incoming: LiveBindings<'a>) {
    for (name, span) in incoming {
        // Choose a deterministic witness at a join, including loop back edges.
        let witness = live.entry(name).or_insert(span);
        *witness = (*witness).min(span);
    }
}

struct LoopTargets<'a, 'live> {
    on_break: &'live LiveBindings<'a>,
    on_continue: &'live LiveBindings<'a>,
}

#[derive(Default)]
pub(crate) struct Liveness<'a> {
    // Expanded iterations share source spans but can have different live bindings.
    suspensions: BTreeSet<Span>,
    before_access: BTreeMap<Span, BTreeMap<Vec<u32>, LiveBindings<'a>>>,
}

struct Analysis<'a, 'functions> {
    liveness: Liveness<'a>,
    functions: &'functions Functions<'a>,
    file: usize,
    constants: BTreeMap<&'a str, u64>,
    iterations: Vec<u32>,
}

impl<'a> Liveness<'a> {
    pub(crate) fn analyze(body: &'a Block, functions: &Functions<'a>, file: usize) -> Self {
        let mut analysis = Analysis {
            liveness: Self::default(),
            functions,
            file,
            constants: BTreeMap::new(),
            iterations: Vec::new(),
        };
        analysis.block(body, LiveBindings::new(), None);
        analysis.liveness
    }

    pub(crate) fn across_suspensions(&self) -> BTreeSet<&'a str> {
        self.suspensions
            .iter()
            .filter_map(|span| self.before_access.get(span))
            .flat_map(|iterations| iterations.values())
            .flat_map(|bindings| bindings.keys().copied())
            .collect()
    }

    pub(super) fn before(
        &self,
        span: Span,
        iterations: &[u32],
    ) -> impl Iterator<Item = (&'a str, Span)> + '_ {
        self.before_access
            .get(&span)
            .and_then(|access| access.get(iterations))
            .into_iter()
            .flatten()
            .map(|(&name, &use_span)| (name, use_span))
    }
}

impl<'a> Analysis<'a, '_> {
    fn constant_condition(&self, condition: &Expr) -> Option<bool> {
        self.functions
            .compile_time_value(self.file, &self.constants, condition)
            .map(|value| value != 0)
    }

    fn record(&mut self, span: Span, live: &LiveBindings<'a>) {
        self.liveness
            .before_access
            .entry(span)
            .or_default()
            .insert(self.iterations.clone(), live.clone());
    }

    fn block(
        &mut self,
        block: &'a Block,
        mut live: LiveBindings<'a>,
        targets: Option<&LoopTargets<'a, '_>>,
    ) -> LiveBindings<'a> {
        for statement in block.statements.iter().rev() {
            match statement {
                Stmt::Bind { name, value, .. } => {
                    live.remove(name.as_str());
                    self.expr(value, &mut live);
                }
                Stmt::Assign { place, value } => {
                    if place.deref {
                        live.insert(&place.name, place.span);
                    } else {
                        live.remove(place.name.as_str());
                    }
                    // The assignment accesses its destination after evaluating the RHS.
                    self.record(place.span, &live);
                    self.expr(value, &mut live);
                }
                Stmt::Return(value, _) => {
                    live.clear();
                    self.expr(value, &mut live);
                }
                Stmt::Expr(expr) => self.expr(expr, &mut live),
                Stmt::Yield(expr, span) => {
                    self.liveness.suspensions.insert(*span);
                    self.record(*span, &live);
                    self.expr(expr, &mut live);
                }
                Stmt::If { condition, yes, no } => {
                    live = match self.constant_condition(condition) {
                        Some(true) => self.block(yes, live, targets),
                        Some(false) => self.block(no, live, targets),
                        None => {
                            let yes = self.block(yes, live.clone(), targets);
                            let mut no = self.block(no, live, targets);
                            merge_uses(&mut no, yes);
                            self.expr(condition, &mut no);
                            no
                        }
                    };
                }
                Stmt::Match { value, arms, .. } => {
                    let after_match = std::mem::take(&mut live);
                    for arm in arms {
                        let mut before_arm = self.block(&arm.body, after_match.clone(), targets);
                        for binding in arm.bindings.iter().flatten() {
                            before_arm.remove(binding.as_str());
                        }
                        merge_uses(&mut live, before_arm);
                    }
                    self.expr(value, &mut live);
                }
                Stmt::Unroll {
                    name, range, body, ..
                } => {
                    let exit = live.clone();
                    for attempt in range.clone().rev() {
                        let outer = self.constants.insert(name, u64::from(attempt));
                        self.iterations.push(attempt);
                        live = self.block(
                            body,
                            live.clone(),
                            Some(&LoopTargets {
                                on_break: &exit,
                                on_continue: &live,
                            }),
                        );
                        self.iterations.pop();
                        if let Some(outer) = outer {
                            self.constants.insert(name, outer);
                        } else {
                            self.constants.remove(name.as_str());
                        }
                        live.remove(name.as_str());
                    }
                }
                Stmt::Loop(body) => {
                    let mut header = LiveBindings::new();
                    loop {
                        let before_body = self.block(
                            body,
                            header.clone(),
                            Some(&LoopTargets {
                                on_break: &live,
                                on_continue: &header,
                            }),
                        );
                        if header == before_body {
                            live = header;
                            break;
                        }
                        header = before_body;
                    }
                }
                Stmt::Region { body, .. } => live = self.block(body, live, targets),
                Stmt::Break(_) => {
                    if let Some(targets) = targets {
                        live.clone_from(targets.on_break);
                    }
                }
                Stmt::Continue(_) => {
                    if let Some(targets) = targets {
                        live.clone_from(targets.on_continue);
                    }
                }
            }
        }
        live
    }

    fn expr(&mut self, expr: &'a Expr, live: &mut LiveBindings<'a>) {
        match &expr.kind {
            ExprKind::Unsafe(value)
            | ExprKind::Not(value)
            | ExprKind::TaskFailure(value)
            | ExprKind::IsVariant { value, .. } => self.expr(value, live),
            ExprKind::Await(value) | ExprKind::Yield(value) => {
                self.liveness.suspensions.insert(expr.span);
                self.record(expr.span, live);
                self.expr(value, live);
            }
            ExprKind::Conditional {
                condition, yes, no, ..
            } => match self.constant_condition(condition) {
                Some(true) => self.expr(yes, live),
                Some(false) => self.expr(no, live),
                None => {
                    let mut yes_live = live.clone();
                    self.expr(yes, &mut yes_live);
                    self.expr(no, live);
                    merge_uses(live, yes_live);
                    self.expr(condition, live);
                }
            },
            ExprKind::Copy(place) => {
                live.insert(&place.name, place.span);
                self.record(place.span, live);
            }
            ExprKind::Move(name)
            | ExprKind::Borrow { name, .. }
            | ExprKind::TemporaryBorrow { name, .. }
            | ExprKind::ViewPlace(name) => {
                live.insert(name, expr.span);
                self.record(expr.span, live);
            }
            ExprKind::Call {
                name,
                actuals,
                args,
                ..
            } if name == "start_task"
                && actuals.is_empty()
                && self.functions.find(self.file, name).is_none()
                && args.len() == 3 =>
            {
                let mut failure_live = LiveBindings::new();
                self.expr(&args[2], &mut failure_live);
                merge_uses(live, failure_live);
                self.expr(&args[1], live);
                self.expr(&args[0], live);
            }
            ExprKind::Call { args, .. } | ExprKind::Variant { payload: args, .. } => {
                for arg in args.iter().rev() {
                    self.expr(arg, live);
                }
            }
            ExprKind::ThreadEntry(_)
            | ExprKind::Integer { .. }
            | ExprKind::Float { .. }
            | ExprKind::StringLiteral(_)
            | ExprKind::Bool(_)
            | ExprKind::Unit => {}
        }
    }
}
