use super::*;

impl FunctionCheck<'_> {
    pub(super) fn byte_view_call(
        &mut self,
        env: &mut Env,
        operation: ByteViewOp,
        actuals: &[Actual],
        args: &[Expr],
        span: Span,
        reachable: bool,
    ) -> Option<Value> {
        match operation {
            ByteViewOp::Create => {
                let ([Actual::Lifetime(lifetime)], [arg]) = (actuals, args) else {
                    self.error(
                        span,
                        "T001",
                        "`view_bytes_mut` requires a lifetime and one argument",
                    );
                    return None;
                };
                if !self.visible_lifetime(env, lifetime) {
                    self.error(span, "B001", format!("unknown lifetime `'{lifetime}`"));
                    return None;
                }
                if !self
                    .function
                    .effects
                    .iter()
                    .any(|effect| effect == "foreign")
                {
                    self.error(
                        span,
                        "E001",
                        "`view_bytes_mut` requires the `foreign` effect",
                    );
                }
                let value = self.view_operand(
                    env,
                    arg,
                    &Type::Ref {
                        lifetime: lifetime.clone(),
                        mutable: true,
                        target: TypeName {
                            nominal: None,
                            name: "ByteBuffer".into(),
                            args: Vec::new(),
                        },
                    },
                    reachable,
                )?;
                Some(Value {
                    origins: value.origins,
                    ..Value::new(Type::Slice {
                        mutable: true,
                        element: Box::new(plain("u8")),
                        lifetime: lifetime.clone(),
                    })
                })
            }
            ByteViewOp::Split => {
                self.error(span, "T004", "`split_bytes_mut` requires a match");
                None
            }
            _ => {
                let (operands, result): (&[_], _) = match operation {
                    ByteViewOp::Len => (&[], plain("u32")),
                    ByteViewOp::Load => {
                        let (id, decl) = self.functions.byte_load();
                        (
                            &["u32"],
                            Type::Enum {
                                id,
                                name: decl.name.clone(),
                            },
                        )
                    }
                    ByteViewOp::Store => (&["u32", "u8"], plain("bool")),
                    _ => unreachable!(),
                };
                let Some((place, args)) = args.split_first() else {
                    self.error(span, "T001", "expected a named byte view");
                    return None;
                };
                let ExprKind::ViewPlace(name) = &place.kind else {
                    self.error(place.span, "T001", "expected a named byte view");
                    return None;
                };
                if !actuals.is_empty() || args.len() != operands.len() {
                    self.error(span, "T001", "incorrect byte view operation arguments");
                    return None;
                }
                let binding = self.binding(env, name, place.span)?;
                let mutable = Self::byte_slice_mutability(&self.resolve_type(&binding.ty));
                let supported = match operation {
                    ByteViewOp::Len | ByteViewOp::Load => mutable.is_some(),
                    ByteViewOp::Store => mutable == Some(true),
                    _ => false,
                };
                if !supported {
                    self.error(
                        place.span,
                        "T001",
                        if matches!(operation, ByteViewOp::Store) {
                            "store_byte requires an exclusive byte slice"
                        } else {
                            "expected a byte slice"
                        },
                    );
                    return None;
                }
                if !self.access(
                    env,
                    &binding,
                    name,
                    place.span,
                    matches!(operation, ByteViewOp::Store),
                    reachable,
                ) {
                    return None;
                }
                let valid = self.with_view_operand(env, place, &binding.origins, |this, env| {
                    let mut valid = true;
                    for (arg, operand) in args.iter().zip(operands) {
                        valid &= this
                            .view_operand(env, arg, &plain(operand), reachable)
                            .is_some();
                    }
                    valid
                });
                valid.then(|| Value::new(result))
            }
        }
    }

    pub(super) fn split_source(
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
                "`split_bytes_mut` requires a moved view and a position",
            );
            return None;
        };
        if !matches!(source.kind, ExprKind::Move(_)) {
            self.error(
                source.span,
                "T001",
                "split source must be a moved byte view",
            );
            return None;
        }
        let value = self.expr(env, source, reachable)?;
        if Self::byte_slice_mutability(&self.resolve_type(&value.ty)) != Some(true) {
            self.error(
                source.span,
                "T001",
                "split source must be a moved exclusive byte slice",
            );
            return None;
        }
        self.with_view_operand(env, source, &value.origins, |this, env| {
            this.view_operand(env, at, &plain("u32"), reachable)
        })?;
        Some(value)
    }

    fn byte_slice_mutability(ty: &Type) -> Option<bool> {
        match ty {
            Type::Slice {
                mutable, element, ..
            } if matches!(element.as_ref(), Type::Plain(name) if name == "u8") => Some(*mutable),
            _ => None,
        }
    }

    pub(super) fn view_operand(
        &mut self,
        env: &mut Env,
        arg: &Expr,
        ty: &Type,
        reachable: bool,
    ) -> Option<Value> {
        let value = self.expr_expected(env, arg, reachable, Some(ty))?;
        self.require(&value, ty, arg.span).then_some(value)
    }
}
