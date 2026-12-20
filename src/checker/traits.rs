//! Trait obligations are resolved in the module that declared the bound.
//! A generic body sees only the promises made by its own parameters.
use super::*;

pub(super) fn builtin(name: &str) -> bool {
    matches!(name, "Copy" | "Scalar")
        || numeric_bound(name)
        || Capability::from_bound(name).is_some()
}

pub(super) fn validate_formals(
    functions: &Functions<'_>,
    options: &CheckOptions,
    formals: &[Formal],
    span: Span,
    signature: bool,
    diagnostics: &mut Diagnostics,
) {
    let mut types = BTreeSet::new();
    let mut lifetimes = BTreeSet::new();
    for (i, formal) in formals.iter().enumerate() {
        let Formal::Type { name, bounds } = formal else {
            if let Formal::Lifetime(name) = formal {
                if !lifetimes.insert(name) {
                    diagnostics.push(Diagnostic::error(
                        span,
                        "N001",
                        format!("duplicate lifetime `'{name}`"),
                    ));
                }
            }
            continue;
        };
        if scalar(name)
            || matches!(name.as_str(), "unit" | "Str" | "Native")
            || name == "Self" && !(signature && i == 0)
            || thread_entry_type(name)
            || task_capability(name)
            || options.resource_types.contains(name)
            || functions.find_enum(span.file, name).is_some()
            || functions.find_struct(span.file, name).is_some()
            || !types.insert(name)
        {
            diagnostics.push(Diagnostic::error(
                span,
                "N001",
                format!("duplicate or reserved type parameter `{name}`"),
            ));
        }
        let mut seen = BTreeSet::new();
        for bound in bounds {
            if !builtin(bound) && functions.find_trait(span.file, bound).is_none() {
                diagnostics.push(Diagnostic::error(
                    span,
                    "T001",
                    format!("unknown generic bound `{bound}`"),
                ));
            }
            if !seen.insert(bound.as_str()) {
                diagnostics.push(Diagnostic::error(
                    span,
                    "T001",
                    format!("duplicate bound `{bound}` on `{name}`"),
                ));
            }
        }
        if seen.contains("Integer") && seen.contains("Float") {
            diagnostics.push(Diagnostic::error(
                span,
                "T001",
                format!("incompatible Integer and Float bounds on `{name}`"),
            ));
        }
    }
}

pub(crate) struct Bounds<'a> {
    pub functions: &'a Functions<'a>,
    pub formals: &'a [Formal],
    pub file: usize,
}

pub(crate) struct Selection<'a> {
    pub implementation: &'a TraitImpl,
    pub arguments: BTreeMap<String, Type>,
}

impl<'a> Bounds<'a> {
    pub(super) fn copy(&self, ty: &Type) -> bool {
        fn check(env: &Bounds<'_>, ty: &Type, depth: usize) -> bool {
            if depth > 96 {
                return false;
            }
            match ty {
                Type::Plain(name) => {
                    matches!(name.as_str(), "unit" | "Str")
                        || scalar(name)
                        || bounds_of(env.formals, name).is_some_and(implies_copy)
                        || thread_entry_type(name)
                        || task_capability(name)
                }
                Type::Struct { id, args, .. } => {
                    let decl = env.functions.structs[*id];
                    args.len() == decl.formals.len()
                        && decl
                            .fields
                            .iter()
                            .all(|f| check(env, &env.functions.field_type(*id, args, f), depth + 1))
                }
                Type::Enum { id, .. } => !env.functions.enums[*id].owns_resources(),
                Type::Array { element, .. } => check(env, element, depth + 1),
                Type::Ref { mutable, .. } | Type::Slice { mutable, .. } => !mutable,
                Type::TaskStep { kind, output } => {
                    check(env, output, depth + 1)
                        && !matches!(kind, TaskStepKind::Coroutine(item) if !task_scalar(item))
                }
                Type::Own(_) | Type::Applied { .. } | Type::Task { .. } => false,
            }
        }
        check(self, ty, 0)
    }

    pub(super) fn check(&self, file: usize, bound: &str, ty: &Type) -> Result<(), String> {
        self.prove(file, bound, ty, &mut Vec::new())
    }

