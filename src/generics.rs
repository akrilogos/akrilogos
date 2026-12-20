//! Type substitution is simultaneous. A replacement belongs to the caller's
//! scope and must never be rewritten using the callee's parameter names.
use crate::{ast::*, project::Functions};

impl Formal {
    pub(crate) fn type_name(&self) -> Option<&str> {
        match self {
            Self::Type { name, .. } => Some(name),
            Self::Lifetime(_) => None,
        }
    }
}

pub(crate) fn bounds_of<'a>(formals: &'a [Formal], parameter: &str) -> Option<&'a [String]> {
    formals.iter().find_map(|formal| match formal {
        Formal::Type { name, bounds } if name == parameter => Some(bounds.as_slice()),
        _ => None,
    })
}

pub(crate) fn numeric_bound(bound: &str) -> bool {
    matches!(bound, "Numeric" | "Integer" | "Float")
}

pub(crate) fn implies_copy(bounds: &[String]) -> bool {
    bounds
        .iter()
        .any(|b| matches!(b.as_str(), "Copy" | "Scalar") || numeric_bound(b))
}

impl Type {
    pub(crate) fn replace_types(&self, replacement: &impl Fn(&str) -> Option<Type>) -> Type {
        let nested = |ty: &Self| ty.replace_types(replacement);
        let target = |name: &TypeName| {
            if name.nominal.is_none() && name.args.is_empty() {
                if let Some(actual) = replacement(&name.name).and_then(|t| match t {
                    Type::Own(resource) => Some(resource),
                    other => other.as_name(),
                }) {
                    return actual;
                }
            }
            TypeName {
                name: name.name.clone(),
                nominal: name.nominal,
                args: name.args.iter().map(nested).collect(),
            }
        };
        match self {
            Type::Plain(name) => replacement(name).unwrap_or_else(|| self.clone()),
            Type::Struct { id, name, args } => Type::Struct {
                id: *id,
                name: name.clone(),
                args: args.iter().map(nested).collect(),
            },
            Type::Applied { name, args } => Type::Applied {
                name: name.clone(),
                args: args.iter().map(nested).collect(),
            },
            Type::Array { element, length } => Type::Array {
                element: Box::new(nested(element)),
                length: *length,
            },
            Type::Own(name) => Type::Own(target(name)),
            Type::Ref {
                lifetime,
                mutable,
                target: name,
            } => Type::Ref {
                lifetime: lifetime.clone(),
                mutable: *mutable,
                target: target(name),
            },
            Type::Slice {
                lifetime,
                mutable,
                element,
            } => Type::Slice {
                lifetime: lifetime.clone(),
                mutable: *mutable,
                element: Box::new(nested(element)),
            },
            Type::TaskStep { kind, output } => Type::TaskStep {
                kind: kind.clone(),
                output: Box::new(nested(output)),
            },
            Type::Task {
                kind,
                output,
                effects,
            } => Type::Task {
                kind: kind.clone(),
                output: Box::new(nested(output)),
                effects: effects.clone(),
            },
            Type::Enum { .. } => self.clone(),
        }
    }
}

impl Functions<'_> {
    pub(crate) fn field_type(&self, id: usize, args: &[Type], field: &StructField) -> Type {
        let decl = self.structs[id];
        self.resolve_type(decl.span.file, &field.ty)
            .replace_types(&|name| {
                let index = decl
                    .formals
                    .iter()
                    .position(|f| f.type_name() == Some(name))?;
                args.get(index).cloned()
            })
    }
}

impl Type {
    fn contains_parameter(&self, parameter: &str) -> bool {
        match self {
            Type::Plain(name) => name == parameter,
            Type::Own(TypeName { args, .. })
            | Type::Struct { args, .. }
            | Type::Applied { args, .. } => args.iter().any(|t| t.contains_parameter(parameter)),
            Type::Array { element, .. }
            | Type::Slice { element, .. }
            | Type::Task {
                output: element, ..
            }
            | Type::TaskStep {
                output: element, ..
            } => element.contains_parameter(parameter),
            Type::Ref { target, .. } => {
                target.name == parameter
                    || target.args.iter().any(|t| t.contains_parameter(parameter))
            }
            Type::Enum { .. } => false,
        }
    }

    fn uses_parameter(&self, parameter: &str) -> bool {
        match self {
            Type::Plain(name) => name == parameter,
            Type::Struct { args, .. } | Type::Applied { args, .. } => {
                args.iter().any(|t| t.uses_parameter(parameter))
            }
            Type::Array { element, .. } | Type::Slice { element, .. } => {
                element.uses_parameter(parameter)
            }
            Type::Task { output, .. } | Type::TaskStep { output, .. } => {
                output.uses_parameter(parameter)
            }
            // References and opaque handles have one pointer representation.
            // Dereferences are accounted for via the checked place types.
            Type::Own(_) | Type::Ref { .. } | Type::Enum { .. } => false,
        }
    }
}

