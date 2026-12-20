use super::*;

impl FunctionCheck<'_> {
    pub(super) fn run(&mut self) {
        let function = self.function;
        let mut env = Env::default();
        let start_errors = self.diagnostics.items.len();
        if function.kind.is_task() {
            let valid_type = |ty: &Type| {
                matches!(self.resolve_type(ty), Type::Enum { id, .. } if !self.functions.enums[id].owns_resources())
                    || matches!(ty, Type::Plain(name) if self.copy_type(name))
            };
            if function
                .formals
                .iter()
                .any(|formal| matches!(formal, Formal::Lifetime(_)))
                || function.params.iter().any(|param| {
                    param.comptime
                        || !(valid_type(&param.ty)
                            || matches!(&param.ty, Type::Plain(name) if task_capability(name)))
                })
                || !valid_type(&function.result)
                || matches!(&function.kind, FunctionKind::Coroutine(item, input) if !task_scalar(item) || !task_scalar(input))
            {
                self.error(
                    function.span,
                    "T005",
                    "task signatures require scalar, enum, or Copy type parameters and results, with a concrete scalar yield type",
                );
            }
        }
        traits::validate_formals(
            self.functions,
            self.options,
            &function.formals,
            function.span,
            function.trait_method.is_some(),
            self.diagnostics,
        );
        for param in &function.params {
            self.check_type(&env, &param.ty, param.span);
            if param.comptime
                && !matches!(&param.ty, Type::Plain(name) if scalar(name) || self.satisfies_bound("Numeric", &param.ty))
            {
                self.error(
                    param.span,
                    "T002",
                    "comptime parameters require a scalar type or a numeric type parameter",
                );
            }
            if env.bindings.contains_key(&param.name) {
                self.error(
                    param.span,
                    "N001",
                    format!("duplicate binding `{}`", param.name),
                );
                continue;
            }
            let ty = self.resolve_type(&param.ty);
            let mut value = Value::new(ty.clone());
            if param.ty.lifetime().is_some() {
                value.origins.insert(Origin::Param {
                    name: param.name.clone(),
                    path: vec![],
                });
            }
            Self::bind(
                &mut env,
                &param.name,
                ty,
                false,
                param.comptime,
                Some(value),
                param.span,
            );
        }
        self.check_type(&env, &function.result, function.span);
        let origins_valid = match &function.result {
            Type::Ref {
                lifetime, mutable, ..
            }
            | Type::Slice {
                lifetime, mutable, ..
            } => {
                let mut after = 0;
                !function.origins.is_empty()
                    && function.origins.iter().all(|origin| {
                        let Some(index) = function.params[after..].iter().position(|param| {
                            &param.name == origin
                                && match &param.ty {
                                    Type::Ref {
                                        lifetime: param_lifetime,
                                        mutable: param_mutable,
                                        ..
                                    }
                                    | Type::Slice {
                                        lifetime: param_lifetime,
                                        mutable: param_mutable,
                                        ..
                                    } => param_lifetime == lifetime && param_mutable == mutable,
                                    _ => false,
                                }
                        }) else {
                            return false;
                        };
                        after += index + 1;
                        true
                    })
            }
            _ => function.origins.is_empty(),
        };
        if !origins_valid {
            self.error(function.span, "B001", "invalid return reference origins");
        }
        if function
            .effects
            .iter()
            .any(|effect| !EFFECTS.contains(&effect.as_str()))
            || function.effects.windows(2).any(|pair| pair[0] >= pair[1])
        {
            self.error(
                function.span,
                "E001",
                "effects must be known, sorted, and unique",
            );
        }
        let Some(body) = &function.body else {
            if function.trait_method.is_none() {
                self.check_foreign_signature();
            }
            return;
        };
        if self.diagnostics.items.len() != start_errors {
            return;
        }
        self.liveness = Liveness::analyze(body, self.functions, function.span.file);
        let flow = self.block(body, env, 0, None, true);
        if let Some(env) = flow.next {
            let end = Self::block_end(body);
            self.check_exit(&env, 0, end, false);
            self.error(end, "T003", "function can exit without an explicit return");
        }
    }

    fn check_foreign_signature(&mut self) {
        fn c_scalar(ty: &Type) -> bool {
            matches!(ty, Type::Plain(name) if matches!(name.as_str(), "u32" | "u64" | "usize" | "f32" | "f64"))
        }

        let function = self.function;
        if self.functions.target.wasm()
            && matches!(function.abi, Abi::C | Abi::System | Abi::SystemVararg)
        {
            self.error(
                function.span,
                "C002",
                "native ABI declarations are unavailable for this target",
            );
        }
        if matches!(function.abi, Abi::Builtin | Abi::System | Abi::SystemVararg) {
            if !self.functions.is_standard(function.span.file) {
                self.error(
                    function.span,
                    "C002",
                    "builtins and system declarations are private to the bundled standard library",
                );
            }
            if function.abi == Abi::Builtin {
                return;
            }
            if function.abi == Abi::SystemVararg && function.params.len() < 2 {
                self.error(
                    function.span,
                    "C002",
                    "a variadic system declaration requires fixed and trailing arguments",
                );
            }
        }
        if !function.effects.iter().any(|effect| effect == "foreign") {
            self.error(
                function.span,
                "E001",
                "a C declaration requires the `foreign` effect",
            );
        }
        if function.name.starts_with("ak_task_runtime_") {
            self.error(
                function.span,
                "C002",
                "C symbol prefix `ak_task_runtime_` is reserved",
            );
        }
        if function.name == "main" {
            self.error(
                function.span,
                "C002",
                "`main` is reserved for the native entry point",
            );
        }
        let standard = self.functions.is_standard(function.span.file);
        if !standard
            && function
                .formals
                .iter()
                .any(|formal| matches!(formal, Formal::Type { .. }))
        {
            self.error(
                function.span,
                "C002",
                "C declarations cannot have type parameters",
            );
        }
        // Standard resources retain their private slot ABI.
        for param in &function.params {
            let byte_ref = matches!(&param.ty, Type::Ref { mutable: false, target, .. } if target.name == "u8" && target.args.is_empty());
            let extension = function.abi == Abi::C
                && match &param.ty {
                    Type::Own(name) | Type::Ref { target: name, .. } => native_handle(name),
                    Type::Slice { .. } => param.ty.is_mut_byte_slice(),
                    Type::Plain(name) => matches!(name.as_str(), "Str" | "CBufferCallback"),
                    _ => false,
                };
            let resource = standard
                && match &param.ty {
                    Type::Own(name) | Type::Ref { target: name, .. } => self.resource_type(name),
                    Type::Plain(_)
                    | Type::Enum { .. }
                    | Type::Task { .. }
                    | Type::TaskStep { .. }
                    | Type::Struct { .. }
                    | Type::Array { .. } => false,
                    Type::Applied { .. } | Type::Slice { .. } => false,
                };
            let scalar_output = (standard || function.abi == Abi::C)
                && matches!(&param.ty, Type::Ref { mutable: true, target, .. } if matches!(target.name.as_str(), "u32" | "u64") && target.args.is_empty());
            let thread_entry = standard
                && matches!(&param.ty, Type::Plain(name)
                    if ThreadEntry::named(name).is_some_and(|entry|
                        entry.native_functions.contains(&function.name.as_str())));
            if param.comptime
                || !(c_scalar(&param.ty)
                    || byte_ref
                    || extension
                    || resource
                    || scalar_output
                    || thread_entry)
            {
                self.error(
                    param.span,
                    "C002",
                    "unsupported C parameter (expected runtime scalar, byte reference, integer output, Str, mutable byte view, Native handle or CBufferCallback)",
                );
            }
        }
        let owned_result = matches!(&function.result, Type::Own(name) if (standard && self.resource_type(name)) || native_handle(name));
        if !(c_scalar(&function.result) || function.result == plain("unit") || owned_result) {
            self.error(
                function.span,
                "C002",
                "C results require u32, u64, usize, f32, f64, own Native[Tag], or unit",
            );
        }
    }

    fn bind(
        env: &mut Env,
        name: &str,
        ty: Type,
        mutable: bool,
        comptime: bool,
        value: Option<Value>,
        declaration: Span,
    ) {
        env.bindings.insert(
            name.into(),
            Binding {
                declaration,
                ty,
                mutable,
                comptime,
                depth: env.depth,
                moved: value.is_none(),
                moved_parts: BTreeSet::new(),
                task_origin: None,
                task_advanced: false,
                task_may_advance: false,
                origins: value.map_or_else(BTreeSet::new, |value| value.origins),
            },
        );
    }

    pub(super) fn require(&mut self, value: &Value, expected: &Type, span: Span) -> bool {
        if &value.ty == expected {
            return true;
        }
        let rule = match (value.ty.lifetime(), expected.lifetime()) {
            (Some(actual), Some(expected)) if actual != expected => "B001",
            _ => "T001",
        };
        self.error(
            span,
            rule,
            format!("expected {expected}, found {}", value.ty),
        );
        false
    }

    fn block_end(block: &Block) -> Span {
        Span {
            start: block.span.end - 1,
            ..block.span
        }
    }

    pub(super) fn check_return(
        &mut self,
        env: &mut Env,
        value: &Expr,
        span: Span,
        reachable: bool,
        allocation_failure: bool,
    ) {
        let expected = self.resolve_type(&self.function.result);
        if let Some(info) = self.expr_expected(env, value, reachable, Some(&expected)) {
            let declared_origin = |origin: &Origin| matches!(origin, Origin::Param { name, .. } if self.function.origins.contains(name));
            if info.ty.lifetime().is_some()
                && (info.origins.is_empty() || !info.origins.iter().all(declared_origin))
            {
                self.error(
                    value.span,
                    "B001",
                    "returned reference has an undeclared origin",
                );
            } else {
                self.require(&info, &expected, value.span);
            }
        }
        if reachable {
            self.check_exit(env, 0, span, allocation_failure);
        }
    }

    fn check_exit(&mut self, env: &Env, depth: usize, span: Span, allocation_failure: bool) {
        for (name, binding) in &env.bindings {
            if binding.depth < depth {
                continue;
            }
            if let Some(origin) = binding.task_origin {
                if !allocation_failure && !binding.task_advanced {
                    let mut diagnostic = Diagnostic::error(
                        origin,
                        "T006",
                        format!(
                            "task `{name}` may exit its scope without being advanced or cancelled"
                        ),
                    );
                    diagnostic.add_related(span, "scope exits here");
                    self.diagnostics.push(diagnostic);
                }
            }
            if self.owns_resources(&binding.ty)
                && !binding.moved
                && !self.resources_consumed(&binding.ty, &binding.moved_parts)
            {
                let mut diagnostic = Diagnostic::error(
                    span,
                    "O003",
                    format!("resource `{name}` still held at scope exit"),
                );
                diagnostic.add_related(binding.declaration, "resource binding declared here");
                self.diagnostics.push(diagnostic);
            }
        }
    }

    fn leave(env: &mut Env, depth: usize, region: Option<&str>) {
        env.bindings.retain(|_, binding| binding.depth < depth);
        if let Some(region) = region {
            env.regions.remove(region);
        }
        env.depth -= 1;
    }

    pub(super) fn merge(
        &mut self,
        slot: &mut Option<Env>,
        other: Option<Env>,
        span: Span,
        reachable: bool,
    ) {
        let Some(other) = other else {
            return;
        };
        let Some(current) = slot.as_mut() else {
            *slot = Some(other);
            return;
        };
        for (name, binding) in &mut current.bindings {
            let incoming = &other.bindings[name];
            if reachable && self.owns_resources(&binding.ty) && binding.moved != incoming.moved {
                self.error(
                    span,
                    "O004",
                    format!("incoming paths disagree on ownership of `{name}`"),
                );
            }
            if reachable
                && self.owns_resources(&binding.ty)
                && binding.moved_parts != incoming.moved_parts
            {
                self.error(
                    span,
                    "O004",
                    format!("incoming paths disagree on initialized fields of `{name}`"),
                );
            }
            binding.moved |= incoming.moved;
            binding
                .moved_parts
                .extend(incoming.moved_parts.iter().cloned());
            binding.task_advanced &= incoming.task_advanced;
            binding.task_may_advance |= incoming.task_may_advance;
            binding.origins.extend(incoming.origins.iter().cloned());
        }
    }

    fn block(
        &mut self,
        block: &Block,
        mut env: Env,
        loop_depth: usize,
        region: Option<&str>,
        reachable: bool,
    ) -> Flow {
        env.depth += 1;
        let depth = env.depth;
        if let Some(region) = region {
            env.regions.insert(region.into(), depth);
        }
        let mut flow = Flow::default();
        let mut live = true;
        let end = Self::block_end(block);
        for statement in &block.statements {
            // Straight-line statements update the current environment in place.
            let StatementFlow::Branch(mut result) =
                self.statement(statement, &mut env, loop_depth, reachable && live)
            else {
                continue;
            };
            if live {
                for exit in [&mut result.breaks, &mut result.continues]
                    .into_iter()
                    .flatten()
                {
                    Self::leave(exit, depth, region);
                }
                self.merge(&mut flow.breaks, result.breaks, end, reachable);
                self.merge(&mut flow.continues, result.continues, end, reachable);
            }
            if let Some(next) = result.next {
                env = next;
            } else {
                live = false;
            }
        }
        if live {
            if reachable {
                self.check_exit(&env, depth, end, false);
            }
            Self::leave(&mut env, depth, region);
            flow.next = Some(env);
        }
        flow
    }

    fn statement(
        &mut self,
        stmt: &Stmt,
        env: &mut Env,
        loop_depth: usize,
        reachable: bool,
    ) -> StatementFlow {
        match stmt {
            Stmt::Bind {
                name,
                mutable,
                ty,
                value,
                span,
            } => {
                let mut annotation = ty.as_ref().map(|ty| self.resolve_type(ty));
                let value_info = self.expr_expected(env, value, reachable, annotation.as_ref());
                if let Some(Type::Slice { lifetime, .. } | Type::Ref { lifetime, .. }) =
                    &mut annotation
                {
                    if lifetime.is_empty() {
                        if let Some(inferred) = value_info.as_ref().and_then(|v| v.ty.lifetime()) {
                            *lifetime = inferred.to_owned();
                        }
                    }
                }
                let annotation = annotation.map(|ty| (self.check_type(env, &ty, *span), ty));
                let (ty, value_info) = if let Some((valid_type, ty)) = annotation {
                    let info =
                        value_info.filter(|info| valid_type && self.require(info, &ty, value.span));
                    (ty, info)
                } else {
                    let Some(info) = value_info else {
                        return StatementFlow::Next;
                    };
                    (info.ty.clone(), Some(info))
                };
                let task = matches!(ty, Type::Task { .. });
                if *mutable && task {
                    self.error(*span, "T005", "a task must be bound with `let`");
                }
                if env.bindings.contains_key(name) {
                    self.error(*span, "N001", format!("duplicate binding `{name}`"));
                } else if !task || name != "_" {
                    self.check_storage(env, &ty, env.depth, *span);
                    Self::bind(env, name, ty, *mutable, false, value_info, *span);
                    if task {
                        env.bindings.get_mut(name).unwrap().task_origin = Some(value.span);
                    }
                }
            }
            Stmt::Assign { place, value } => {
                let expected = self.place_type(env, place);
                let info = self.expr_expected(env, value, reachable, expected.as_ref());
                self.assign(env, place, info, value.span, reachable);
            }
            Stmt::Return(value, span) => {
                self.check_return(env, value, *span, reachable, false);
                return StatementFlow::Branch(Flow::default());
            }
            Stmt::Yield(value, span) => {
                let expected = match &self.function.kind {
                    FunctionKind::Coroutine(item, _) => plain(item),
                    FunctionKind::Async => plain("unit"),
                    FunctionKind::Sync => {
                        self.error(
                            *span,
                            "T005",
                            "`yield` requires an async or coroutine function",
                        );
                        return StatementFlow::Next;
                    }
                };
                if let Some(info) = self.expr_expected(env, value, reachable, Some(&expected)) {
                    self.require(&info, &expected, value.span);
                }
                self.check_suspension(env, *span, reachable);
            }
            Stmt::Expr(expr) => {
                let ty = plain("unit");
                if let Some(info) = self.expr_expected(env, expr, reachable, Some(&ty)) {
                    if matches!(info.ty, Type::Task { .. }) {
                        if reachable {
                            self.error(expr.span, "T006", "task is never advanced or cancelled");
                        }
                    } else {
                        self.require(&info, &ty, expr.span);
                    }
                }
            }
            Stmt::If { condition, yes, no } => {
                let ty = plain("bool");
                if let Some(info) = self.expr_expected(env, condition, reachable, Some(&ty)) {
                    self.require(&info, &ty, condition.span);
                }
                let selected = self.constant_condition(condition);
                let mut left = self.block(
                    yes,
                    env.clone(),
                    loop_depth,
                    None,
                    reachable && selected != Some(false),
                );
                let right = self.block(
                    no,
                    env.clone(),
                    loop_depth,
                    None,
                    reachable && selected != Some(true),
                );
                if let Some(take_left) = selected {
                    return StatementFlow::Branch(if take_left { left } else { right });
                }
                for (slot, other) in [
                    (&mut left.next, right.next),
                    (&mut left.breaks, right.breaks),
                    (&mut left.continues, right.continues),
                ] {
                    self.merge(slot, other, Self::block_end(no), reachable);
                }
                return StatementFlow::Branch(left);
            }
            Stmt::Match { value, arms, span } => {
                if let ExprKind::Slice {
                    operation: SliceOp::SplitAt,
                    actuals,
                    args,
                } = &value.kind
                {
                    let source = self.split_slice_source(env, actuals, args, value.span, reachable);
                    return StatementFlow::Branch(
                        self.split_arms(env, source, arms, *span, loop_depth, reachable),
                    );
                }
                if let ExprKind::ByteView {
                    operation: ByteViewOp::Split,
                    actuals,
                    args,
                } = &value.kind
                {
                    let source = self.split_source(env, actuals, args, value.span, reachable);
                    return StatementFlow::Branch(
                        self.split_arms(env, source, arms, *span, loop_depth, reachable),
                    );
                }
                let Some(info) = self.expr(env, value, reachable) else {
                    return StatementFlow::Next;
                };
                if let Type::TaskStep { kind, output } = info.ty {
                    let (name, item) = match &kind {
                        TaskStepKind::Poll => ("Poll", plain("unit")),
                        TaskStepKind::Coroutine(item) => ("CoroutineState", plain(item)),
                        TaskStepKind::Timeout => ("Timeout", plain("unit")),
                    };
                    let payload = |ty| (ty != plain("unit")).then_some(ty).into_iter().collect();
                    let mut payloads = [payload(item), payload(*output), Vec::new()].into_iter();
                    let variants: Vec<_> =
                        kind.variants().iter().copied().zip(&mut payloads).collect();
                    return StatementFlow::Branch(
                        self.match_arms(env, name, &variants, arms, *span, loop_depth, reachable),
                    );
                }
                let Type::Enum { id, .. } = info.ty else {
                    self.error(value.span, "T004", "match requires an enum value");
                    return StatementFlow::Next;
                };
                let decl = self.functions.enums[id];
                let variants: Vec<_> = decl
                    .variants
                    .iter()
                    .map(|variant| (variant.name.as_str(), variant.payload.clone()))
                    .collect();
                return StatementFlow::Branch(self.match_arms(
                    env, &decl.name, &variants, arms, *span, loop_depth, reachable,
                ));
            }
            Stmt::Unroll {
                name,
                range,
                body,
                span,
            } => {
                let mut next = Some(env.clone());
                let mut exit = None;
                let end = Self::block_end(body);
                let iterations = range.len();
                for iteration in 0..iterations.max(1) {
                    let Some(mut entry) = next.take() else { break };
                    if entry.bindings.contains_key(name) {
                        self.error(*span, "N001", format!("duplicate binding `{name}`"));
                        return StatementFlow::Next;
                    }
                    let ty = plain("u32");
                    entry.depth += 1;
                    Self::bind(
                        &mut entry,
                        name,
                        ty.clone(),
                        false,
                        true,
                        Some(Value::new(ty)),
                        *span,
                    );
                    entry.depth -= 1;
                    let attempt = range.start + iteration as u32;
                    self.constants.insert(name.clone(), u64::from(attempt));
                    self.iterations.push(attempt);
                    let mut flow = self.block(
                        body,
                        entry,
                        env.depth + 1,
                        None,
                        reachable && iterations != 0,
                    );
                    self.iterations.pop();
                    self.constants.remove(name);
                    if iterations == 0 {
                        return StatementFlow::Next;
                    }
                    self.merge(&mut exit, flow.breaks, end, reachable);
                    self.merge(&mut flow.next, flow.continues, end, reachable);
                    next = flow.next;
                }
                self.merge(&mut next, exit, end, reachable);
                return StatementFlow::Branch(Flow {
                    next,
                    ..Flow::default()
                });
            }
            Stmt::Loop(body) | Stmt::ForSlice { body, .. } => {
                let mut entry = env.clone();
                let item = if let Stmt::ForSlice {
                    mode,
                    name,
                    slice,
                    span,
                    ..
                } = stmt
                {
                    if entry.bindings.contains_key(name) {
                        self.error(*span, "N001", format!("duplicate binding `{name}`"));
                        return StatementFlow::Next;
                    }
                    let Some(value) = self.iteration_item(&mut entry, slice, *mode, reachable)
                    else {
                        return StatementFlow::Next;
                    };
                    Some((name, value, *span))
                } else {
                    None
                };
                loop {
                    let mut iteration = entry.clone();
                    let region = if let Some((name, value, span)) = &item {
                        iteration.depth += 1;
                        Self::bind(
                            &mut iteration,
                            name,
                            value.ty.clone(),
                            false,
                            false,
                            Some(value.clone()),
                            *span,
                        );
                        iteration.depth -= 1;
                        value.ty.lifetime()
                    } else {
                        None
                    };
                    let mut flow = self.block(body, iteration, env.depth + 1, region, reachable);
                    let end = Self::block_end(body);
                    self.merge(&mut flow.next, flow.continues, end, reachable);
                    let mut header = Some(entry.clone());
                    self.merge(&mut header, flow.next, end, reachable);
                    let header = header.unwrap();
                    if header == entry || !reachable {
                        if item.is_some() {
                            self.merge(&mut flow.breaks, Some(header), end, reachable);
                            if let Some(exit) = &mut flow.breaks {
                                exit.operand_origins.clone_from(&env.operand_origins);
                            }
                        }
                        return StatementFlow::Branch(Flow {
                            next: flow.breaks,
                            ..Flow::default()
                        });
                    }
                    entry = header;
                }
            }
            Stmt::Region {
                lifetime,
                body,
                span,
            } => {
                let region = if self.visible_lifetime(env, lifetime) {
                    self.error(*span, "N001", format!("duplicate lifetime `'{lifetime}`"));
                    None
                } else {
                    Some(lifetime.as_str())
                };
                return StatementFlow::Branch(self.block(
                    body,
                    env.clone(),
                    loop_depth,
                    region,
                    reachable,
                ));
            }
            Stmt::Break(span) | Stmt::Continue(span) => {
                if loop_depth == 0 {
                    self.error(*span, "T003", "loop jump outside a loop");
                    return StatementFlow::Next;
                }
                if reachable {
                    self.check_exit(env, loop_depth, *span, false);
                }
                return StatementFlow::Branch(if matches!(stmt, Stmt::Break(_)) {
                    Flow {
                        breaks: Some(env.clone()),
                        ..Flow::default()
                    }
                } else {
                    Flow {
                        continues: Some(env.clone()),
                        ..Flow::default()
                    }
                });
            }
        }
        StatementFlow::Next
    }

    fn match_arms(
        &mut self,
        env: &Env,
        ty: &str,
        variants: &[(&str, Vec<Type>)],
        arms: &[MatchArm],
        span: Span,
        loop_depth: usize,
        reachable: bool,
    ) -> Flow {
        let mut seen = BTreeSet::new();
        let mut flow = Flow::default();
        for arm in arms {
            let mut branch = env.clone();
            if let Some((name, payload)) = variants.iter().find(|(name, _)| *name == arm.variant) {
                if !seen.insert(*name) {
                    self.error(
                        arm.span,
                        "T004",
                        format!("duplicate match arm `{ty}::{}`", arm.variant),
                    );
                }
                let bindings = arm.bindings.as_deref().unwrap_or_default();
                if bindings.len() != payload.len()
                    || (bindings.is_empty() && arm.bindings.is_some())
                {
                    self.error(arm.span, "T004", "pattern must match the variant payload");
                } else {
                    branch.depth += 1;
                    for (binding, ty) in bindings.iter().zip(payload) {
                        if branch.bindings.contains_key(binding) {
                            self.error(arm.span, "N001", format!("duplicate binding `{binding}`"));
                            continue;
                        }
                        Self::bind(
                            &mut branch,
                            binding,
                            ty.clone(),
                            false,
                            false,
                            Some(Value::new(ty.clone())),
                            arm.span,
                        );
                    }
                    branch.depth -= 1;
                }
            } else {
                self.error(
                    arm.span,
                    "T004",
                    format!("unknown variant `{ty}::{}`", arm.variant),
                );
            }
            self.merge_arm(&mut flow, arm, branch, loop_depth, None, reachable);
        }
        let missing: Vec<_> = variants
            .iter()
            .filter(|(name, _)| !seen.contains(name))
            .map(|(name, _)| format!("`{ty}::{name}`"))
            .collect();
        if !missing.is_empty() {
            self.error(
                span,
                "T004",
                format!("non-exhaustive match, missing {}", missing.join(", ")),
            );
        }
        flow
    }

    fn merge_arm(
        &mut self,
        flow: &mut Flow,
        arm: &MatchArm,
        branch: Env,
        loop_depth: usize,
        region: Option<&str>,
        reachable: bool,
    ) {
        let result = self.block(&arm.body, branch, loop_depth, region, reachable);
        self.merge(&mut flow.next, result.next, arm.span, reachable);
        self.merge(&mut flow.breaks, result.breaks, arm.span, reachable);
        self.merge(&mut flow.continues, result.continues, arm.span, reachable);
    }

    fn split_arms(
        &mut self,
        env: &Env,
        source: Option<Value>,
        arms: &[MatchArm],
        span: Span,
        loop_depth: usize,
        reachable: bool,
    ) -> Flow {
        let mut seen = BTreeSet::new();
        let mut flow = Flow::default();
        for arm in arms {
            let mut branch = env.clone();
            match (arm.variant.as_str(), arm.bindings.as_deref()) {
                ("Split", Some([left, right])) if left != right => {
                    if let Some(source) = &source {
                        // The split consumes one permission and partitions it. Both
                        // children keep the root loan, including when a range is empty.
                        branch.depth += 1;
                        for (side, name) in [left, right].into_iter().enumerate() {
                            if branch.bindings.contains_key(name) {
                                self.error(
                                    arm.span,
                                    "T004",
                                    format!("duplicate split binding `{name}`"),
                                );
                            } else {
                                let mut child = source.clone();
                                // Shared children need no new exclusion proof.
                                // Keeping their original paths lets a loop such
                                // as `rest = right` reach a finite fixed point.
                                if source.ty.is_exclusive() {
                                    child.origins = child
                                        .origins
                                        .into_iter()
                                        .map(|mut origin| {
                                            let (Origin::Local { path, .. }
                                            | Origin::Param { path, .. }) = &mut origin;
                                            path.push(PlaceKey::Partition(arm.span, side != 0));
                                            origin
                                        })
                                        .collect();
                                }
                                Self::bind(
                                    &mut branch,
                                    name,
                                    source.ty.clone(),
                                    false,
                                    false,
                                    Some(child),
                                    arm.span,
                                );
                            }
                        }
                        branch.depth -= 1;
                    }
                }
                ("OutOfBounds", None) => {}
                _ => {
                    self.error(
                        arm.span,
                        "T004",
                        "expected `.Split(left, right)` or `.OutOfBounds`",
                    );
                    continue;
                }
            }
            if !seen.insert(arm.variant.as_str()) {
                self.error(
                    arm.span,
                    "T004",
                    format!("duplicate split arm `{}`", arm.variant),
                );
            }
            if let Some(source) = &source {
                // A temporary borrow in the scrutinee may be used by both
                // children, but its lifetime ends when the arm exits. Nested
                // splits still use the region of the outermost split.
                let region = source
                    .ty
                    .lifetime()
                    .filter(|&lt| lt.starts_with("@slice:") && !env.regions.contains_key(lt));
                self.merge_arm(&mut flow, arm, branch, loop_depth, region, reachable);
            }
        }
        for variant in ["Split", "OutOfBounds"] {
            if !seen.contains(variant) {
                self.error(
                    span,
                    "T004",
                    format!("non-exhaustive split, missing `{variant}`"),
                );
            }
        }
        flow
    }

    pub(super) fn check_storage(&mut self, env: &Env, ty: &Type, depth: usize, span: Span) -> bool {
        if let Some(lifetime) = ty.lifetime() {
            if env
                .regions
                .get(lifetime)
                .is_some_and(|region| depth < *region)
            {
                self.error(span, "B001", "reference escapes its region");
                return false;
            }
        }
        true
    }

    pub(super) fn binding(&mut self, env: &Env, name: &str, span: Span) -> Option<Binding> {
        if let Some(binding) = env.bindings.get(name) {
            return Some(binding.clone());
        }
        self.error(span, "N001", format!("unknown binding `{name}`"));
        None
    }

    pub(super) fn access(
        &mut self,
        env: &Env,
        binding: &Binding,
        name: &str,
        span: Span,
        exclusive: bool,
        reachable: bool,
    ) -> bool {
        self.access_path(env, binding, name, &[], span, exclusive, reachable)
    }

    pub(super) fn check_suspension(&mut self, env: &Env, span: Span, reachable: bool) {
        if !reachable {
            return;
        }
        if env.owned_operands != 0
            || env.bindings.values().any(|binding| {
                !binding.moved
                    && self.owns_resources(&binding.ty)
                    && !self.resources_consumed(&binding.ty, &binding.moved_parts)
            })
        {
            self.error(
                span,
                "O003",
                "release or move owned resources before suspending",
            );
        }
    }

    pub(super) fn task_operand(
        &mut self,
        env: &mut Env,
        task: &Expr,
        reachable: bool,
        advance: bool,
    ) -> Option<Value> {
        match &task.kind {
            ExprKind::Copy(place) if !place.deref => {
                let binding = self.binding(env, &place.name, place.span)?;
                if advance && matches!(binding.ty, Type::Task { .. }) && reachable {
                    Self::record_task_advance(env.bindings.get_mut(&place.name).unwrap());
                }
                Some(Value::new(binding.ty))
            }
            ExprKind::Call { .. } | ExprKind::StartTask { .. } => self.expr(env, task, reachable),
            _ => {
                self.error(
                    task.span,
                    "T005",
                    "expected a task binding or direct task call",
                );
                None
            }
        }
    }

    pub(super) fn record_task_advance(binding: &mut Binding) {
        binding.task_advanced = true;
        binding.task_may_advance = true;
    }

    pub(super) fn await_fresh_task(&mut self, env: &mut Env, task: &Expr, reachable: bool) {
        if reachable {
            if let ExprKind::Copy(place) = &task.kind {
                let binding = env.bindings.get_mut(&place.name).unwrap();
                if binding.task_may_advance {
                    self.error(
                        task.span,
                        "T005",
                        "await requires a task that has never been advanced or cancelled",
                    );
                }
                Self::record_task_advance(binding);
            }
        }
    }

    pub(super) fn check_task_capability(
        &mut self,
        env: &mut Env,
        expr: &Expr,
        name: &str,
        reachable: bool,
    ) {
        let expected = plain(name);
        if let Some(value) = self.expr_expected(env, expr, reachable, Some(&expected)) {
            if value.ty != expected {
                self.error(
                    expr.span,
                    "E002",
                    format!("expected an explicit `{name}` capability"),
                );
            }
        }
    }

    pub(super) fn check_task_effects(&mut self, effects: &[impl AsRef<str>], span: Span) {
        let missing_effects: Vec<&str> = effects
            .iter()
            .map(|effect| effect.as_ref())
            .filter(|effect| {
                !self
                    .function
                    .effects
                    .iter()
                    .any(|declared| declared == effect)
            })
            .collect();
        if !missing_effects.is_empty() {
            self.error(
                span,
                "E001",
                format!(
                    "task operation requires effects({}) beyond the caller's declared effects",
                    missing_effects.join(", ")
                ),
            );
        }
    }
}
