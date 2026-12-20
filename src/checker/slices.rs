use super::*;

impl Origin {
    // Paths are relative to the original allocation, including across calls
    // and repeated splits. Different parameters already have independent
    // permissions, as checked by the caller.
    fn overlaps(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Param { name, path },
                Self::Param {
                    name: other,
                    path: other_path,
                },
            )
            | (
                Self::Local {
                    binding: name,
                    path,
                    ..
                },
                Self::Local {
                    binding: other,
                    path: other_path,
                    ..
                },
            ) => name == other && aggregates::places_overlap(path, other_path),
            _ => false,
        }
    }
}

impl SliceIteration {
    // Borrowed elements cannot be retained past the current iteration.
    pub(crate) fn item_type(self, element: &Type, source_id: usize) -> Option<Type> {
        if self == Self::Value {
            return Some(element.clone());
        }
        let mutable = self == Self::Exclusive;
        let lifetime = format!("@item:{source_id}");
        Some(match element {
            Type::Array { element, .. } => Type::Slice {
                lifetime,
                mutable,
                element: element.clone(),
            },
            _ => Type::Ref {
                lifetime,
                mutable,
                target: reference_target(element)?,
            },
        })
    }
}

impl FunctionCheck<'_> {
    pub(super) fn iteration_item(
        &mut self,
        entry: &mut Env,
        slice: &Expr,
        mode: SliceIteration,
        reachable: bool,
    ) -> Option<Value> {
        let exclusive = mode == SliceIteration::Exclusive;
        let view = self.slice_operand(entry, slice, exclusive, reachable)?;
        if mode == SliceIteration::Value {
            self.copy_element(&view, slice.span)?;
        }
        let element = view.ty.slice_element()?;
        let Some(ty) = mode.item_type(element, slice.id) else {
            self.error(
                slice.span,
                "T001",
                format!("cannot borrow a slice element of type {element}"),
            );
            return None;
        };

        // The source stays borrowed even if an iteration does not use its item.
        // This also protects a temporary source's owner.
        let mut origins = view.origins;
        if let ExprKind::Copy(place) = &slice.kind {
            origins.insert(Origin::Local {
                loan: LoanId(slice.span),
                binding: place.name.clone(),
                path: Vec::new(),
                mutable: exclusive,
            });
        }
        entry
            .operand_origins
            .extend(origins.iter().cloned().map(|origin| (origin, slice.span)));
        let mut item = Value::new(ty);
        if mode != SliceIteration::Value {
            item.origins = origins;
        }
        Some(item)
    }

    pub(super) fn slice_call(
        &mut self,
        env: &mut Env,
        operation: SliceOp,
        actuals: &[Actual],
        args: &[Expr],
        span: Span,
        reachable: bool,
    ) -> Option<Value> {
        match (operation, actuals, args) {
            (
                SliceOp::FromShared | SliceOp::FromMutable,
                [Actual::Lifetime(lifetime)],
                [Expr {
                    kind: ExprKind::Copy(place),
                    ..
                }, bounds @ ..],
            ) if matches!(bounds, [] | [_, _]) => {
                if !matches!(
                    self.place_type(env, place),
                    Some(Type::Array { .. } | Type::Slice { .. })
                ) {
                    self.error(place.span, "T001", "slice source must be an array or slice");
                    return None;
                }
                self.borrow(
                    env,
                    place,
                    matches!(operation, SliceOp::FromMutable),
                    match bounds {
                        [start, end] => BorrowKind::SliceRange {
                            lifetime,
                            source: &args[0],
                            start,
                            end,
                        },
                        _ => BorrowKind::Named(lifetime),
                    },
                    place.span,
                    reachable,
                )
            }
            (SliceOp::Len, [], [slice]) => {
                self.slice_operand(env, slice, false, reachable)?;
                Some(Value::new(plain("u32")))
            }
            (SliceOp::Subslice, [], [slice, start, end]) => {
                if matches!(slice.kind, ExprKind::TemporaryBorrow { .. }) {
                    self.error(slice.span, "B001", "a sub-slice requires a named borrow");
                    return None;
                }
                let view = self.slice_operand(env, slice, false, reachable)?;
                if view.ty.is_exclusive() && matches!(slice.kind, ExprKind::Copy(_)) {
                    self.error(
                        slice.span,
                        "B002",
                        "sub-slicing an exclusive slice requires moving it",
                    );
                    return None;
                }
                self.with_view_operand(env, slice, &view.origins, |this, env| {
                    for arg in [start, end] {
                        this.view_operand(env, arg, &plain("u32"), reachable)?;
                    }
                    Some(())
                })?;
                Some(view)
            }
            (SliceOp::Fill, [], [slice, value]) => {
                let view = self.slice_operand(env, slice, true, reachable)?;
                let element = self.copy_element(&view, slice.span)?;
                self.with_view_operand(env, slice, &view.origins, |this, env| {
                    this.view_operand(env, value, &element, reachable)
                })?;
                Some(Value::new(plain("unit")))
            }
            (SliceOp::Copy, [], [destination, source]) => {
                let dst = self.slice_operand(env, destination, true, reachable)?;
                let element = self.copy_element(&dst, destination.span)?;
                let src = self.with_view_operand(env, destination, &dst.origins, |this, env| {
                    this.slice_operand(env, source, false, reachable)
                })?;
                if src.ty.slice_element() != Some(&element) {
                    self.error(
                        source.span,
                        "T001",
                        "slice_copy requires matching element types",
                    );
                    return None;
                }
                if reachable
                    && (src.origins.is_empty()
                        || dst.origins.is_empty()
                        || dst
                            .origins
                            .iter()
                            .any(|d| src.origins.iter().any(|s| d.overlaps(s))))
                {
                    let mut diagnostic = Diagnostic::error(
                        source.span,
                        "B002",
                        "slice_copy requires disjoint slices",
                    );
                    diagnostic
                        .add_related(destination.span, "the destination may overlap this source");
                    self.diagnostics.push(diagnostic);
                    return None;
                }
                Some(Value::new(plain("bool")))
            }
            (SliceOp::SplitAt, _, _) => {
                self.error(span, "T004", "split_slice_at requires a match");
                None
            }
            _ => {
                let message = match operation {
                    SliceOp::FromShared | SliceOp::FromMutable => {
                        "slice creation requires a lifetime and an array or slice place"
                    }
                    SliceOp::Len => "slice_len requires one slice",
                    SliceOp::Subslice => "slice_subslice requires a slice, start, and end",
                    SliceOp::Fill => "slice_fill requires a mutable slice and a value",
                    SliceOp::Copy => "slice_copy requires a destination and source slice",
                    SliceOp::SplitAt => unreachable!(),
                };
                self.error(span, "T001", message);
                None
            }
        }
    }

    // Known half-open ranges can be compared with other ranges and with
    // individual element loans. Dynamic ranges conservatively cover the source.
    pub(super) fn slice_range(
        &mut self,
        env: &mut Env,
        start: &Expr,
        end: &Expr,
        length: Option<u32>,
        reachable: bool,
    ) -> Option<PlaceKey> {
        let mut bound = |arg: &Expr| {
            self.view_operand(env, arg, &plain("u32"), reachable)?;
            let constant = self.functions.compile_time_value_typed(
                self.function.span.file,
                &self.constants,
                &self.inferred_types.expression_types,
                arg,
            );
            if let Some(length) =
                length.filter(|&len| constant.is_some_and(|value| value > u64::from(len)))
            {
                self.error(
                    arg.span,
                    "T001",
                    format!("slice bound exceeds array length {length}"),
                );
                return None;
            }
            Some(constant.map(|value| value as u32))
        };
        match (bound(start)?, bound(end)?) {
            (Some(lo), Some(hi)) if lo > hi => {
                self.error(end.span, "T001", "slice end precedes its start");
                None
            }
            (Some(lo), Some(hi)) => Some(PlaceKey::Range(lo, hi)),
            _ => Some(PlaceKey::DynamicIndex),
        }
    }

    pub(super) fn copy_element(&mut self, view: &Value, span: Span) -> Option<Type> {
        let element = view.ty.slice_element()?;
        if !self.is_copyable(element) {
            self.error(span, "T001", "operation requires Copy slice elements");
            return None;
        }
        Some(element.clone())
    }

    // Reading a slice header for an operation never copies its permission.
    pub(super) fn slice_operand(
        &mut self,
        env: &mut Env,
        expr: &Expr,
        write: bool,
        reachable: bool,
    ) -> Option<Value> {
        let view = match &expr.kind {
            ExprKind::TemporaryBorrow { mutable, place } => {
                let view = self.borrow(
                    env,
                    place,
                    *mutable,
                    BorrowKind::Temporary(&format!("@slice:{}", expr.id)),
                    expr.span,
                    reachable,
                )?;
                self.inferred_types
                    .expression_types
                    .insert(expr.id, view.ty.clone());
                view
            }
            ExprKind::Copy(place) if !place.deref && place.projections.is_empty() => {
                let binding = self.binding(env, &place.name, place.span)?;
                if !self.access(env, &binding, &place.name, place.span, write, reachable) {
                    return None;
                }
                self.inferred_types
                    .expression_types
                    .insert(expr.id, binding.ty.clone());
                Value {
                    ty: binding.ty,
                    origins: binding.origins,
                    comptime: false,
                }
            }
            _ => self.expr(env, expr, reachable)?,
        };
        if !matches!(view.ty, Type::Slice { .. }) {
            self.error(expr.span, "T001", "expected a slice");
            return None;
        }
        if write && !view.ty.is_exclusive() {
            self.error(expr.span, "B002", "cannot write through a shared slice");
            return None;
        }
        Some(view)
    }

    // Preserve the first operand while evaluating later arguments, even on
    // error paths. A nested call must not consume the view or reborrow its root.
    pub(super) fn with_view_operand<R>(
        &mut self,
        env: &mut Env,
        expr: &Expr,
        origins: &BTreeSet<Origin>,
        check: impl FnOnce(&mut Self, &mut Env) -> R,
    ) -> R {
        let enclosing = env.operand_origins.clone();
        env.operand_origins
            .extend(origins.iter().cloned().map(|origin| (origin, expr.span)));
        let name = match &expr.kind {
            ExprKind::Copy(place) => Some(&place.name),
            ExprKind::ViewPlace(name) => Some(name),
            _ => None,
        };
        if let Some(name) = name {
            env.operand_origins.insert(
                Origin::Local {
                    loan: LoanId(expr.span),
                    binding: name.clone(),
                    path: Vec::new(),
                    mutable: false,
                },
                expr.span,
            );
        }
        let result = check(self, env);
        env.operand_origins = enclosing;
        result
    }

    pub(super) fn split_slice_source(
        &mut self,
        env: &mut Env,
        actuals: &[Actual],
        args: &[Expr],
        span: Span,
        reachable: bool,
    ) -> Option<Value> {
        let ([], [source, at]) = (actuals, args) else {
            self.error(
                span,
                "T001",
                "split_slice_at requires a slice and a position",
            );
            return None;
        };
        let view = self.slice_operand(env, source, false, reachable)?;
        if view.ty.is_exclusive() && matches!(source.kind, ExprKind::Copy(_)) {
            self.error(
                source.span,
                "B002",
                "split source must be moved for exclusive slices",
            );
            return None;
        }
        self.with_view_operand(env, source, &view.origins, |this, env| {
            this.view_operand(env, at, &plain("u32"), reachable)
        })?;
        Some(view)
    }
}
