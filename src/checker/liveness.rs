use std::collections::BTreeMap;

use crate::{
    ast::{Block, Expr, ExprKind, Stmt},
    diagnostics::Span,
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
pub(super) struct Liveness<'a> {
    before_access: BTreeMap<Span, LiveBindings<'a>>,
    unroll_depth: usize,
}

impl<'a> Liveness<'a> {
    pub(super) fn analyze(body: &'a Block) -> Self {
        let mut liveness = Self::default();
        liveness.block(body, LiveBindings::new(), None);
        liveness
    }

    pub(super) fn before(&self, span: Span) -> impl Iterator<Item = (&'a str, Span)> + '_ {
        self.before_access
            .get(&span)
            .into_iter()
            .flatten()
            .map(|(&name, &use_span)| (name, use_span))
    }

    fn record(&mut self, span: Span, live: &LiveBindings<'a>) {
        if self.unroll_depth == 0 {
            self.before_access.insert(span, live.clone());
        } else {
            // Expanded iterations share source spans, so retain uses from every iteration.
            merge_uses(self.before_access.entry(span).or_default(), live.clone());
        }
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
                Stmt::If { condition, yes, no } => {
                    let yes = self.block(yes, live.clone(), targets);
                    live = self.block(no, live, targets);
                    merge_uses(&mut live, yes);
                    self.expr(condition, &mut live);
                }
                Stmt::Match { value, arms, .. } => {
                    let after_match = std::mem::take(&mut live);
                    for arm in arms {
                        let mut before_arm = self.block(&arm.body, after_match.clone(), targets);
                        for binding in arm
                            .patterns
                            .iter()
                            .filter_map(|pattern| pattern.bindings.as_ref())
                            .flatten()
                        {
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
                    self.unroll_depth += 1;
                    for _ in range.clone() {
                        live = self.block(
                            body,
                            live.clone(),
                            Some(&LoopTargets {
                                on_break: &exit,
                                on_continue: &live,
                            }),
                        );
                        live.remove(name.as_str());
                    }
                    self.unroll_depth -= 1;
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
            ExprKind::Unsafe(value) | ExprKind::Not(value) => self.expr(value, live),
            ExprKind::Conditional {
                condition, yes, no, ..
            } => {
                let mut yes_live = live.clone();
                self.expr(yes, &mut yes_live);
                self.expr(no, live);
                merge_uses(live, yes_live);
                self.expr(condition, live);
            }
            ExprKind::Copy(place) => {
                live.insert(&place.name, place.span);
                self.record(place.span, live);
            }
            ExprKind::Move(name) | ExprKind::Borrow { name, .. } | ExprKind::ViewPlace(name) => {
                live.insert(name, expr.span);
                self.record(expr.span, live);
            }
            ExprKind::Call { args, .. } => {
                for arg in args.iter().rev() {
                    self.expr(arg, live);
                }
            }
            ExprKind::Variant { payload, .. } => {
                if let Some(payload) = payload {
                    self.expr(payload, live);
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
