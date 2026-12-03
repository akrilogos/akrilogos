use std::collections::{BTreeMap, BTreeSet};

use crate::{
    ast::{Block, Expr, ExprKind, Stmt},
    diagnostics::Span,
};

type LiveBindings<'a> = BTreeSet<&'a str>;

struct LoopTargets<'a, 'live> {
    on_break: &'live LiveBindings<'a>,
    on_continue: &'live LiveBindings<'a>,
}

#[derive(Default)]
pub(super) struct Liveness<'a> {
    before_access: BTreeMap<Span, LiveBindings<'a>>,
}

impl<'a> Liveness<'a> {
    pub(super) fn analyze(body: &'a Block) -> Self {
        let mut liveness = Self::default();
        liveness.block(body, LiveBindings::new(), None);
        liveness
    }

    pub(super) fn before(&self, span: Span) -> impl Iterator<Item = &'a str> + '_ {
        self.before_access.get(&span).into_iter().flatten().copied()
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
                        live.insert(&place.name);
                    } else {
                        live.remove(place.name.as_str());
                    }
                    // The assignment accesses its destination after evaluating the RHS.
                    self.before_access.insert(place.span, live.clone());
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
                    live.extend(yes);
                    self.expr(condition, &mut live);
                }
                Stmt::Match { value, arms, .. } => {
                    let after_match = std::mem::take(&mut live);
                    for arm in arms {
                        let mut before_arm = self.block(&arm.body, after_match.clone(), targets);
                        for binding in arm.bindings.iter().flatten() {
                            before_arm.remove(binding.as_str());
                        }
                        live.extend(before_arm);
                    }
                    self.expr(value, &mut live);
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
            ExprKind::Copy(place) => {
                live.insert(&place.name);
                self.before_access.insert(place.span, live.clone());
            }
            ExprKind::Move(name) | ExprKind::Borrow { name, .. } | ExprKind::ViewPlace(name) => {
                live.insert(name);
                self.before_access.insert(expr.span, live.clone());
            }
            ExprKind::Call { args, .. } => {
                for arg in args.iter().rev() {
                    self.expr(&arg.value, live);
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
