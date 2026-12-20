use super::*;

impl FunctionCheck<'_> {
    pub(super) fn expr(&mut self, env: &mut Env, expr: &Expr, reachable: bool) -> Option<Value> {
        self.expr_expected(env, expr, reachable, None)
    }

    pub(super) fn expr_expected(
        &mut self,
        env: &mut Env,
        expr: &Expr,
        reachable: bool,
        expected: Option<&Type>,
    ) -> Option<Value> {
        let value = self.expr_expected_inner(env, expr, reachable, expected);
        if let Some(value) = &value {
            self.inferred_types
                .expression_types
                .insert(expr.id, value.ty.clone());
            if matches!(expr.kind, ExprKind::Binary { .. })
                && matches!(&value.ty, Type::Plain(name) if crate::lexer::INTEGER_TYPES.contains(&name.as_str()))
            {
                if let Err(crate::project::ConstantError::Overflow(span)) =
                    self.functions.evaluate_constant(
                        expr.span.file,
                        &self.constants,
                        &self.inferred_types.expression_types,
                        expr,
                    )
                {
                    self.error(
                        span,
                        "T001",
                        "integer arithmetic overflows its type at compile time",
                    );
                }
            }
        }
        value
    }

    fn expr_expected_inner(
        &mut self,
        env: &mut Env,
        expr: &Expr,
        reachable: bool,
        expected: Option<&Type>,
    ) -> Option<Value> {
        let span = expr.span;
        match &expr.kind {
            ExprKind::TaskFailure(_) => {
                self.error(span, "T005", "`return` is only allowed in the allocation failure arm of built-in `start_task`");
                None
            }
            ExprKind::Yield(value) => {
                let FunctionKind::Coroutine(item, input) = &self.function.kind else {
                    self.error(
                        span,
                        "T005",
                        "a yield expression requires a coroutine function",
                    );
                    return None;
                };
                let item = plain(item);
                let input = plain(input);
                let yielded = self.expr_expected(env, value, reachable, Some(&item))?;
                self.require(&yielded, &item, value.span);
                self.check_suspension(env, span, reachable);
                Some(Value::new(input))
            }
            ExprKind::Await(task) => {
                if self.function.kind != FunctionKind::Async {
                    self.error(span, "T005", "`.await` requires an async function");
                    return None;
                }
                if let ExprKind::Call {
                    name,
                    actuals,
                    args,
                    token_offset,
                } = &task.kind
                {
                    if matches!(name.as_str(), "join" | "race")
                        && actuals.is_empty()
                        && self.functions.find(self.function.span.file, name).is_none()
                    {
                        let [left, right] = args.as_slice() else {
                            self.error(task.span, "T005", format!("`{name}` requires two futures"));
                            return None;
                        };
                        if matches!((&left.kind, &right.kind),
                            (ExprKind::Copy(left), ExprKind::Copy(right)) if left.name == right.name)
                        {
                            self.error(
                                task.span,
                                "T005",
                                "cannot advance the same future twice in a combination",
                            );
                            return None;
                        }
                        let mut result = plain("unit");
                        for (index, operand) in args.iter().enumerate() {
                            let Type::Task {
                                kind: FunctionKind::Async,
                                output,
                                effects,
                            } = self.task_operand(env, operand, reachable, false)?.ty
                            else {
                                self.error(operand.span, "T005", "expected a future");
                                return None;
                            };
                            self.check_task_effects(&effects, operand.span);
                            if index == 0 && name == "race" {
                                result = *output;
                            } else {
                                self.require(&Value::new(*output), &result, operand.span);
                            }
                        }
                        for operand in args {
                            self.await_fresh_task(env, operand, reachable);
                        }
                        self.check_suspension(env, span, reachable);
                        self.inferred_types.task_operations.insert(*token_offset);
                        return Some(Value::new(result));
                    }
                    if name == "timeout"
                        && actuals.is_empty()
                        && self.functions.find(self.function.span.file, name).is_none()
                    {
                        let [clock, operand, duration] = args.as_slice() else {
                            self.error(
                                task.span,
                                "T005",
                                "`timeout` requires a clock, a future, and a millisecond duration",
                            );
                            return None;
                        };
                        self.check_task_capability(env, clock, TASK_CLOCK, reachable);
                        let Type::Task {
                            kind: FunctionKind::Async,
                            output,
                            effects,
                        } = self.task_operand(env, operand, reachable, false)?.ty
                        else {
                            self.error(operand.span, "T005", "expected a future");
                            return None;
                        };
                        let ty = plain("u64");
                        let value = self.expr_expected(env, duration, reachable, Some(&ty))?;
                        self.require(&value, &ty, duration.span);
                        self.check_task_effects(&effects, operand.span);
                        self.check_task_effects(&["nondeterministic"], span);
                        self.await_fresh_task(env, operand, reachable);
                        self.check_suspension(env, span, reachable);
                        self.inferred_types.task_operations.insert(*token_offset);
                        return Some(Value::new(Type::TaskStep {
                            kind: TaskStepKind::Timeout,
                            output,
                        }));
                    }
                    if name == "sleep_ms"
                        && actuals.is_empty()
                        && self.functions.find(self.function.span.file, name).is_none()
                    {
                        let [clock, duration] = args.as_slice() else {
                            self.error(
                                task.span,
                                "T005",
                                "`sleep_ms` requires a clock and a millisecond duration",
                            );
                            return None;
                        };
                        self.check_task_capability(env, clock, TASK_CLOCK, reachable);
                        let ty = plain("u64");
                        let value = self.expr_expected(env, duration, reachable, Some(&ty))?;
                        self.require(&value, &ty, duration.span);
                        self.check_task_effects(&["nondeterministic"], span);
                        self.check_suspension(env, span, reachable);
                        self.inferred_types.task_operations.insert(*token_offset);
                        return Some(Value::new(plain("unit")));
                    }
                }
                let result = match &task.kind {
                    ExprKind::Call { .. } => self.expr_expected(env, task, reachable, expected)?,
                    _ => self.task_operand(env, task, reachable, false)?,
                };
                let Type::Task {
                    kind: FunctionKind::Async,
                    output,
                    effects,
                } = result.ty
                else {
                    self.error(task.span, "T005", "`.await` requires a future");
                    return None;
                };
                self.check_task_effects(&effects, span);
                self.await_fresh_task(env, task, reachable);
                self.check_suspension(env, span, reachable);
                Some(Value::new(*output))
            }
            ExprKind::Unsafe(value) => {
                let enclosing = std::mem::replace(&mut self.in_unsafe, true);
                let result = self.expr_expected(env, value, reachable, expected);
                self.in_unsafe = enclosing;
                result
            }
            ExprKind::Not(value) => {
                let ty = plain("bool");
                let info = self.expr_expected(env, value, reachable, Some(&ty))?;
                self.require(&info, &ty, value.span).then(|| Value {
                    comptime: info.comptime,
                    ..Value::new(ty)
                })
            }
            ExprKind::Negate(value) => {
                let info = self.expr_expected(env, value, reachable, expected)?;
                if !self.numeric_type(&info.ty) && self.aggregate_element_type(&info.ty).is_none() {
                    self.error(
                        value.span,
                        "T001",
                        "unary `-` requires a numeric scalar or a homogeneous numeric struct",
                    );
                    return None;
                }
                Some(info)
            }
            ExprKind::Binary { op, left, right } => {
                let (left_hint, right_hint) = self.arithmetic_operands(env, left, right, expected);
                if matches!(op, BinaryOp::MatrixMultiply) {
                    let pair = left_hint.as_ref().zip(right_hint.as_ref());
                    let layout = pair.and_then(|(a, b)| self.functions.matrix_product(a, b));
                    let (Some((lhs, rhs)), Some(layout)) = (pair, layout) else {
                        self.error(span, "T001", "`@` requires two matrices of the same square type or a square matrix and a matching coordinate vector");
                        return None;
                    };
                    let component = self.aggregate_element_type(lhs);
                    if component.is_none() || self.aggregate_element_type(rhs) != component {
                        self.error(
                            span,
                            "T001",
                            "`@` requires matching numeric component types",
                        );
                        return None;
                    }
                    let a = self.expr_expected(env, left, reachable, Some(lhs))?;
                    let b = self.expr_expected(env, right, reachable, Some(rhs))?;
                    return (self.require(&a, lhs, left.span) & self.require(&b, rhs, right.span))
                        .then(|| Value::new(layout.result.clone()));
                }
                let hint = Self::arithmetic_hint(left_hint.as_ref(), right_hint.as_ref());
                let result = hint
                    .or_else(|| expected.filter(|ty| !op.is_comparison() && self.numeric_type(ty)))
                    .cloned()
                    .unwrap_or_else(|| plain("u32"));
                let (left_ty, right_ty) = if let Type::Struct { .. } = &result {
                    let Some(component) = self.aggregate_element_type(&result) else {
                        self.error(span, "T001", "vector and matrix operators require a nonempty struct with fields of one numeric scalar type");
                        return None;
                    };
                    let lhs = matches!(left_hint, Some(Type::Struct { .. }));
                    let rhs = matches!(right_hint, Some(Type::Struct { .. }));
                    if op.is_comparison() && !(op.is_equality() && lhs && rhs) {
                        self.error(
                            span,
                            "T001",
                            "vectors and matrices support only `==` and `!=` between values of the same type",
                        );
                        return None;
                    }
                    if lhs && rhs && left_hint != right_hint {
                        self.error(
                            span,
                            "T001",
                            "vector and matrix operands must have the same type",
                        );
                        return None;
                    }
                    (
                        if lhs {
                            result.clone()
                        } else {
                            component.clone()
                        },
                        if rhs { result.clone() } else { component },
                    )
                } else {
                    let bool_equality = op.is_equality() && result == plain("bool");
                    if !bool_equality && !self.numeric_type(&result) {
                        self.error(
                            span,
                            "T001",
                            "operator requires compatible numeric scalar operands",
                        );
                        return None;
                    }
                    (result.clone(), result.clone())
                };
                let a = self.expr_expected(env, left, reachable, Some(&left_ty))?;
                let b = self.expr_expected(env, right, reachable, Some(&right_ty))?;
                let valid =
                    self.require(&a, &left_ty, left.span) & self.require(&b, &right_ty, right.span);
                valid.then(|| Value {
                    comptime: a.comptime && b.comptime,
                    ..Value::new(if op.is_comparison() {
                        plain("bool")
                    } else {
                        result
                    })
                })
            }
            ExprKind::IsVariant {
                value,
                variant,
                variant_span,
            } => {
                // A tag test on a binding does not transfer its payload.
                let binding = match &value.kind {
                    ExprKind::Copy(place) if !place.deref => env
                        .bindings
                        .get(&place.name)
                        .filter(|binding| matches!(binding.ty, Type::Enum { .. }))
                        .map(|binding| (place, binding.clone())),
                    _ => None,
                };
                let ty = if let Some((place, binding)) = binding {
                    if !self.access(env, &binding, &place.name, place.span, false, reachable) {
                        return None;
                    }
                    binding.ty
                } else {
                    let info = self.expr(env, value, reachable)?;
                    if self.owns_resources(&info.ty) {
                        self.error(
                            value.span,
                            "O003",
                            "a tag test cannot discard an owned value",
                        );
                        return None;
                    }
                    info.ty
                };
                let exists = match &ty {
                    Type::Enum { id, .. } => self.functions.enums[*id]
                        .variants
                        .iter()
                        .any(|item| item.name == *variant),
                    Type::TaskStep { kind, .. } => kind.variants().contains(&variant.as_str()),
                    _ => {
                        self.error(value.span, "T004", "`is` requires an enum value");
                        return None;
                    }
                };
                if !exists {
                    self.error(
                        *variant_span,
                        "T004",
                        format!("unknown variant `{variant}` for {ty}"),
                    );
                    return None;
                }
                Some(Value::new(plain("bool")))
            }
            ExprKind::Conditional {
                logical,
                condition,
                yes,
                no,
            } => {
                let bool_type = plain("bool");
                let condition_info =
                    self.expr_expected(env, condition, reachable, Some(&bool_type));
                if let Some(info) = &condition_info {
                    self.require(info, &bool_type, condition.span);
                }
                let mut yes_env = env.clone();
                let branch_type;
                let expected = match (*logical, expected) {
                    (true, _) => Some(&bool_type),
                    (false, Some(ty)) => Some(ty),
                    (false, None) => {
                        branch_type = self.type_hint(env, yes).or_else(|| self.type_hint(env, no));
                        branch_type.as_ref()
                    }
                };
                let selected = self.constant_condition(condition);
                let yes_info = self.expr_expected(
                    &mut yes_env,
                    yes,
                    reachable && selected != Some(false),
                    expected,
                );
                let no_info =
                    self.expr_expected(env, no, reachable && selected != Some(true), expected);
                match selected {
                    Some(true) => *env = yes_env,
                    Some(false) => {}
                    None => {
                        let mut joined = Some(yes_env);
                        self.merge(&mut joined, Some(std::mem::take(env)), span, reachable);
                        *env = joined.unwrap();
                    }
                }

                let (yes_info, no_info) = (yes_info?, no_info?);
                let comptime = condition_info.is_some_and(|info| info.comptime)
                    && yes_info.comptime
                    && no_info.comptime;
                if *logical {
                    let ty = plain("bool");
                    let yes_valid = self.require(&yes_info, &ty, yes.span);
                    let no_valid = self.require(&no_info, &ty, no.span);
                    return (yes_valid && no_valid).then(|| Value {
                        comptime,
                        ..Value::new(ty)
                    });
                }
                if !(matches!(&yes_info.ty, Type::Plain(name) if scalar(name) || self.type_parameter_bounds(name).is_some_and(implies_copy))
                    || matches!(
                        yes_info.ty,
                        Type::Enum { .. } | Type::Struct { .. } | Type::Array { .. }
                    ) && self.is_copyable(&yes_info.ty))
                {
                    self.error(
                        yes.span,
                        "T001",
                        "if expression branches require scalars or copyable value types",
                    );
                    return None;
                }
                self.require(&no_info, &yes_info.ty, no.span)
                    .then(|| Value {
                        comptime,
                        ..Value::new(yes_info.ty)
                    })
            }
            ExprKind::ThreadEntry(name) => {
                let Some(index) = self.functions.find(self.function.span.file, name) else {
                    self.error(span, "N001", format!("unknown function `{name}`"));
                    return None;
                };
                let function = self.functions.definitions[index];
                if let [param] = function.params.as_slice() {
                    for ty in [&param.ty, &function.result] {
                        if let Err(reason) =
                            Capability::Send.check_type(self.functions, function, ty)
                        {
                            let mut diagnostic = Diagnostic::error(
                                span,
                                "T001",
                                format!("thread entry requires Send: {reason}"),
                            );
                            diagnostic.add_related(param.span, "worker parameter declared here");
                            self.diagnostics.push(diagnostic);
                            return None;
                        }
                    }
                }
                let Some(ty) = worker_entry(function) else {
                    self.error(span, "T001", "invalid thread entry signature or effects");
                    return None;
                };
                Some(Value::new(ty))
            }
            ExprKind::Unit => Some(Value::new(plain("unit"))),
            ExprKind::StringLiteral(_) => Some(Value::new(plain("Str"))),
            ExprKind::Bool(_) => Some(Value {
                comptime: true,
                ..Value::new(plain("bool"))
            }),
            ExprKind::Integer {
                digits,
                ty,
                token_offset,
            } => {
                let inferred = match expected {
                    Some(ty @ Type::Plain(name)) if self.numeric_type(ty) => name,
                    _ => "u32",
                };
                let name = ty.as_deref().unwrap_or(inferred);
                let max = self.functions.integer_max(name);
                if !integer_value(digits).is_ok_and(|number| number <= max) {
                    self.error(
                        span,
                        "T001",
                        format!("integer literal out of range for `{name}`"),
                    );
                    return None;
                }
                if ty.is_none() {
                    self.inferred_types
                        .integers
                        .insert(*token_offset, name.into());
                }
                Some(Value {
                    comptime: true,
                    ..Value::new(plain(name))
                })
            }
            ExprKind::Float { number, ty } => {
                if finite_float_bits(number, ty).is_none() {
                    self.error(
                        span,
                        "T001",
                        format!("float literal out of range for `{ty}`"),
                    );
                    return None;
                }
                Some(Value {
                    comptime: true,
                    ..Value::new(plain(ty))
                })
            }
            ExprKind::Field { base, name } => {
                let base = self.expr(env, base, reachable)?;
                if let Type::Struct { id, args, .. } = &base.ty {
                    let decl = self.functions.structs[*id];
                    if let Some(sibling) = decl.fields.iter().find(|field| {
                        field.name != *name
                            && self.owns_resources(&self.instantiated_field_type(*id, args, field))
                    }) {
                        self.error(
                            span,
                            "O003",
                            format!(
                                "taking this field would discard owned field `{}` of a temporary",
                                sibling.name
                            ),
                        );
                        return None;
                    }
                }
                match self.projected_type(&base.ty, &Projection::Field(name.clone())) {
                    Ok(ty) => Some(Value::new(ty)),
                    Err(message) => {
                        self.error(span, "T001", message);
                        None
                    }
                }
            }
            ExprKind::Index { base, index } => {
                let base_value = self.expr(env, base, reachable)?;
                self.with_view_operand(env, base, &base_value.origins, |this, env| {
                    this.view_operand(env, index, &plain("u32"), reachable)
                })?;
                let (element, length) = match self.resolve_type(&base_value.ty) {
                    Type::Array { element, length } => (*element, Some(length)),
                    Type::Slice { element, .. } => (*element, None),
                    other => {
                        self.error(
                            expr.span,
                            "T001",
                            format!("indexing requires an array or slice, found {other}"),
                        );
                        return None;
                    }
                };
                if !self.is_copyable(&element) {
                    self.error(span, "T001", "indexing a temporary requires Copy elements");
                    return None;
                }
                if let Some(length) = length {
                    let known = self.functions.compile_time_value_typed(
                        self.function.span.file,
                        &self.constants,
                        &self.inferred_types.expression_types,
                        index,
                    );
                    if known.is_none() {
                        self.inferred_types
                            .array_index_limits
                            .insert(index.id, length);
                    } else if known.is_some_and(|value| value >= u64::from(length)) {
                        self.error(
                            index.span,
                            "T001",
                            format!("array index is out of bounds for length {length}"),
                        );
                        return None;
                    }
                }
                Some(Value::new(element))
            }
            ExprKind::Struct {
                name,
                type_args,
                fields,
            } => {
                let Some(id) = self.functions.find_struct(self.function.span.file, name) else {
                    self.error(span, "N001", format!("unknown struct `{name}`"));
                    return None;
                };
                let decl = self.functions.structs[id];
                let expected_args =
                    expected.and_then(|expected| match self.resolve_type(expected) {
                        Type::Struct {
                            id: expected_id,
                            args,
                            ..
                        } if expected_id == id => Some(args),
                        _ => None,
                    });
                let mut actuals = if !type_args.is_empty() {
                    type_args.clone()
                } else {
                    expected_args.unwrap_or_default()
                };
                if actuals.is_empty() && !decl.formals.is_empty() {
                    actuals =
                        match self.struct_argument_hints(env, decl, fields, Some(&plain("u32"))) {
                            Ok(args) => args,
                            Err(name) => {
                                self.error(
                                    span,
                                    "T001",
                                    format!("cannot infer struct type parameter `{name}`"),
                                );
                                return None;
                            }
                        };
                }
                if actuals.len() != decl.formals.len() {
                    self.error(
                        span,
                        "T001",
                        format!("`{name}` expects {} type argument(s)", decl.formals.len()),
                    );
                    return None;
                }
                actuals = actuals
                    .iter()
                    .map(|actual| self.functions.resolve_type(self.function.span.file, actual))
                    .collect();
                let result_type = Type::Struct {
                    id,
                    name: name.clone(),
                    args: actuals.clone(),
                };
                if !self.check_type(env, &result_type, span) {
                    return None;
                }
                let expected_fields = &decl.fields;
                let mut seen = BTreeSet::new();
                let mut valid = fields.len() == expected_fields.len();
                if !valid {
                    self.error(
                        span,
                        "T001",
                        "struct construction must initialize every field exactly once",
                    );
                }
                let owned_before = env.owned_operands;
                for (field_name, value) in fields {
                    let Some(field) = expected_fields
                        .iter()
                        .find(|field| field.name == *field_name)
                    else {
                        self.error(
                            value.span,
                            "T001",
                            format!("unknown field `{field_name}` on `{name}`"),
                        );
                        valid = false;
                        continue;
                    };
                    if !seen.insert(field_name) {
                        self.error(
                            value.span,
                            "T001",
                            format!("field `{field_name}` is initialized more than once"),
                        );
                        valid = false;
                    }
                    let field_type = self.functions.field_type(id, &actuals, field);
                    if let Some(info) = self.expr_expected(env, value, reachable, Some(&field_type))
                    {
                        valid &= self.require(&info, &field_type, value.span);
                        env.owned_operands += usize::from(self.owns_resources(&info.ty));
                    } else {
                        valid = false;
                    }
                }
                env.owned_operands = owned_before;
                if !valid {
                    None
                } else {
                    Some(Value::new(result_type))
                }
            }
            ExprKind::Array(values) => {
                let annotated = expected.and_then(|ty| match self.resolve_type(ty) {
                    Type::Array { element, length } => Some((*element, length)),
                    _ => None,
                });
                if annotated
                    .as_ref()
                    .is_some_and(|(_, length)| *length as usize != values.len())
                {
                    self.error(
                        span,
                        "T001",
                        "array literal length does not match its fixed array type",
                    );
                    return None;
                }
                let element_type = annotated
                    .map(|(element, _)| element)
                    .or_else(|| values.iter().find_map(|value| self.type_hint(env, value)))
                    .or_else(|| {
                        values.first().and_then(|value| {
                            matches!(
                                value.kind,
                                ExprKind::Integer { ty: None, .. }
                                    | ExprKind::Negate(_)
                                    | ExprKind::Binary { .. }
                            )
                            .then(|| plain("u32"))
                        })
                    });
                if element_type.is_none() {
                    self.error(
                        span,
                        "T001",
                        "an empty array literal requires an annotated fixed array type",
                    );
                    return None;
                }
                let element = element_type.as_ref().unwrap().clone();
                if element.lifetime().is_some() {
                    self.error(span, "B001", "an array cannot store borrowed values");
                    return None;
                }
                let mut valid = true;
                let owned_before = env.owned_operands;
                for value in values {
                    if let Some(info) = self.expr_expected(env, value, reachable, Some(&element)) {
                        valid &= self.require(&info, &element, value.span);
                        env.owned_operands += usize::from(self.owns_resources(&info.ty));
                    } else {
                        valid = false;
                    }
                }
                env.owned_operands = owned_before;
                if !valid {
                    return None;
                }
                Some(Value::new(Type::Array {
                    element: Box::new(element),
                    length: values.len() as u32,
                }))
            }
            ExprKind::Copy(place) => {
                let binding = self.binding(env, &place.name, place.span)?;
                let (ty, path) = self.place_info(env, place, reachable)?;
                if !self.access_path(
                    env,
                    &binding,
                    &place.name,
                    &path,
                    place.span,
                    false,
                    reachable,
                ) {
                    return None;
                }
                if matches!(binding.ty, Type::Task { .. }) && path.is_empty() && !place.deref {
                    self.error(
                        span,
                        "T005",
                        "use `poll` or `resume` to advance a task binding",
                    );
                    return None;
                }
                if !self.is_copyable(&ty) {
                    let (code, message) = if self.owns_resources(&ty) {
                        ("O001", "cannot copy a value that owns resources".to_owned())
                    } else if ty.is_exclusive() {
                        ("B002", format!("cannot copy exclusive value of type {ty}"))
                    } else {
                        ("T001", format!("type {ty} is not Copy"))
                    };
                    self.error(span, code, message);
                    return None;
                }
                Some(Value {
                    origins: if ty.lifetime().is_some() {
                        binding.origins
                    } else {
                        BTreeSet::new()
                    },
                    ty,
                    comptime: binding.comptime,
                })
            }
            ExprKind::Move(place) => {
                let binding = self.binding(env, &place.name, place.span)?;
                let (ty, path) = self.place_info(env, place, reachable)?;
                if !self.owns_resources(&ty) && self.is_copyable(&ty) {
                    self.error(span, "T001", "move requires a non-copy value");
                    return None;
                }
                if place.deref {
                    self.error(
                        span,
                        "O001",
                        "cannot move a value out of a borrowed reference",
                    );
                    return None;
                }
                if !path.is_empty() && matches!(binding.ty, Type::Slice { .. }) {
                    self.error(
                        span,
                        "O001",
                        "cannot move an element out of a borrowed slice",
                    );
                    return None;
                }
                if path
                    .iter()
                    .any(|part| matches!(part, PlaceKey::DynamicIndex))
                {
                    self.error(
                        span,
                        "O001",
                        "moving an array element requires a compile-time index",
                    );
                    return None;
                }
                if !self.access_path(env, &binding, &place.name, &path, span, true, reachable) {
                    return None;
                }
                let state = env.bindings.get_mut(&place.name).unwrap();
                if path.is_empty() {
                    state.moved = true;
                } else {
                    state.moved_parts.insert(path);
                }
                Some(Value {
                    origins: binding.origins,
                    ..Value::new(ty)
                })
            }
            ExprKind::Borrow {
                mutable,
                lifetime,
                place,
            } => self.borrow(
                env,
                place,
                *mutable,
                BorrowKind::Named(lifetime),
                span,
                reachable,
            ),
            ExprKind::TemporaryBorrow { .. } => {
                self.error(
                    span,
                    "B001",
                    "temporary borrow requires a call argument with an inferred lifetime",
                );
                None
            }
            ExprKind::Call { .. } => self.call(env, expr, reachable, expected, false),
            ExprKind::AssociatedCall {
                name,
                member,
                actuals,
                args,
                ..
            } => {
                if actuals.is_empty()
                    && self
                        .functions
                        .find_enum(self.function.span.file, name)
                        .is_some()
                {
                    let variant = Expr {
                        id: expr.id,
                        kind: ExprKind::Variant {
                            ty: name.clone(),
                            variant: member.clone(),
                            payload: args.clone(),
                        },
                        span,
                    };
                    self.expr_expected_inner(env, &variant, reachable, expected)
                } else if self
                    .functions
                    .trait_method(self.function.span.file, name, member)
                    .is_some()
                {
                    self.call(env, expr, reachable, expected, false)
                } else {
                    self.error(
                        span,
                        "N001",
                        format!("unknown associated function `{name}::{member}`"),
                    );
                    None
                }
            }
            ExprKind::ByteView {
                operation,
                actuals,
                args,
            } => self.byte_view_call(env, *operation, actuals, args, span, reachable),
            ExprKind::Slice {
                operation,
                actuals,
                args,
            } => self.slice_call(env, *operation, actuals, args, span, reachable),
            ExprKind::StartTask {
                allocator,
                task,
                failure,
            } => self.start_task(env, allocator, task, failure, span, reachable, expected),
            ExprKind::ViewPlace(_) => unreachable!("view places are checked by their operation"),
            ExprKind::Variant {
                ty,
                variant,
                payload,
            } => {
                let Some(id) = self.functions.find_enum(self.function.span.file, ty) else {
                    self.error(span, "N001", format!("unknown enum `{ty}`"));
                    return None;
                };
                let decl = self.functions.enums[id];
                let Some(variant_decl) = decl.variants.iter().find(|item| item.name == *variant)
                else {
                    self.error(span, "N001", format!("unknown variant `{ty}::{variant}`"));
                    return None;
                };
                let mut valid = payload.len() == variant_decl.payload.len();
                if !valid {
                    self.error(span, "T001", "constructor must match the variant payload");
                }
                let enclosing_owned = env.owned_operands;
                for (index, expr) in payload.iter().enumerate() {
                    let expected = variant_decl.payload.get(index);
                    if let Some(info) = self.expr_expected(env, expr, reachable, expected) {
                        env.owned_operands += usize::from(self.owns_resources(&info.ty));
                        if let Some(expected) = expected {
                            valid &= self.require(&info, expected, expr.span);
                        }
                    } else {
                        valid = false;
                    }
                }
                env.owned_operands = enclosing_owned;
                if !valid {
                    return None;
                }
                Some(Value::new(Type::Enum {
                    id,
                    name: ty.clone(),
                }))
            }
        }
    }

    pub(super) fn borrow(
        &mut self,
        env: &mut Env,
        place: &Place,
        mutable: bool,
        kind: BorrowKind<'_>,
        span: Span,
        reachable: bool,
    ) -> Option<Value> {
        let binding = self.binding(env, &place.name, span)?;
        let (value_type, mut path) = self.place_info(env, place, reachable)?;
        let temporary = matches!(kind, BorrowKind::Temporary(_));
        let lifetime = match kind {
            BorrowKind::Named(lifetime) | BorrowKind::SliceRange { lifetime, .. }
                if !env
                    .regions
                    .get(lifetime)
                    .is_some_and(|depth| binding.depth < *depth) =>
            {
                self.error(
                    span,
                    "B001",
                    "borrow requires a local region entered after the binding was declared",
                );
                return None;
            }
            BorrowKind::SliceRange {
                lifetime,
                source,
                start,
                end,
            } => {
                let length = match value_type {
                    Type::Array { length, .. } => Some(length),
                    Type::Slice { .. } => None,
                    _ => unreachable!("checked slice source"),
                };
                let range =
                    self.with_view_operand(env, source, &binding.origins, |this, env| {
                        this.slice_range(env, start, end, length, reachable)
                    })?;
                path.push(range);
                lifetime
            }
            BorrowKind::Named(lifetime) | BorrowKind::Temporary(lifetime) => lifetime,
        };
        if temporary && place.projections.is_empty() && !place.deref {
            if let Type::Ref {
                mutable: exclusive,
                target,
                ..
            } = &binding.ty
            {
                if mutable && !exclusive {
                    self.error(
                        span,
                        "B002",
                        "exclusive reborrow requires an exclusive reference",
                    );
                    return None;
                }
                if !self.access_path(env, &binding, &place.name, &path, span, mutable, reachable) {
                    return None;
                }
                let mut origins = binding.origins;
                origins.insert(Origin::Local {
                    loan: LoanId(span),
                    binding: place.name.clone(),
                    path: path.clone(),
                    mutable,
                });
                return Some(Value {
                    origins,
                    ..Value::new(Type::Ref {
                        lifetime: lifetime.into(),
                        mutable,
                        target: target.clone(),
                    })
                });
            }
        }
        let writable = match binding.ty {
            Type::Slice { mutable, .. } => mutable,
            Type::Ref { mutable, .. } if place.deref => mutable,
            _ => binding.mutable,
        };
        let ty = match self.resolve_type(&value_type) {
            Type::Array { element, .. } | Type::Slice { element, .. } => {
                if mutable && !writable {
                    self.error(span, "B002", "mutable slice requires writable storage");
                    return None;
                }
                Type::Slice {
                    lifetime: lifetime.into(),
                    mutable,
                    element,
                }
            }
            value_type => {
                let Some(target) = reference_target(&value_type) else {
                    self.error(
                        span,
                        "T001",
                        format!("cannot borrow a value of type {value_type}"),
                    );
                    return None;
                };
                if mutable && !writable {
                    self.error(span, "T001", "mutable borrow requires a writable place");
                    return None;
                }
                Type::Ref {
                    lifetime: lifetime.into(),
                    mutable,
                    target,
                }
            }
        };
        // Bounds and projection expressions may themselves consume a binding.
        let binding = &env.bindings[&place.name];
        if !self.access_path(env, binding, &place.name, &path, span, mutable, reachable) {
            return None;
        }
        // Reborrowing a view keeps its root loan alive in addition to
        // restricting the parent view for the duration of this borrow.
        let mut origins = binding.origins.clone();
        if !path.is_empty() && binding.ty.is_exclusive() {
            // A view may begin anywhere in its allocation. Preserve the
            // original loan and compare indices only within this binding.
            origins = origins
                .into_iter()
                .map(|mut origin| {
                    let (Origin::Local { path: parent, .. } | Origin::Param { path: parent, .. }) =
                        &mut origin;
                    parent.push(PlaceKey::ThroughView(binding.declaration));
                    parent.extend_from_slice(&path);
                    origin
                })
                .collect();
        }
        origins.insert(Origin::Local {
            loan: LoanId(span),
            binding: place.name.clone(),
            path,
            mutable,
        });
        Some(Value {
            origins,
            ..Value::new(ty)
        })
    }

    fn struct_argument_hints<'d>(
        &self,
        env: &Env,
        decl: &'d StructDecl,
        fields: &[(String, Expr)],
        default: Option<&Type>,
    ) -> Result<Vec<Type>, &'d str> {
        let mut inferred: TypeArguments = decl
            .formals
            .iter()
            .filter_map(|formal| match formal {
                Formal::Type { name, .. } => Some((name.clone(), None)),
                Formal::Lifetime(_) => None,
            })
            .collect();
        let mut defaults = Vec::new();
        for (field_name, value) in fields {
            let Some(field) = decl.fields.iter().find(|field| field.name == *field_name) else {
                continue;
            };
            if let Some(hint) = self.inference_hint(env, value, None) {
                infer_type_arguments(&mut inferred, &field.ty, &hint, value.span);
            } else if let Some(default) = default {
                defaults.push((&field.ty, value, default));
            }
        }
        for (field, value, default) in defaults {
            if let Some(hint) = self.inference_hint(env, value, Some(default)) {
                infer_type_arguments(&mut inferred, field, &hint, value.span);
            }
        }
        decl.formals
            .iter()
            .filter_map(|formal| match formal {
                Formal::Type { name, .. } => Some(
                    inferred[name]
                        .as_ref()
                        .map(|(ty, _)| ty.clone())
                        .ok_or(name.as_str()),
                ),
                Formal::Lifetime(_) => None,
            })
            .collect()
    }

    // Do not let an inner literal choose u32 while an outer call can still
    // supply a more specific expected type. The second pass applies defaults
    // to fields only after concrete evidence from their siblings is collected.
    pub(super) fn inference_hint(
        &self,
        env: &Env,
        expr: &Expr,
        default: Option<&Type>,
    ) -> Option<Type> {
        match &expr.kind {
            ExprKind::Struct {
                name,
                type_args,
                fields,
            } if type_args.is_empty() => {
                let id = self.functions.find_struct(self.function.span.file, name)?;
                let decl = self.functions.structs[id];
                let args = self
                    .struct_argument_hints(env, decl, fields, default)
                    .ok()?;
                Some(Type::Struct {
                    id,
                    name: name.clone(),
                    args,
                })
            }
            ExprKind::Array(items) => {
                let element = items
                    .iter()
                    .find_map(|x| self.inference_hint(env, x, None))
                    .or_else(|| self.inference_hint(env, items.first()?, Some(default?)))?;
                Some(Type::Array {
                    element: Box::new(element),
                    length: items.len() as u32,
                })
            }
            ExprKind::Unsafe(x) | ExprKind::Negate(x) => self.inference_hint(env, x, default),
            ExprKind::Integer { ty: None, .. } => default.cloned(),
            ExprKind::Binary { op, .. } if !op.is_comparison() => {
                self.type_hint(env, expr).or_else(|| default.cloned())
            }
            ExprKind::Conditional {
                logical: false,
                yes,
                no,
                ..
            } => self
                .inference_hint(env, yes, None)
                .or_else(|| self.inference_hint(env, no, None))
                .or_else(|| self.inference_hint(env, yes, Some(default?))),
            _ => self.type_hint(env, expr),
        }
    }

    fn numeric_type(&self, ty: &Type) -> bool {
        self.satisfies_bound("Numeric", ty)
    }

    fn aggregate_element_type(&self, ty: &Type) -> Option<Type> {
        let Type::Struct { id, args, .. } = ty else {
            return None;
        };
        let declaration = self.functions.structs[*id];
        if args.len() != declaration.formals.len() {
            return None;
        }
        let mut fields = declaration.fields.iter();
        let element = self.instantiated_field_type(*id, args, fields.next()?);
        (self.numeric_type(&element)
            && fields.all(|field| self.instantiated_field_type(*id, args, field) == element))
        .then_some(element)
    }

    // A generic literal with unsuffixed fields can take its component type from
    // either operand or the expression's destination before defaulting to u32.
    fn arithmetic_operands(
        &self,
        env: &Env,
        left: &Expr,
        right: &Expr,
        expected: Option<&Type>,
    ) -> (Option<Type>, Option<Type>) {
        let mut lhs = self.type_hint(env, left);
        let mut rhs = self.type_hint(env, right);
        let refine = |expr: &Expr, ty: &mut Option<Type>, other: Option<&Type>| {
            let Some(current @ Type::Struct { .. }) = ty.as_ref() else {
                return;
            };
            let component = expected
                .and_then(|ty| self.aggregate_element_type(ty))
                .or_else(|| other.and_then(|ty| self.aggregate_element_type(ty)))
                .or_else(|| other.filter(|ty| self.numeric_type(ty)).cloned());
            if let Some(component) = component {
                if self.aggregate_element_type(current).as_ref() != Some(&component) {
                    if let Some(inferred) = self.aggregate_hint_with_default(env, expr, &component)
                    {
                        *ty = Some(inferred);
                    }
                }
            }
        };
        refine(left, &mut lhs, rhs.as_ref());
        refine(right, &mut rhs, lhs.as_ref());
        (lhs, rhs)
    }

    // Revisit only aggregate literals that could have defaulted to u32. A
    // surrounding operator may supply a component type several levels later.
    fn aggregate_hint_with_default(
        &self,
        env: &Env,
        expr: &Expr,
        component: &Type,
    ) -> Option<Type> {
        match &expr.kind {
            ExprKind::Negate(value) | ExprKind::Unsafe(value) => {
                self.aggregate_hint_with_default(env, value, component)
            }
            ExprKind::Binary { op, left, right } if !op.is_comparison() => {
                let lhs = self.aggregate_hint_with_default(env, left, component);
                let rhs = self.aggregate_hint_with_default(env, right, component);
                if matches!(op, BinaryOp::MatrixMultiply) {
                    Some(
                        self.functions
                            .matrix_product(lhs.as_ref()?, rhs.as_ref()?)?
                            .result
                            .clone(),
                    )
                } else {
                    lhs.or(rhs)
                }
            }
            _ => self
                .inference_hint(env, expr, Some(component))
                .filter(|ty| matches!(ty, Type::Struct { .. })),
        }
    }

    // Broadcasting preserves the aggregate type even when the scalar appears first.
    fn arithmetic_hint<'t>(left: Option<&'t Type>, right: Option<&'t Type>) -> Option<&'t Type> {
        match (left, right) {
            (Some(Type::Struct { .. }), _) => left,
            (_, Some(Type::Struct { .. })) => right,
            _ => left.or(right),
        }
    }

    // Read types without evaluating expressions or changing loan and move state.
    // An unsuffixed integer contributes no type until it receives a context or defaults.
    pub(super) fn type_hint(&self, env: &Env, expr: &Expr) -> Option<Type> {
        match &expr.kind {
            ExprKind::Unsafe(value) => self.type_hint(env, value),
            ExprKind::Await(task) => match self.type_hint(env, task)? {
                Type::Task {
                    kind: FunctionKind::Async,
                    output,
                    ..
                } => Some(*output),
                _ => None,
            },
            ExprKind::Integer { ty, .. } => ty.as_deref().map(plain),
            ExprKind::Float { ty, .. } => Some(plain(ty)),
            ExprKind::Unit => Some(plain("unit")),
            ExprKind::Bool(_) | ExprKind::Not(_) | ExprKind::IsVariant { .. } => {
                Some(plain("bool"))
            }
            ExprKind::Negate(value) => self.type_hint(env, value),
            ExprKind::Binary { op, .. } if op.is_comparison() => Some(plain("bool")),
            ExprKind::Binary { op, left, right } => {
                let (lhs, rhs) = self.arithmetic_operands(env, left, right, None);
                if matches!(op, BinaryOp::MatrixMultiply) {
                    return Some(
                        self.functions
                            .matrix_product(lhs.as_ref()?, rhs.as_ref()?)?
                            .result
                            .clone(),
                    );
                }
                Self::arithmetic_hint(lhs.as_ref(), rhs.as_ref()).cloned()
            }
            ExprKind::Yield(_) => match &self.function.kind {
                FunctionKind::Coroutine(_, input) => Some(plain(input)),
                _ => None,
            },
            ExprKind::StringLiteral(_) => Some(plain("Str")),
            ExprKind::Variant { ty, .. } => {
                let id = self.functions.find_enum(self.function.span.file, ty)?;
                Some(Type::Enum {
                    id,
                    name: ty.clone(),
                })
            }
            ExprKind::ThreadEntry(name) => {
                let index = self.functions.find(self.function.span.file, name)?;
                worker_entry(self.functions.definitions[index])
            }
            ExprKind::Copy(place) | ExprKind::Move(place) => self.place_type(env, place),
            ExprKind::Field { base, name } => self
                .projected_type(
                    &self.type_hint(env, base)?,
                    &Projection::Field(name.clone()),
                )
                .ok(),
            ExprKind::Index { base, .. } => match self.type_hint(env, base)? {
                Type::Array { element, .. } | Type::Slice { element, .. } => Some(*element),
                _ => None,
            },
            ExprKind::Struct {
                name,
                type_args,
                fields,
            } => {
                let id = self.functions.find_struct(self.function.span.file, name)?;
                let decl = self.functions.structs[id];
                let args = if type_args.is_empty() && !decl.formals.is_empty() {
                    self.struct_argument_hints(env, decl, fields, Some(&plain("u32")))
                        .ok()?
                } else {
                    type_args.iter().map(|ty| self.resolve_type(ty)).collect()
                };
                Some(Type::Struct {
                    id,
                    name: name.clone(),
                    args,
                })
            }
            ExprKind::Array(values) => {
                let element = values.iter().find_map(|value| self.type_hint(env, value))?;
                Some(Type::Array {
                    element: Box::new(element),
                    length: values.len() as u32,
                })
            }
            ExprKind::Borrow {
                place,
                mutable,
                lifetime,
            } => match self.place_type(env, place)? {
                Type::Array { element, .. } | Type::Slice { element, .. } => Some(Type::Slice {
                    lifetime: lifetime.clone(),
                    mutable: *mutable,
                    element,
                }),
                ty => Some(Type::Ref {
                    lifetime: lifetime.clone(),
                    mutable: *mutable,
                    target: reference_target(&ty)?,
                }),
            },
            ExprKind::Conditional {
                logical, yes, no, ..
            } => {
                if *logical {
                    Some(plain("bool"))
                } else {
                    self.type_hint(env, yes).or_else(|| self.type_hint(env, no))
                }
            }
            ExprKind::StartTask { task, .. } => self.type_hint(env, task),
            ExprKind::Call {
                name,
                actuals,
                args,
                ..
            } => {
                let file = self.function.span.file;
                if let Some(conversion) = self.functions.scalar_bits(file, name) {
                    let [Actual::Type(Type::Plain(ty))] = actuals.as_slice() else {
                        return None;
                    };
                    return Some(plain(conversion.types(ty).1));
                }
                if let Some(operation) = self.functions.intrinsic(file, name) {
                    return Some(plain(operation.result()));
                }
                let Some(id) = self.functions.find(file, name) else {
                    return match (name.as_str(), actuals.as_slice(), args.as_slice()) {
                        ("start_task", [], [_, task, _]) => self.type_hint(env, task),
                        ("is_complete", [], _) => Some(plain("bool")),
                        _ => None,
                    };
                };
                let callee = self.functions.definitions[id];
                let types = self.call_type_hints(env, callee, actuals, args, None);
                if callee.kind.is_task() {
                    return Some(task_type(
                        callee,
                        self.context_type(callee, &callee.result, &types)?,
                    ));
                }
                self.context_type(callee, &callee.result, &types)
            }
            ExprKind::AssociatedCall {
                name,
                member,
                actuals,
                args,
                ..
            } => {
                if let Some(id) = self.functions.find_enum(self.function.span.file, name) {
                    Some(Type::Enum {
                        id,
                        name: name.clone(),
                    })
                } else {
                    let (_, callee) =
                        self.functions
                            .trait_method(self.function.span.file, name, member)?;
                    let types = self.call_type_hints(env, callee, actuals, args, None);
                    self.context_type(callee, &callee.result, &types)
                }
            }
            ExprKind::ByteView { operation, .. } => match operation {
                ByteViewOp::Len => Some(plain("u32")),
                ByteViewOp::Store => Some(plain("bool")),
                ByteViewOp::Load | ByteViewOp::Create | ByteViewOp::Split => None,
            },
            ExprKind::Slice {
                operation,
                actuals,
                args,
            } => match operation {
                SliceOp::Len => Some(plain("u32")),
                SliceOp::FromMutable | SliceOp::FromShared => {
                    match args.first().and_then(|arg| self.type_hint(env, arg)) {
                        Some(Type::Array { element, .. } | Type::Slice { element, .. }) => {
                            Some(Type::Slice {
                                lifetime: match actuals.as_slice() {
                                    [Actual::Lifetime(name)] => name.clone(),
                                    _ => return None,
                                },
                                mutable: matches!(operation, SliceOp::FromMutable),
                                element,
                            })
                        }
                        _ => None,
                    }
                }
                SliceOp::Subslice => args.first().and_then(|arg| self.type_hint(env, arg)),
                SliceOp::SplitAt => None,
                SliceOp::Fill => Some(plain("unit")),
                SliceOp::Copy => Some(plain("bool")),
            },
            _ => None,
        }
    }
}
