use super::*;

impl FunctionCheck<'_> {
    pub(super) fn context_type(
        &self,
        callee: &Function,
        ty: &Type,
        types: &TypeArguments,
    ) -> Option<Type> {
        if type_argument_pairs(ty, ty)
            .into_iter()
            .any(|(name, _)| types.get(name).is_some_and(Option::is_none))
        {
            return None;
        }
        let ty = self.functions.resolve_type(callee.span.file, ty);
        let ty = substitute(&ty, types, &BTreeMap::new());
        Some(self.functions.resolve_type(self.function.span.file, &ty))
    }

    pub(super) fn call_type_hints(
        &self,
        env: &Env,
        callee: &Function,
        actuals: &[Actual],
        args: &[Expr],
        expected: Option<(&Type, Span)>,
    ) -> TypeArguments {
        let mut types: TypeArguments = callee
            .formals
            .iter()
            .filter_map(|formal| match formal {
                Formal::Type { name, .. } => Some((name.clone(), None)),
                Formal::Lifetime(_) => None,
            })
            .collect();
        if types.is_empty() {
            return types;
        }
        // An associated call can supply just the method's formals, or
        // supply Self first when it cannot be inferred from the signature.
        let implicit_self = callee.trait_method.is_some() && actuals.len() != callee.formals.len();
        for (formal, actual) in callee
            .formals
            .iter()
            .skip(usize::from(implicit_self))
            .zip(actuals)
        {
            if let (Formal::Type { name, .. }, Actual::Type(ty)) = (formal, actual) {
                types.insert(name.clone(), Some((self.resolve_type(ty), callee.span)));
            }
        }
        if actuals.is_empty() || implicit_self {
            for (param, arg) in callee.params.iter().zip(args) {
                let hint = match (&arg.kind, &param.ty) {
                    (
                        ExprKind::TemporaryBorrow { place, mutable },
                        Type::Slice { lifetime, .. },
                    ) => self.place_type(env, place).and_then(|ty| match ty {
                        Type::Array { element, .. } | Type::Slice { element, .. } => {
                            Some(Type::Slice {
                                lifetime: lifetime.clone(),
                                mutable: *mutable,
                                element,
                            })
                        }
                        _ => None,
                    }),
                    (ExprKind::TemporaryBorrow { place, mutable }, Type::Ref { lifetime, .. }) => {
                        self.place_type(env, place).and_then(|ty| {
                            Some(Type::Ref {
                                lifetime: lifetime.clone(),
                                mutable: *mutable,
                                target: reference_target(&ty)?,
                            })
                        })
                    }
                    _ => self.inference_hint(env, arg, None),
                };
                if let Some(hint) = hint {
                    infer_type_arguments(&mut types, &param.ty, &hint, arg.span);
                }
            }
            if let Some((expected, span)) = expected {
                infer_type_arguments(&mut types, &callee.result, expected, span);
            }
        }
        types
    }

    fn report_type_argument_conflict(
        &mut self,
        types: &TypeArguments,
        pattern: &Type,
        actual: &Type,
        span: Span,
    ) -> bool {
        let mut conflict = false;
        for (name, actual) in type_argument_pairs(pattern, actual) {
            if let Some(Some((expected, source))) = types.get(name) {
                if *expected != actual {
                    conflict = true;
                    let mut diagnostic = Diagnostic::error(
                        span,
                        "T001",
                        format!("conflicting types for generic parameter `{name}`: expected {expected}, found {actual}"),
                    );
                    diagnostic.add_related(*source, "generic argument inferred here");
                    self.diagnostics.push(diagnostic);
                }
            }
        }
        conflict
    }

    pub(super) fn start_task(
        &mut self,
        env: &mut Env,
        allocator: &Expr,
        task: &Expr,
        failure: &Expr,
        span: Span,
        reachable: bool,
        expected: Option<&Type>,
    ) -> Option<Value> {
        let file = self.function.span.file;
        if self.functions.find(file, "start_task").is_some() {
            self.error(
                failure.span,
                "T005",
                "`return` is only allowed in the allocation failure arm of built-in `start_task`",
            );
            return None;
        }
        if !matches!(&task.kind, ExprKind::Call { name, .. }
            if self.functions.find(file, name).is_some_and(|id|
                self.functions.definitions[id].kind.is_task()))
        {
            self.error(
                task.span,
                "T005",
                "expected a direct async or coroutine call",
            );
            return None;
        }
        self.check_task_capability(env, allocator, TASK_ALLOCATOR, reachable);
        self.check_task_effects(&["allocate", "release"], span);
        let value = self.call(env, task, reachable, expected, true)?;
        let mut failure_env = env.clone();
        self.check_return(&mut failure_env, failure, failure.span, reachable, true);
        if reachable && env.owned_operands != 0 {
            self.error(
                failure.span,
                "O003",
                "an owned argument would be lost on allocation failure",
            );
        }
        Some(value)
    }

    pub(super) fn call(
        &mut self,
        env: &mut Env,
        expr: &Expr,
        reachable: bool,
        expected: Option<&Type>,
        start_task: bool,
    ) -> Option<Value> {
        let span = expr.span;
        let file = self.function.span.file;
        let (name, actuals, args, token_offset, associated) = match &expr.kind {
            ExprKind::Call {
                name,
                actuals,
                args,
                token_offset,
            } => (name, actuals, args, token_offset, None),
            ExprKind::AssociatedCall {
                name,
                member,
                actuals,
                args,
                token_offset,
            } => {
                let (_, signature) = self.functions.trait_method(file, name, member)?;
                (member, actuals, args, token_offset, Some(signature))
            }
            _ => unreachable!("expected a call expression"),
        };
        let conversion = associated
            .is_none()
            .then(|| self.functions.scalar_bits(file, name))
            .flatten();
        let operation = associated
            .is_none()
            .then(|| self.functions.intrinsic(file, name))
            .flatten();
        let callee = associated.or_else(|| {
            if conversion.is_some() || operation.is_some() {
                return None;
            }
            self.functions
                .find(file, name)
                .map(|id| self.functions.definitions[id])
        });
        if callee.is_none() && actuals.is_empty() {
            match name.as_str() {
                "start_task" => {
                    if let [_, _, failure] = args.as_slice() {
                        self.error(
                            failure.span,
                            "T005",
                            "write `return` before the allocation failure value",
                        );
                    } else {
                        self.error(
                            span,
                            "T005",
                            "expected start_task(allocator, task_call, return failure)",
                        );
                    }
                    return None;
                }
                "poll" | "resume" => {
                    let Some(task) = args.first() else {
                        self.error(span, "T005", format!("`{name}` requires a task operand"));
                        return None;
                    };
                    let Type::Task {
                        kind,
                        output,
                        effects,
                    } = self.task_operand(env, task, reachable, true)?.ty
                    else {
                        self.error(task.span, "T005", "expected a task");
                        return None;
                    };
                    if (name == "poll") != (kind == FunctionKind::Async) {
                        self.error(
                            task.span,
                            "T005",
                            "use `poll` for a future and `resume` for a coroutine",
                        );
                        return None;
                    }
                    let kind = match kind {
                        FunctionKind::Coroutine(item, input) => {
                            match (&args[1..], input.as_str()) {
                                ([], "unit") => {}
                                ([value], _) => {
                                    let expected = plain(&input);
                                    let value_info =
                                        self.expr_expected(env, value, reachable, Some(&expected))?;
                                    self.require(&value_info, &expected, value.span);
                                }
                                _ => self.error(
                                    span,
                                    "T005",
                                    "`resume` requires one value of the coroutine's resume type",
                                ),
                            }
                            TaskStepKind::Coroutine(item)
                        }
                        _ => {
                            if args.len() != 1 {
                                self.error(span, "T005", "`poll` requires one task operand");
                            }
                            TaskStepKind::Poll
                        }
                    };
                    self.check_task_effects(&effects, span);
                    self.inferred_types.task_operations.insert(*token_offset);
                    return Some(Value::new(Type::TaskStep { kind, output }));
                }
                "cancel" => {
                    let [task] = args.as_slice() else {
                        self.error(span, "T005", "`cancel` requires one task binding");
                        return None;
                    };
                    if !matches!(&task.kind, ExprKind::Copy(place) if !place.deref)
                        || !matches!(
                            self.task_operand(env, task, reachable, true)?.ty,
                            Type::Task { .. }
                        )
                    {
                        self.error(task.span, "T005", "`cancel` requires a task binding");
                        return None;
                    }
                    self.inferred_types.task_operations.insert(*token_offset);
                    return Some(Value::new(plain("unit")));
                }
                "is_complete" => {
                    let [task] = args.as_slice() else {
                        self.error(span, "T005", "`is_complete` requires one task binding");
                        return None;
                    };
                    if !matches!(&task.kind, ExprKind::Copy(place) if !place.deref)
                        || !matches!(
                            self.task_operand(env, task, reachable, false)?.ty,
                            Type::Task { .. }
                        )
                    {
                        self.error(task.span, "T005", "`is_complete` requires a task binding");
                        return None;
                    }
                    self.inferred_types.task_operations.insert(*token_offset);
                    return Some(Value::new(plain("bool")));
                }
                _ => {}
            }
        }
        let mut types = callee.map_or_else(TypeArguments::new, |callee| {
            self.call_type_hints(env, callee, actuals, args, expected.map(|ty| (ty, span)))
        });
        // Earlier argument values remain in use while later arguments evaluate.
        let enclosing_origins = env.operand_origins.clone();
        let enclosing_owned = env.owned_operands;
        let mut values = Vec::with_capacity(args.len());
        let mut temporary_lifetimes = BTreeMap::new();
        for (index, arg) in args.iter().enumerate() {
            let expected = if let (Some(conversion), [Actual::Type(Type::Plain(ty))]) =
                (conversion.as_ref(), actuals.as_slice())
            {
                Some(plain(conversion.types(ty).0))
            } else if let Some(operation) = &operation {
                Some(plain(operation.operand))
            } else {
                callee.and_then(|callee| {
                    let param = callee.params.get(index)?;
                    self.context_type(callee, &param.ty, &types)
                })
            };
            let value = if let ExprKind::TemporaryBorrow { mutable, place } = &arg.kind {
                match callee.and_then(|callee| callee.params.get(index)) {
                    Some(Param {
                        ty: Type::Ref { lifetime, .. } | Type::Slice { lifetime, .. },
                        ..
                    }) if actuals.is_empty() || lifetime.starts_with("@param:") => {
                        let temporary = temporary_lifetimes
                            .entry(lifetime.as_str())
                            .or_insert_with(|| format!("@{token_offset}:{lifetime}"));
                        let value = self.borrow(
                            env,
                            place,
                            *mutable,
                            BorrowKind::Temporary(temporary),
                            arg.span,
                            reachable,
                        );
                        if let Some(value) = &value {
                            self.inferred_types
                                .expression_types
                                .insert(arg.id, value.ty.clone());
                        }
                        value
                    }
                    _ => self.expr_expected(env, arg, reachable, expected.as_ref()),
                }
            } else {
                self.expr_expected(env, arg, reachable, expected.as_ref())
            };
            if let Some(value) = &value {
                env.owned_operands += usize::from(self.owns_resources(&value.ty));
                env.operand_origins.extend(
                    value
                        .origins
                        .iter()
                        .cloned()
                        .map(|origin| (origin, arg.span)),
                );
            }
            values.push(value);
        }
        env.operand_origins = enclosing_origins;
        env.owned_operands = enclosing_owned;
        if let Some(conversion) = conversion {
            let ([Actual::Type(Type::Plain(ty))], [arg]) = (actuals.as_slice(), args.as_slice())
            else {
                self.error(span, "T001", "incorrect scalar conversion arguments");
                return None;
            };
            if !self.satisfies_bound("Scalar", &plain(ty)) {
                self.error(span, "T001", "scalar conversion requires a Scalar value");
                return None;
            }
            let (input, output) = conversion.types(ty);
            return self
                .require(values[0].as_ref()?, &plain(input), arg.span)
                .then(|| Value::new(plain(output)));
        }
        if let Some(operation) = operation {
            if !actuals.is_empty() || args.len() != 2 {
                self.error(span, "T001", "incorrect intrinsic arguments");
            }
            for (arg, value) in args.iter().zip(&values) {
                if let Some(value) = value {
                    self.require(value, &plain(operation.operand), arg.span);
                }
            }
            return Some(Value {
                comptime: operation.comptime_u32()
                    && values
                        .iter()
                        .all(|value| value.as_ref().is_some_and(|info| info.comptime)),
                ..Value::new(plain(operation.result()))
            });
        }
        let Some(callee) = callee else {
            self.error(span, "N001", format!("unknown function `{name}`"));
            return None;
        };
        if callee.abi == Abi::Builtin && callee.name == "syscall6" && self.functions.target.wasm() {
            self.error(
                span,
                "P001",
                "Linux system-call operations are unavailable for this target",
            );
        }
        if callee.kind.is_task() && !start_task {
            self.error(
                span,
                "T005",
                "construct a task with start_task(allocator, task_call, failure)",
            );
            return None;
        }
        if callee.body.is_none() && callee.trait_method.is_none() && !self.in_unsafe {
            let mut diagnostic = Diagnostic::error(
                span,
                "C003",
                format!("call to foreign function `{name}` requires an `unsafe` expression"),
            );
            diagnostic.add_related(callee.span, "foreign function declared here");
            self.diagnostics.push(diagnostic);
        }
        let missing_effects: Vec<_> = callee
            .effects
            .iter()
            .filter(|effect| !self.function.effects.contains(effect))
            .collect();
        if !callee.kind.is_task() && !missing_effects.is_empty() {
            self.error(
                span,
                "E001",
                format!(
                    "call to `{name}` requires effects({}) beyond the caller's declared effects",
                    missing_effects
                        .iter()
                        .map(|effect| effect.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
        let trait_dispatch = callee.trait_method.is_some() && actuals.len() != callee.formals.len();
        let explicit_formal_count = callee.formals.len() - usize::from(trait_dispatch);
        if args.len() != callee.params.len()
            || (!actuals.is_empty() && actuals.len() != explicit_formal_count)
        {
            self.error(
                span,
                "T001",
                format!("incorrect number of arguments for `{name}`"),
            );
            return None;
        }
        // A named reference cannot supply the lifetime of a temporary argument.
        let mut lifetimes: BTreeMap<_, _> = temporary_lifetimes
            .iter()
            .map(|(&formal, lifetime)| (formal, lifetime.as_str()))
            .collect();
        let inferring = (actuals.is_empty() || trait_dispatch) && !callee.formals.is_empty();
        if trait_dispatch {
            for (formal, actual) in callee.formals.iter().skip(1).zip(actuals) {
                if let (Formal::Lifetime(name), Actual::Lifetime(lifetime)) = (formal, actual) {
                    lifetimes.insert(name, lifetime);
                }
            }
        }
        if inferring {
            if values.iter().any(Option::is_none) {
                return None;
            }
            for ((param, arg), value) in callee.params.iter().zip(args).zip(values.iter().flatten())
            {
                if let (Some(formal), Some(actual)) = (param.ty.lifetime(), value.ty.lifetime()) {
                    lifetimes.entry(formal).or_insert(actual);
                }
                infer_type_arguments(&mut types, &param.ty, &value.ty, arg.span);
            }
            lifetimes.retain(|name, _| {
                callee.formals.iter().any(
                    |formal| matches!(formal, Formal::Lifetime(formal_name) if formal_name == name),
                )
            });
            for formal in &callee.formals {
                let (name, inferred) = match formal {
                    Formal::Type { name, .. } => (name.as_str(), types[name].is_some()),
                    Formal::Lifetime(name) => (
                        name.as_str(),
                        lifetimes.get(name.as_str()).is_some_and(|lifetime| {
                            temporary_lifetimes.contains_key(name.as_str())
                                || self.visible_lifetime(env, lifetime)
                        }),
                    ),
                };
                if !inferred {
                    self.error(span, "T001", format!("cannot infer generic argument for `{name}`; supply the generic arguments explicitly"));
                    return None;
                }
            }
        }
        // An elided borrow lifetime is always supplied by the argument,
        // including when the caller writes explicit type arguments.
        for (param, value) in callee.params.iter().zip(&values) {
            if let Some(formal) = param
                .ty
                .lifetime()
                .filter(|name| name.starts_with("@param:"))
            {
                if let Some(actual) = value.as_ref().and_then(|v| v.ty.lifetime()) {
                    lifetimes.insert(formal, actual);
                }
            }
        }
        let explicit_formals = callee.formals.iter().skip(usize::from(trait_dispatch));
        for (formal, actual) in explicit_formals.zip(actuals) {
            match (formal, actual) {
                (Formal::Type { .. }, Actual::Type(_)) => {}
                (Formal::Lifetime(name), Actual::Lifetime(lifetime)) => {
                    if !self.visible_lifetime(env, lifetime) {
                        self.error(span, "B001", format!("unknown lifetime `'{lifetime}`"));
                        return None;
                    }
                    lifetimes.insert(name.as_str(), lifetime.as_str());
                }
                _ => {
                    self.error(span, "T001", "generic argument does not satisfy its formal");
                    return None;
                }
            }
        }
        for formal in &callee.formals {
            let Formal::Type { name, bounds } = formal else {
                continue;
            };
            let Some((actual, source)) = types.get(name).and_then(Option::as_ref) else {
                self.error(
                    span,
                    "T001",
                    format!("cannot infer generic argument for `{name}`"),
                );
                return None;
            };
            let actual = self.resolve_type(actual);
            let source = if inferring { *source } else { span };
            if !self.check_type_argument(env, &actual, bounds, source) {
                return None;
            }
            for bound in bounds {
                if let Err(reason) = self.bounds().check(callee.span.file, bound, &actual) {
                    self.error(
                        source,
                        "T001",
                        format!("generic argument `{name}` requires {bound}: {reason}"),
                    );
                    return None;
                }
            }
        }
        if callee
            .result
            .lifetime()
            .is_some_and(|name| temporary_lifetimes.contains_key(name))
        {
            self.error(
                span,
                "B001",
                "a call cannot return a temporary borrow; use a named region",
            );
            return None;
        }
        let mut valid = true;
        let mut origins = BTreeSet::new();
        for ((param, arg), value) in callee.params.iter().zip(args).zip(&values) {
            if let Some(info) = value {
                if param.comptime {
                    if !info.comptime {
                        self.error(
                            arg.span,
                            "T002",
                            "argument does not satisfy the comptime parameter contract",
                        );
                        valid = false;
                    } else if reachable {
                        // Unknown parameters can still be resolved at specialization.
                        if let Err(crate::project::ConstantError::DivisionByZero(span)) =
                            self.functions.evaluate_constant(
                                file,
                                &self.constants,
                                &self.inferred_types.expression_types,
                                arg,
                            )
                        {
                            self.error(
                                span,
                                "T002",
                                "integer division by zero in comptime argument",
                            );
                            valid = false;
                        }
                    }
                }
                let expected = self.functions.resolve_type(
                    self.function.span.file,
                    &substitute(
                        &self.functions.resolve_type(callee.span.file, &param.ty),
                        &types,
                        &lifetimes,
                    ),
                );
                if param
                    .ty
                    .lifetime()
                    .is_some_and(|name| temporary_lifetimes.contains_key(name))
                    && info.ty.lifetime() != expected.lifetime()
                    && info.ty.lifetime().is_some()
                {
                    self.error(arg.span, "B001", "arguments sharing a lifetime with a temporary borrow must also be temporary borrows");
                    valid = false;
                } else if inferring
                    && info.ty.lifetime() == expected.lifetime()
                    && self.report_type_argument_conflict(&types, &param.ty, &info.ty, arg.span)
                {
                    valid = false;
                } else {
                    valid &= self.require(info, &expected, arg.span);
                }
                if callee.origins.contains(&param.name) {
                    origins.extend(info.origins.iter().cloned());
                }
            } else {
                valid = false;
            }
        }
        if valid {
            let arguments: Vec<_> = callee
                .formals
                .iter()
                .filter_map(|formal| match formal {
                    Formal::Type { name, .. } => {
                        Some(self.resolve_type(&types[name].as_ref().unwrap().0))
                    }
                    _ => None,
                })
                .collect();
            if !arguments.is_empty() || callee.params.iter().any(|p| p.comptime) {
                for ty in &arguments {
                    self.functions.track_type_argument(ty);
                }
                self.inferred_types.generic_callees.insert(
                    *token_offset,
                    (
                        self.functions.module_key(callee.span.file),
                        callee.name.clone(),
                    ),
                );
                self.inferred_types.calls.insert(*token_offset, arguments);
            }
        }
        valid.then(|| {
            let output = self.functions.resolve_type(
                self.function.span.file,
                &substitute(
                    &self
                        .functions
                        .resolve_type(callee.span.file, &callee.result),
                    &types,
                    &lifetimes,
                ),
            );
            if callee.kind.is_task() {
                Value::new(task_type(callee, output))
            } else {
                Value {
                    origins,
                    ..Value::new(output)
                }
            }
        })
    }
}
