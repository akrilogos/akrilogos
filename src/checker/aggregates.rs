use super::*;

pub(super) fn validate_structs(
    functions: &Functions<'_>,
    options: &CheckOptions,
    diagnostics: &mut Diagnostics,
) {
    for decl in &functions.structs {
        traits::validate_formals(
            functions,
            options,
            &decl.formals,
            decl.span,
            false,
            diagnostics,
        );
        if decl
            .formals
            .iter()
            .any(|f| matches!(f, Formal::Lifetime(_)))
        {
            diagnostics.push(Diagnostic::error(
                decl.span,
                "B001",
                "struct parameters must be types",
            ));
        }
        let bounds = traits::Bounds {
            functions,
            formals: &decl.formals,
            file: decl.span.file,
        };
        if scalar(&decl.name)
            || matches!(decl.name.as_str(), "Self" | "Str" | "Native")
            || thread_entry_type(&decl.name)
            || task_capability(&decl.name)
            || options.resource_types.contains(&decl.name)
            || functions.lookup_enum(decl.span.file, &decl.name).is_some()
        {
            diagnostics.push(Diagnostic::error(
                decl.span,
                "N001",
                format!("type `{}` is already defined", decl.name),
            ));
        }
        let mut names = BTreeSet::new();
        for field in &decl.fields {
            if !names.insert(&field.name) {
                diagnostics.push(Diagnostic::error(
                    field.span,
                    "N001",
                    format!("duplicate field `{}`", field.name),
                ));
            }
            let ty = functions.resolve_type(decl.span.file, &field.ty);
            if !bounds.valid_argument(options, &ty) {
                diagnostics.push(Diagnostic::error(
                    field.span,
                    "T001",
                    format!("unsupported field type `{ty}`"),
                ));
            }
        }
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum PlaceKey {
    Field(String),
    Index(u32),
    Range(u32, u32),
    DynamicIndex,
    Partition(Span, bool),
    ThroughView(Span),
}

pub(super) fn places_overlap(left: &[PlaceKey], right: &[PlaceKey]) -> bool {
    for (left, right) in left.iter().zip(right) {
        match (left, right) {
            (PlaceKey::Field(left), PlaceKey::Field(right)) if left != right => return false,
            (PlaceKey::Index(left), PlaceKey::Index(right)) if left != right => return false,
            (PlaceKey::Range(a, b), PlaceKey::Range(c, d))
                if b <= c || d <= a || a == b || c == d =>
            {
                return false
            }
            (PlaceKey::Range(lo, hi), PlaceKey::Index(i))
            | (PlaceKey::Index(i), PlaceKey::Range(lo, hi)) => return lo <= i && i < hi,
            (
                PlaceKey::Partition(left_span, left_side),
                PlaceKey::Partition(right_span, right_side),
            ) if left_span == right_span && left_side != right_side => return false,
            // Indices after a reborrow are relative to that view. Only
            // compare them to indices measured from the very same base.
            (PlaceKey::ThroughView(_), _)
            | (_, PlaceKey::ThroughView(_))
            | (PlaceKey::Partition(..), _)
            | (_, PlaceKey::Partition(..))
                if left != right =>
            {
                return true
            }
            _ => {}
        }
    }
    true
}

fn path_is_consumed(path: &[PlaceKey], moved: &BTreeSet<Vec<PlaceKey>>) -> bool {
    moved.iter().any(|part| path.starts_with(part))
}

impl FunctionCheck<'_> {
    pub(super) fn resources_consumed(&self, ty: &Type, moved: &BTreeSet<Vec<PlaceKey>>) -> bool {
        fn check(
            checker: &FunctionCheck<'_>,
            ty: &Type,
            path: &mut Vec<PlaceKey>,
            moved: &BTreeSet<Vec<PlaceKey>>,
        ) -> bool {
            if path_is_consumed(path, moved) {
                return true;
            }
            match checker.resolve_type(ty) {
                Type::Struct { id, args, .. } => {
                    let decl = checker.functions.structs[id];
                    decl.fields
                        .iter()
                        .filter(|field| {
                            checker
                                .owns_resources(&checker.instantiated_field_type(id, &args, field))
                        })
                        .all(|field| {
                            path.push(PlaceKey::Field(field.name.clone()));
                            let field_ty = checker.instantiated_field_type(id, &args, field);
                            let consumed = check(checker, &field_ty, path, moved);
                            path.pop();
                            consumed
                        })
                }
                Type::Array { element, length } if checker.owns_resources(&element) => (0..length)
                    .all(|index| {
                        path.push(PlaceKey::Index(index));
                        let consumed = check(checker, &element, path, moved);
                        path.pop();
                        consumed
                    }),
                Type::Plain(name) => !checker
                    .type_parameter_bounds(&name)
                    .is_some_and(|bounds| !implies_copy(bounds)),
                Type::Enum { .. } | Type::Own(_) => false,
                Type::Array { .. } => true,
                _ => true,
            }
        }
        check(self, ty, &mut Vec::new(), moved)
    }

    pub(super) fn projected_type(
        &self,
        ty: &Type,
        projection: &Projection,
    ) -> Result<Type, String> {
        match projection {
            Projection::Field(name) => match self.resolve_type(ty) {
                Type::Struct { id, args, .. } => {
                    let decl = self.functions.structs[id];
                    let field = decl
                        .fields
                        .iter()
                        .find(|field| field.name == *name)
                        .ok_or_else(|| format!("unknown field `{name}` on {}", decl.name))?;
                    Ok(self.instantiated_field_type(id, &args, field))
                }
                other => Err(format!("field access requires a struct, found {other}")),
            },
            Projection::Index(_) => match self.resolve_type(ty) {
                Type::Array { element, .. } | Type::Slice { element, .. } => Ok(*element),
                other => Err(format!(
                    "indexing requires an array or slice, found {other}"
                )),
            },
        }
    }

    pub(super) fn instantiated_field_type(
        &self,
        id: usize,
        args: &[Type],
        field: &StructField,
    ) -> Type {
        self.functions.field_type(id, args, field)
    }

    pub(super) fn place_type(&self, env: &Env, place: &Place) -> Option<Type> {
        let binding = env.bindings.get(&place.name)?;
        let mut ty = if place.deref {
            let Type::Ref { target, .. } = &binding.ty else {
                return None;
            };
            self.resolve_type(&target.as_type())
        } else {
            binding.ty.clone()
        };
        for projection in &place.projections {
            ty = self.projected_type(&ty, projection).ok()?;
        }
        Some(ty)
    }

    pub(super) fn place_info(
        &mut self,
        env: &mut Env,
        place: &Place,
        reachable: bool,
    ) -> Option<(Type, Vec<PlaceKey>)> {
        let binding = self.binding(env, &place.name, place.span)?;
        let mut ty = if place.deref {
            let Type::Ref { target, .. } = &binding.ty else {
                self.error(place.span, "T001", "dereference requires a reference");
                return None;
            };
            if self.resource_type(target) {
                self.error(
                    place.span,
                    "T001",
                    "a resource reference cannot be dereferenced",
                );
                return None;
            }
            self.resolve_type(&target.as_type())
        } else {
            binding.ty.clone()
        };
        // Projecting a fixed-type field through &Pair[T] still needs the
        // layout of the entire pointee to compute its offset.
        if place.deref && !place.projections.is_empty() {
            self.inferred_types
                .projection_bases
                .insert(place.token_offset, ty.clone());
        }
        let mut path = Vec::new();
        for projection in &place.projections {
            if let Projection::Index(index) = projection {
                let expected = plain("u32");
                let guard = matches!(binding.ty, Type::Slice { .. }).then(|| Origin::Local {
                    loan: LoanId(place.span),
                    binding: place.name.clone(),
                    path: Vec::new(),
                    mutable: false,
                });
                if let Some(loan) = &guard {
                    env.operand_origins.insert(loan.clone(), place.span);
                }
                let info = self.expr_expected(env, index, reachable, Some(&expected));
                if let Some(loan) = guard {
                    env.operand_origins.remove(&loan);
                }
                self.require(&info?, &expected, index.span);
                let resolved = self.resolve_type(&ty);
                let length = match resolved {
                    Type::Array { length, .. } => Some(length),
                    Type::Slice { .. } => None,
                    other => {
                        self.error(
                            index.span,
                            "T001",
                            format!("indexing requires an array or slice, found {other}"),
                        );
                        return None;
                    }
                };
                if let Some(value) = self.functions.compile_time_value_typed(
                    self.function.span.file,
                    &self.constants,
                    &self.inferred_types.expression_types,
                    index,
                ) {
                    if let Some(length) = length.filter(|&len| value >= u64::from(len)) {
                        self.error(
                            index.span,
                            "T001",
                            format!("array index {value} is out of bounds for length {length}"),
                        );
                        return None;
                    }
                    path.push(PlaceKey::Index(value as u32));
                } else {
                    if let Some(length) = length {
                        self.inferred_types
                            .array_index_limits
                            .insert(index.id, length);
                    }
                    path.push(PlaceKey::DynamicIndex);
                }
            } else if let Projection::Field(name) = projection {
                path.push(PlaceKey::Field(name.clone()));
            }
            ty = match self.projected_type(&ty, projection) {
                Ok(ty) => ty,
                Err(message) => {
                    self.error(place.span, "T001", message);
                    return None;
                }
            };
        }
        self.inferred_types
            .place_types
            .insert(place.token_offset, ty.clone());
        Some((ty, path))
    }

    pub(super) fn is_copyable(&self, ty: &Type) -> bool {
        self.bounds().copy(&self.resolve_type(ty))
    }

    pub(super) fn owns_resources(&self, ty: &Type) -> bool {
        fn check(checker: &FunctionCheck<'_>, ty: &Type, seen: &mut BTreeSet<Type>) -> bool {
            match checker.resolve_type(ty) {
                Type::Own(_) => true,
                Type::Plain(name) => checker
                    .type_parameter_bounds(&name)
                    .is_some_and(|bounds| !implies_copy(bounds)),
                Type::Enum { id, .. } => checker.functions.enums[id].owns_resources(),
                Type::Struct { id, args, .. } => {
                    if seen.len() > 96 || !seen.insert(ty.clone()) {
                        return false;
                    }
                    let decl = checker.functions.structs[id];
                    let owns = decl.fields.iter().any(|field| {
                        check(
                            checker,
                            &checker.instantiated_field_type(id, &args, field),
                            seen,
                        )
                    });
                    seen.remove(ty);
                    owns
                }
                Type::Array { element, .. } => check(checker, &element, seen),
                Type::Applied { .. } => false,
                _ => false,
            }
        }
        check(self, ty, &mut BTreeSet::new())
    }

    pub(super) fn access_path(
        &mut self,
        env: &Env,
        binding: &Binding,
        name: &str,
        path: &[PlaceKey],
        span: Span,
        exclusive: bool,
        reachable: bool,
    ) -> bool {
        if !reachable {
            return true;
        }
        if binding.moved
            || binding
                .moved_parts
                .iter()
                .any(|moved| places_overlap(path, moved))
        {
            let rule = match binding.ty {
                ref ty if self.owns_resources(ty) => "O001",
                _ if binding.ty.is_exclusive() => "B002",
                _ => return false,
            };
            self.error(span, rule, format!("binding `{name}` has been moved"));
            return false;
        }
        self.loan_access(env, name, path, span, exclusive, reachable)
    }

    fn loan_access(
        &mut self,
        env: &Env,
        name: &str,
        path: &[PlaceKey],
        span: Span,
        exclusive: bool,
        reachable: bool,
    ) -> bool {
        if !reachable {
            return true;
        }
        let live_origins = self
            .liveness
            .before(span, &self.iterations)
            .filter_map(|(name, use_span)| Some((env.bindings.get(name)?, use_span)))
            .flat_map(|(binding, use_span)| {
                binding.origins.iter().map(move |origin| (origin, use_span))
            });
        let operands = env
            .operand_origins
            .iter()
            .map(|(origin, &span)| (origin, span));
        let mut diagnostic = None;
        for (origin, use_span) in live_origins.chain(operands) {
            let Origin::Local {
                loan: LoanId(issued_at),
                binding,
                path: loan_path,
                mutable,
            } = origin
            else {
                continue;
            };
            if binding != name || !(*mutable || exclusive) || !places_overlap(path, loan_path) {
                continue;
            }
            let diagnostic = diagnostic.get_or_insert_with(|| {
                Diagnostic::error(
                    span,
                    "B002",
                    format!("active borrow conflicts with access to `{name}`"),
                )
            });
            diagnostic.add_related(
                *issued_at,
                if *mutable {
                    "exclusive borrow starts here"
                } else {
                    "shared borrow starts here"
                },
            );
            diagnostic.add_related(use_span, "this use keeps the borrow active");
        }
        let Some(diagnostic) = diagnostic else {
            return true;
        };
        self.diagnostics.push(diagnostic);
        false
    }

    pub(super) fn assign(
        &mut self,
        env: &mut Env,
        place: &Place,
        value: Option<Value>,
        value_span: Span,
        reachable: bool,
    ) {
        let Some(binding) = self.binding(env, &place.name, place.span) else {
            return;
        };
        if place.deref {
            if !self.access(env, &binding, &place.name, place.span, true, reachable) {
                return;
            }
            if let Type::Ref {
                mutable: true,
                target,
                ..
            } = &binding.ty
            {
                let target = if place.projections.is_empty() {
                    self.resolve_type(&target.as_type())
                } else if let Some((target, _)) = self.place_info(env, place, reachable) {
                    target
                } else {
                    return;
                };
                if self.is_copyable(&target) {
                    if let Some(value) = &value {
                        self.require(value, &target, value_span);
                    }
                    return;
                }
            }
            self.error(
                place.span,
                "T001",
                "writing through a reference requires an exclusive reference to a copyable value",
            );
            return;
        }
        let Some((target_ty, path)) = self.place_info(env, place, reachable) else {
            return;
        };
        if let Type::Slice { mutable: false, .. } = self.resolve_type(&binding.ty) {
            if place
                .projections
                .iter()
                .any(|projection| matches!(projection, Projection::Index(_)))
            {
                self.error(place.span, "B002", "cannot write through a shared slice");
                return;
            }
        }
        let writable = match binding.ty {
            Type::Slice { mutable: true, .. } => !place.projections.is_empty(),
            _ => binding.mutable && !binding.ty.is_exclusive(),
        };
        if !writable {
            self.error(
                place.span,
                "T001",
                format!("binding `{}` cannot be reassigned", place.name),
            );
            return;
        }
        let moved_exactly = binding.moved_parts.contains(&path)
            || (path.is_empty()
                && (binding.moved || self.resources_consumed(&binding.ty, &binding.moved_parts)));
        let partially_moved_parent = binding
            .moved_parts
            .iter()
            .any(|moved| moved.len() < path.len() && places_overlap(moved, &path));
        if partially_moved_parent {
            self.error(
                place.span,
                "O001",
                "reinitialize the moved aggregate field before writing one of its subfields",
            );
            return;
        }
        let accessible = if moved_exactly {
            self.loan_access(env, &place.name, &path, place.span, true, reachable)
        } else {
            self.access_path(
                env,
                &binding,
                &place.name,
                &path,
                place.span,
                true,
                reachable,
            )
        };
        if !accessible {
            return;
        }
        if reachable && self.owns_resources(&target_ty) && !binding.moved && !moved_exactly {
            self.error(
                place.span,
                "O002",
                format!("place `{}` still holds a resource", place.name),
            );
            return;
        }
        if let Some(value) = value {
            if self.require(&value, &target_ty, value_span)
                && self.check_storage(env, &target_ty, binding.depth, place.span)
            {
                let binding = env.bindings.get_mut(&place.name).unwrap();
                if path.is_empty() {
                    binding.moved = false;
                    binding.moved_parts.clear();
                    binding.origins = value.origins;
                } else {
                    binding
                        .moved_parts
                        .retain(|moved| !moved.starts_with(&path) && !path.starts_with(moved));
                }
            }
        }
    }
}
