//! Compute how often and how deeply a struct stores each type parameter.
//! Composing these summaries avoids expanding trees such as Pair[Pair[...]]
//! just to discover that their layout is too large. A phantom argument adds
//! to the type key but creates no by-value layout dependency.
use super::*;
use crate::diagnostics::{Diagnostic, Span};

pub(crate) const MAX_TYPE_DEPTH: usize = 48;
const MAX_NODES: usize = 4096;

#[derive(Clone, Copy, Debug, Default)]
struct Size {
    nodes: usize,
    depth: usize,
}

impl Size {
    const LEAF: Self = Self { nodes: 1, depth: 1 };

    fn include(&mut self, use_at: Self, child: Self) {
        self.nodes = self
            .nodes
            .saturating_add(use_at.nodes.saturating_mul(child.nodes));
        self.depth = self.depth.max(use_at.depth.saturating_add(child.depth));
    }

    fn check(self, span: Span) -> Result<(), Box<Diagnostic>> {
        if self.depth > MAX_TYPE_DEPTH || self.nodes > MAX_NODES {
            return Err(Box::new(limit_error(span)));
        }
        Ok(())
    }
}

pub(crate) fn limit_error(span: Span) -> Diagnostic {
    Diagnostic::error(
        span,
        "T002",
        format!("type or layout exceeds the limit of {MAX_TYPE_DEPTH} levels or {MAX_NODES} nodes"),
    )
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Layout {
    fixed: Size,
    parameters: BTreeMap<usize, Size>,
}

impl Layout {
    fn include(&mut self, use_at: Size, child: &Layout) {
        self.fixed.include(use_at, child.fixed);
        for (&param, &size) in &child.parameters {
            self.parameters
                .entry(param)
                .or_default()
                .include(use_at, size);
        }
    }

    fn check(&self, span: Span) -> Result<(), Box<Diagnostic>> {
        let mut size = self.fixed;
        for &use_at in self.parameters.values() {
            size.include(use_at, Size::LEAF);
        }
        size.check(span)
    }
}

struct Builder<'a> {
    functions: &'a Functions<'a>,
    layouts: Vec<Option<Layout>>,
    visiting: Vec<bool>,
}

impl Builder<'_> {
    fn declaration(
        &mut self,
        id: usize,
        span: Span,
        depth: usize,
    ) -> Result<Layout, Box<Diagnostic>> {
        if let Some(layout) = &self.layouts[id] {
            return Ok(layout.clone());
        }
        if self.visiting[id] {
            return Err(Box::new(Diagnostic::error(
                span,
                "T001",
                "structs cannot contain themselves by value",
            )));
        }
        if depth > MAX_TYPE_DEPTH {
            return Err(Box::new(limit_error(span)));
        }
        self.visiting[id] = true;
        let decl = self.functions.structs[id];
        let mut layout = Layout {
            fixed: Size::LEAF,
            ..Layout::default()
        };
        for field in &decl.fields {
            let ty = self.functions.resolve_type(decl.span.file, &field.ty);
            let child = self.field(&ty, &decl.formals, field.span, depth + 1)?;
            layout.include(Size::LEAF, &child);
            layout.check(field.span)?;
        }
        self.visiting[id] = false;
        self.layouts[id] = Some(layout.clone());
        Ok(layout)
    }

    fn field(
        &mut self,
        ty: &Type,
        formals: &[Formal],
        span: Span,
        depth: usize,
    ) -> Result<Layout, Box<Diagnostic>> {
        let mut layout = Layout {
            fixed: Size::LEAF,
            ..Layout::default()
        };
        match ty {
            Type::Plain(name) => {
                if let Some(i) = formals.iter().position(|f| f.type_name() == Some(name)) {
                    layout.fixed = Size::default();
                    layout.parameters.insert(i, Size { nodes: 1, depth: 0 });
                }
            }
            Type::Array { element, .. } => {
                layout.include(Size::LEAF, &self.field(element, formals, span, depth + 1)?);
            }
            Type::Struct { id, args, .. } => {
                let summary = self.declaration(*id, span, depth)?;
                layout.fixed = summary.fixed;
                for (param, use_at) in summary.parameters {
                    if let Some(arg) = args.get(param) {
                        layout.include(use_at, &self.field(arg, formals, span, depth + 1)?);
                    }
                }
            }
            _ => {}
        }
        Ok(layout)
    }
}

pub(crate) fn prepare_layouts(functions: &Functions<'_>) -> Result<(), Box<Diagnostic>> {
    let mut builder = Builder {
        functions,
        layouts: vec![None; functions.structs.len()],
        visiting: vec![false; functions.structs.len()],
    };
    for (id, decl) in functions.structs.iter().enumerate() {
        builder.declaration(id, decl.span, 1)?;
    }
    functions
        .layouts
        .set(builder.layouts.into_iter().map(Option::unwrap).collect())
        .expect("layouts initialized once");
    Ok(())
}

pub(crate) fn check_complexity(
    functions: &Functions<'_>,
    ty: &Type,
    types: &TypeMap<'_>,
    span: Span,
) -> Result<(), Box<Diagnostic>> {
    fn sizes(
        layouts: &[Layout],
        ty: &Type,
        types: Option<&TypeMap<'_>>,
        span: Span,
    ) -> Result<(Size, Size), Box<Diagnostic>> {
        let mut key = Size::LEAF;
        let mut layout = Size::LEAF;
        match ty {
            Type::Plain(name) => {
                if let Some(concrete) = types.and_then(|map| map.get(name.as_str())) {
                    return sizes(layouts, concrete, None, span);
                }
            }
            Type::Struct { id, args, .. } => {
                let summary = &layouts[*id];
                layout = summary.fixed;
                for (i, arg) in args.iter().enumerate() {
                    let (part, stored) = sizes(layouts, arg, types, span)?;
                    key.include(Size::LEAF, part);
                    if let Some(&use_at) = summary.parameters.get(&i) {
                        layout.include(use_at, stored);
                    }
                }
            }
            Type::Array { element, .. }
            | Type::Slice { element, .. }
            | Type::Task {
                output: element, ..
            }
            | Type::TaskStep {
                output: element, ..
            } => {
                let (part, stored) = sizes(layouts, element, types, span)?;
                key.include(Size::LEAF, part);
                layout.include(Size::LEAF, stored);
            }
            Type::Applied { args, .. }
            | Type::Own(TypeName { args, .. })
            | Type::Ref {
                target: TypeName { args, .. },
                ..
            } => {
                for arg in args {
                    key.include(Size::LEAF, sizes(layouts, arg, types, span)?.0);
                }
            }
            Type::Enum { .. } => {}
        }
        key.check(span)?;
        layout.check(span)?;
        Ok((key, layout))
    }
    sizes(
        functions.layouts.get().expect("prepared layouts"),
        ty,
        Some(types),
        span,
    )
    .map(|_| ())
}