/// Propagate representation requirements backwards through generic calls.
/// Cycles converge because a type parameter can only be marked once.
pub(crate) fn runtime_parameters(
    functions: &Functions<'_>,
    info: &mut [crate::checker::InferredTypes],
) {
    let mut edges = Vec::new();
    for (index, (f, checked)) in functions
        .definitions
        .iter()
        .zip(info.iter_mut())
        .enumerate()
    {
        for parameter in f.formals.iter().filter_map(Formal::type_name) {
            if f.trait_method.is_some()
                || f.params.iter().any(|p| p.ty.uses_parameter(parameter))
                || f.result.uses_parameter(parameter)
                || checked
                    .expression_types
                    .values()
                    .chain(checked.place_types.values())
                    .chain(checked.projection_bases.values())
                    .any(|t| t.uses_parameter(parameter))
            {
                checked.runtime_parameters.insert(parameter.to_owned());
            }
        }
        for (&offset, (module, name)) in &checked.generic_callees {
            let file = functions
                .file_for_key(module)
                .expect("checked generic module");
            let target = functions
                .lookup_function(file, name)
                .expect("checked generic callee");
            edges.push((index, offset, target));
        }
    }
    loop {
        let mut changed = false;
        for &(caller, offset, target) in &edges {
            let params = &functions.definitions[caller].formals;
            for name in params.iter().filter_map(Formal::type_name) {
                if info[caller].runtime_parameters.contains(name) {
                    continue;
                }
                let required = functions.definitions[target]
                    .formals
                    .iter()
                    .filter_map(Formal::type_name)
                    .zip(&info[caller].calls[&offset])
                    .any(|(param, ty)| {
                        info[target].runtime_parameters.contains(param)
                            && ty.contains_parameter(name)
                    });
                if required {
                    changed |= info[caller].runtime_parameters.insert(name.to_owned());
                }
            }
        }
        if !changed {
            break;
        }
    }
    // The callee's erasure policy is part of each generated caller's cache key.
    for (caller, offset, target) in edges {
        let params = info[target].runtime_parameters.clone();
        info[caller].callee_parameters.insert(offset, params);
    }
}

mod instances;
mod layout;
pub(crate) use instances::check_instances;
pub(crate) use layout::{check_complexity, limit_error, prepare_layouts, Layout, MAX_TYPE_DEPTH};

use crate::checker::InferredTypes;
use std::{borrow::Cow, collections::BTreeMap};

pub(crate) const MAX_INSTANCES: usize = 1024;
pub(crate) type TypeMap<'a> = BTreeMap<&'a str, Type>;

pub(crate) fn specialize(types: &TypeMap<'_>, ty: &Type) -> Type {
    ty.replace_types(&|name| types.get(name).cloned())
}

// Constant evaluation needs concrete operand widths even for expressions such
// as comparisons whose result type is always bool. Only scalar entries change.
pub(crate) fn constant_types<'a>(
    types: &TypeMap<'_>,
    info: &'a InferredTypes,
) -> Cow<'a, BTreeMap<usize, Type>> {
    if types.is_empty() {
        return Cow::Borrowed(&info.expression_types);
    }
    Cow::Owned(
        info.expression_types
            .iter()
            .filter_map(|(&id, ty)| {
                let Type::Plain(name) = ty else {
                    return None;
                };
                Some((id, types.get(name.as_str()).unwrap_or(ty).clone()))
            })
            .collect(),
    )
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Instance {
    pub function: usize,
    pub types: Vec<Type>,
    pub constants: Vec<u64>,
}

impl Instance {
    pub fn type_map<'a>(&self, function: &'a Function, info: &InferredTypes) -> TypeMap<'a> {
        function
            .formals
            .iter()
            .filter_map(Formal::type_name)
            .filter(|p| info.runtime_parameters.contains(*p))
            .zip(self.types.iter().cloned())
            .collect()
    }

    pub fn constant_map<'a>(&self, function: &'a Function) -> BTreeMap<&'a str, u64> {
        function
            .params
            .iter()
            .filter(|p| p.comptime)
            .map(|p| p.name.as_str())
            .zip(self.constants.iter().copied())
            .collect()
    }
}

pub(crate) struct Target<'a> {
    pub index: usize,
    pub arguments: TypeMap<'a>,
    pub runtime_types: Vec<Type>,
}

// Resolve an obligation before erasing parameters. Both the checker and
// lowering must select exactly the same method and the same instance key.
pub(crate) fn resolve_call<'a>(
    functions: &'a Functions<'a>,
    info: &[InferredTypes],
    index: usize,
    arguments: &[Type],
    caller: &TypeMap<'_>,
) -> Option<Target<'a>> {
    let signature = functions.definitions[index];
    let mut concrete = arguments.iter().map(|ty| specialize(caller, ty));
    let (index, types) = if let Some((trait_name, method_name)) = &signature.trait_method {
        let actual = concrete.next()?;
        let trait_id = functions.find_trait(signature.span.file, trait_name)?;
        let solver = crate::checker::traits::Bounds {
            functions,
            file: signature.span.file,
            formals: &[],
        };
        let selected = solver.select(trait_id, &actual, &mut Vec::new())?;
        let decl = selected.implementation;
        let method = decl.methods.iter().find(|m| &m.name == method_name)?;
        let index = functions.find(decl.span.file, &method.function_name)?;
        let args = decl
            .formals
            .iter()
            .filter_map(Formal::type_name)
            .map(|name| selected.arguments[name].clone())
            .chain(concrete)
            .collect::<Vec<_>>();
        (index, args)
    } else {
        (index, concrete.collect())
    };
    let params = || {
        functions.definitions[index]
            .formals
            .iter()
            .filter_map(Formal::type_name)
    };
    let arguments: TypeMap<'_> = params().zip(types).collect();
    let runtime_types = params()
        .filter(|p| info[index].runtime_parameters.contains(*p))
        .map(|name| arguments[name].clone())
        .collect();
    Some(Target {
        index,
        arguments,
        runtime_types,
    })
}