    fn prove(
        &self,
        file: usize,
        bound: &str,
        ty: &Type,
        stack: &mut Vec<(usize, Type)>,
    ) -> Result<(), String> {
        let failure = || format!("type `{ty}` does not satisfy {bound}");
        if let Some(capability) = Capability::from_bound(bound) {
            return capability.check(self, ty);
        }
        if bound == "Copy" {
            return self.copy(ty).then_some(()).ok_or_else(failure);
        }
        if bound == "Scalar" {
            return matches!(ty, Type::Plain(name) if name == "unit" || scalar(name)
                || bounds_of(self.formals, name).is_some_and(|bounds|
                    bounds.iter().any(|b| b == "Scalar" || numeric_bound(b))))
            .then_some(())
            .ok_or_else(failure);
        }
        if numeric_bound(bound) {
            if let Type::Plain(name) = ty {
                if (bound != "Float" && INTEGER_TYPES.contains(&name.as_str()))
                    || (bound != "Integer" && FLOAT_TYPES.contains(&name.as_str()))
                    || bounds_of(self.formals, name).is_some_and(|bounds| {
                        bounds
                            .iter()
                            .any(|b| b == bound || bound == "Numeric" && numeric_bound(b))
                    })
                {
                    return Ok(());
                }
            }
            return Err(failure());
        }
        let id = self.functions.find_trait(file, bound).ok_or_else(failure)?;
        if let Type::Plain(name) = ty {
            if bounds_of(self.formals, name).is_some_and(|bounds| {
                bounds
                    .iter()
                    .any(|b| self.functions.find_trait(self.file, b) == Some(id))
            }) {
                return Ok(());
            }
        }
        self.select(id, ty, stack).map(|_| ()).ok_or_else(failure)
    }

    // Use exactly the same match and bound proof in the checker and the backend.
    // Implementations are coherent before either pass consumes a selection.
    pub(crate) fn select(
        &self,
        id: usize,
        ty: &Type,
        stack: &mut Vec<(usize, Type)>,
    ) -> Option<Selection<'a>> {
        if stack.len() >= 64 || stack.iter().any(|(t, v)| *t == id && v == ty) {
            return None;
        }
        stack.push((id, ty.clone()));
        let result = self
            .functions
            .trait_impls
            .iter()
            .find_map(|&(implementation, file)| {
                if self
                    .functions
                    .lookup_trait(file, &implementation.trait_name)
                    != Some(id)
                {
                    return None;
                }
                let pattern = self.functions.resolve_type(file, &implementation.for_type);
                let mut arguments = BTreeMap::new();
                if !matches_impl(&pattern, ty, &implementation.formals, &mut arguments) {
                    return None;
                }
                for formal in &implementation.formals {
                    let Formal::Type { name, bounds } = formal else {
                        return None;
                    };
                    for bound in bounds {
                        self.prove(file, bound, arguments.get(name)?, stack).ok()?;
                    }
                }
                Some(Selection {
                    implementation,
                    arguments,
                })
            });
        stack.pop();
        result
    }

    pub(super) fn valid_argument(&self, options: &CheckOptions, ty: &Type) -> bool {
        match ty {
            Type::Plain(name) => {
                scalar(name)
                    || matches!(name.as_str(), "Str" | "unit")
                    || bounds_of(self.formals, name).is_some()
            }
            Type::Enum { .. } => true,
            Type::Array { element, .. } => self.valid_argument(options, element),
            Type::Own(name) => resource_type(options, name, |arg| {
                scalar(arg)
                    || arg == "unit"
                    || bounds_of(self.formals, arg).is_some_and(implies_copy)
            }),
            Type::Struct { id, args, .. } => {
                let decl = self.functions.structs[*id];
                args.len() == decl.formals.len()
                    && decl.formals.iter().zip(args).all(|(formal, ty)| {
                        let Formal::Type { bounds, .. } = formal else {
                            return false;
                        };
                        self.valid_argument(options, ty)
                            && bounds
                                .iter()
                                .all(|bound| self.check(decl.span.file, bound, ty).is_ok())
                    })
            }
            _ => false,
        }
    }
}

fn matches_impl(
    pattern: &Type,
    actual: &Type,
    formals: &[Formal],
    args: &mut BTreeMap<String, Type>,
) -> bool {
    match (pattern, actual) {
        (Type::Own(p), Type::Own(a)) if p.name != "Native" => {
            p.name == a.name
                && p.args.len() == a.args.len()
                && p.args
                    .iter()
                    .zip(&a.args)
                    .all(|(p, a)| matches_impl(p, a, formals, args))
        }
        (Type::Plain(name), _) if bounds_of(formals, name).is_some() => {
            args.entry(name.clone()).or_insert_with(|| actual.clone()) == actual
        }
        (
            Type::Struct { id, args: p, .. },
            Type::Struct {
                id: other, args: a, ..
            },
        ) => {
            id == other
                && p.len() == a.len()
                && p.iter()
                    .zip(a)
                    .all(|(p, a)| matches_impl(p, a, formals, args))
        }
        (
            Type::Array {
                element: p,
                length: n,
            },
            Type::Array {
                element: a,
                length: m,
            },
        ) => n == m && matches_impl(p, a, formals, args),
        _ => pattern == actual,
    }
}

