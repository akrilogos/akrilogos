use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Deserialize, Serialize)]
pub struct Span {
    pub file: usize,
    pub start: usize,
    pub end: usize,
}
impl Span {
    pub const fn new(start: usize, end: usize) -> Self {
        Self {
            file: 0,
            start,
            end,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub span: Span,
    pub code: &'static str,
    pub message: String,
    pub related: Vec<RelatedSpan>,
    pub fix: Option<FixEdit>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FixEdit {
    pub span: Span,
    pub replacement: &'static str,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct RelatedSpan {
    pub span: Span,
    pub message: &'static str,
}
impl Diagnostic {
    pub fn error(span: Span, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            span,
            code,
            message: message.into(),
            related: Vec::new(),
            fix: None,
        }
    }

    pub(crate) fn add_related(&mut self, span: Span, message: &'static str) {
        self.related.push(RelatedSpan { span, message });
    }
}
impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}-{}: {}",
            self.code, self.span.start, self.span.end, self.message
        )?;
        for related in &self.related {
            write!(
                f,
                "\n  {}-{}: {}",
                related.span.start, related.span.end, related.message
            )?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Diagnostics {
    pub items: Vec<Diagnostic>,
}
impl Diagnostics {
    pub fn push(&mut self, d: Diagnostic) {
        self.items.push(d);
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn sort(&mut self) {
        self.items.sort_by(|left, right| {
            (left.span, left.code, &left.message).cmp(&(right.span, right.code, &right.message))
        });
        self.items.dedup_by(|later, first| {
            if (later.span, later.code, &later.message) != (first.span, first.code, &first.message)
            {
                return false;
            }
            first.related.append(&mut later.related);
            first.fix = first.fix.take().or_else(|| later.fix.take());
            true
        });
        for diagnostic in &mut self.items {
            diagnostic.related.sort();
            diagnostic.related.dedup();
        }
    }

    pub fn report(&self, path: &str, source: &str) -> Value {
        self.report_sources(&[(path, source)])
    }

    pub(crate) fn report_sources(&self, sources: &[(&str, &str)]) -> Value {
        let mut diagnostics = self.clone();
        diagnostics.sort();
        let mut sorted_sources = sources.to_vec();
        sorted_sources.sort_by_key(|&(path, _)| path);
        diagnostics
            .items
            .sort_by_key(|diagnostic| sources[diagnostic.span.file].0);
        let mut digest = Sha256::new();
        if let [(_, source)] = sources {
            digest.update(source);
        } else {
            digest.update(b"akrilogos-project-v1\0");
            // The root is part of the input even if the file set is identical.
            for bytes in std::iter::once(sources[0].0)
                .chain(
                    sorted_sources
                        .into_iter()
                        .flat_map(|(path, source)| [path, source]),
                )
                .map(str::as_bytes)
            {
                digest.update((bytes.len() as u64).to_le_bytes());
                digest.update(bytes);
            }
        }
        let items: Vec<_> = diagnostics.items.iter().map(|diagnostic| {
            let mut item = json!({
                "rule_id": diagnostic.code,
                "severity": "error",
                "message": diagnostic.message,
                "primary": {"path": sources[diagnostic.span.file].0, "start": diagnostic.span.start, "end": diagnostic.span.end},
                "related": diagnostic.related.iter().map(|related| json!({
                    "path": sources[related.span.file].0,
                    "start": related.span.start,
                    "end": related.span.end,
                    "message": related.message,
                })).collect::<Vec<_>>(),
            });
            if let Some(fix) = &diagnostic.fix {
                let (path, source) = sources[fix.span.file];
                item["fix"] = json!({
                    "file_digest": format!("sha256:{:x}", Sha256::digest(source)),
                    "span": {"path": path, "start": fix.span.start, "end": fix.span.end},
                    "replacement": fix.replacement,
                });
            }
            item
        }).collect();
        json!({
            "schema_version": 1,
            "source_digest": format!("sha256:{:x}", digest.finalize()),
            "diagnostics": items,
        })
    }
}