// Unify two implementation heads after giving each parameter a private name.
// Repeated parameters must have the same solution. The occurs check rules
// out infinite trees such as X = Pair[X, X].
fn overlap(left: &Type, a: &[Formal], right: &Type, b: &[Formal]) -> bool {
    fn root<'a>(mut ty: &'a Type, subst: &'a BTreeMap<String, Type>) -> &'a Type {
        while let Type::Plain(name) = ty {
            let Some(next) = subst.get(name) else { break };
            ty = next;
        }
        ty
    }
    fn occurs(var: &str, ty: &Type, subst: &BTreeMap<String, Type>) -> bool {
        match root(ty, subst) {
            Type::Plain(name) => name == var,
            Type::Struct { args, .. } | Type::Own(TypeName { args, .. }) => {
                args.iter().any(|t| occurs(var, t, subst))
            }
            Type::Array { element, .. } => occurs(var, element, subst),
            _ => false,
        }
    }
    fn unify(a: &Type, b: &Type, subst: &mut BTreeMap<String, Type>) -> bool {
        let a = root(a, subst).clone();
        let b = root(b, subst).clone();
        if a == b {
            return true;
        }
        for (candidate, other) in [(&a, &b), (&b, &a)] {
            if let Type::Plain(name) = candidate {
                if name.starts_with('$') {
                    if occurs(name, other, subst) {
                        return false;
                    }
                    subst.insert(name.clone(), other.clone());
                    return true;
                }
            }
        }
        match (a, b) {
            (Type::Own(a), Type::Own(b)) => {
                a.name == b.name
                    && a.args.len() == b.args.len()
                    && a.args.iter().zip(&b.args).all(|(p, a)| unify(p, a, subst))
            }
            (
                Type::Struct { id, args, .. },
                Type::Struct {
                    id: other,
                    args: rhs,
                    ..
                },
            ) => {
                id == other
                    && args.len() == rhs.len()
                    && args.iter().zip(&rhs).all(|(p, a)| unify(p, a, subst))
            }
            (
                Type::Array {
                    element: p,
                    length: n,
                },
                Type::Array {
                    element: a,
                    length: m,
                },
            ) => n == m && unify(&p, &a, subst),
            _ => false,
        }
    }
    let left = left.replace_types(&|name| bounds_of(a, name).map(|_| plain(&format!("$a{name}"))));
    let right =
        right.replace_types(&|name| bounds_of(b, name).map(|_| plain(&format!("$b{name}"))));
    let mut subst = BTreeMap::new();
    if !unify(&left, &right, &mut subst) {
        return false;
    }
    // Intersect the closed sets of scalar types after unifying the heads.
    let mut numeric = BTreeMap::new();
    for (side, formals) in [("a", a), ("b", b)] {
        for formal in formals {
            let Formal::Type { name, bounds } = formal else {
                continue;
            };
            let var = plain(&format!("${side}{name}"));
            for bound in bounds.iter().filter(|b| numeric_bound(b) || *b == "Scalar") {
                let mask = match bound.as_str() {
                    "Integer" => 1,
                    "Float" => 2,
                    "Scalar" => 7,
                    _ => 3,
                };
                let Type::Plain(actual) = root(&var, &subst) else {
                    return false;
                };
                let possible = if actual.starts_with('$') {
                    7
                } else if matches!(actual.as_str(), "unit" | "bool") {
                    4
                } else if INTEGER_TYPES.contains(&actual.as_str()) {
                    1
                } else if FLOAT_TYPES.contains(&actual.as_str()) {
                    2
                } else {
                    0
                };
                let entry = numeric.entry(actual.clone()).or_insert(possible);
                *entry &= mask;
                if *entry == 0 {
                    return false;
                }
            }
        }
    }
    true
}

fn signature_matches(
    functions: &Functions<'_>,
    required: &Function,
    implementation: &Function,
    target: &Type,
    impl_count: usize,
) -> bool {
    if implementation.kind != required.kind
        || implementation.abi != Abi::Akrilogos
        || implementation.body.is_none()
        || implementation.effects != required.effects
        || implementation.params.len() != required.params.len()
        || implementation.formals.len() != impl_count + required.formals.len() - 1
    {
        return false;
    }
    let mut types = TypeArguments::from([("Self".into(), Some((target.clone(), required.span)))]);
    let mut lifetimes = BTreeMap::new();
    let bounds = |file, names: &[String]| {
        names
            .iter()
            .map(|b| (b.clone(), functions.find_trait(file, b)))
            .collect::<BTreeSet<_>>()
    };
    for (left, right) in required
        .formals
        .iter()
        .skip(1)
        .zip(implementation.formals.iter().skip(impl_count))
    {
        match (left, right) {
            (Formal::Lifetime(a), Formal::Lifetime(b)) => {
                lifetimes.insert(a.as_str(), b.as_str());
            }
            (Formal::Type { name: a, bounds: x }, Formal::Type { name: b, bounds: y })
                if bounds(required.span.file, x) == bounds(implementation.span.file, y) =>
            {
                types.insert(a.clone(), Some((plain(b), required.span)));
            }
            _ => return false,
        }
    }
    for (left, right) in required.params.iter().zip(&implementation.params) {
        if let (Some(a), Some(b)) = (left.ty.lifetime(), right.ty.lifetime()) {
            if a.starts_with("@param:") && b.starts_with("@param:") {
                lifetimes.insert(a, b);
            }
        }
    }
    let equal = |a: &Type, b: &Type| {
        let expected = substitute(
            &functions.resolve_type(required.span.file, a),
            &types,
            &lifetimes,
        );
        expected == functions.resolve_type(implementation.span.file, b)
    };
    let origins = |f: &Function| {
        f.origins
            .iter()
            .map(|name| f.params.iter().position(|p| &p.name == name))
            .collect::<Vec<_>>()
    };
    equal(&required.result, &implementation.result)
        && origins(required) == origins(implementation)
        && required
            .params
            .iter()
            .zip(&implementation.params)
            .all(|(p, q)| p.comptime == q.comptime && equal(&p.ty, &q.ty))
}

pub(super) fn validate_trait_impls(
    functions: &Functions<'_>,
    options: &CheckOptions,
    diagnostics: &mut Diagnostics,
) {
    for decl in &functions.traits {
        if builtin(&decl.name)
            || scalar(&decl.name)
            || matches!(decl.name.as_str(), "Self" | "Str" | "Native")
            || functions.find_enum(decl.span.file, &decl.name).is_some()
            || functions.find_struct(decl.span.file, &decl.name).is_some()
        {
            diagnostics.push(Diagnostic::error(
                decl.span,
                "N001",
                format!("reserved or ambiguous trait name `{}`", decl.name),
            ));
        }
        let mut methods = BTreeSet::new();
        for method in &decl.methods {
            if !methods.insert(&method.name) {
                diagnostics.push(Diagnostic::error(
                    method.span,
                    "N001",
                    format!("duplicate trait method `{}`", method.name),
                ));
            }
        }
    }
    let mut heads: Vec<(usize, Type, &TraitImpl)> = Vec::new();
    for &(implementation, file) in &functions.trait_impls {
        let name = &implementation.trait_name;
        let span = implementation.span;
        let Some(id) = functions.find_trait(file, name) else {
            diagnostics.push(Diagnostic::error(
                span,
                "N001",
                format!("unknown trait `{name}`"),
            ));
            continue;
        };
        let declaration = functions.traits[id];
        let formals = &implementation.formals;
        validate_formals(functions, options, formals, span, false, diagnostics);
        let target = functions.resolve_type(file, &implementation.for_type);
        let env = Bounds {
            functions,
            formals,
            file,
        };
        if !env.valid_argument(options, &target) {
            diagnostics.push(Diagnostic::error(
                span,
                "T001",
                format!("invalid implementation target `{target}`"),
            ));
            continue;
        }
        let mut used = BTreeMap::new();
        matches_impl(&target, &target, formals, &mut used);
        for formal in formals {
            if !formal
                .type_name()
                .is_some_and(|param| used.contains_key(param))
            {
                diagnostics.push(Diagnostic::error(
                    span,
                    "T001",
                    "implementation parameters must be type parameters determined by the target",
                ));
            }
        }
        for (other, head, prior) in &heads {
            if *other == id && overlap(head, &prior.formals, &target, formals) {
                let mut d = Diagnostic::error(
                    span,
                    "T001",
                    format!("overlapping implementations of `{name}` for `{target}`"),
                );
                d.add_related(prior.span, "conflicting implementation declared here");
                diagnostics.push(d);
            }
        }
        for required in &declaration.methods {
            if !implementation
                .methods
                .iter()
                .any(|m| m.name == required.name)
            {
                let mut d = Diagnostic::error(
                    span,
                    "T001",
                    format!("missing method `{name}::{}`", required.name),
                );
                d.add_related(required.span, "required by this declaration");
                diagnostics.push(d);
            }
        }
        for method in &implementation.methods {
            let Some(required) = declaration.methods.iter().find(|m| m.name == method.name) else {
                diagnostics.push(Diagnostic::error(
                    method.span,
                    "T001",
                    format!("trait `{name}` has no method `{}`", method.name),
                ));
                continue;
            };
            let Some(index) = functions.lookup_function(file, &method.function_name) else {
                continue;
            };
            if !signature_matches(
                functions,
                &required.signature,
                functions.definitions[index],
                &target,
                formals.len(),
            ) {
                let mut d = Diagnostic::error(
                    method.span,
                    "T001",
                    format!(
                        "signature of `{name}::{}` does not match the trait",
                        method.name
                    ),
                );
                d.add_related(required.span, "required signature declared here");
                diagnostics.push(d);
            }
        }
        heads.push((id, target, implementation));
    }
}
