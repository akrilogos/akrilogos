use std::collections::BTreeSet;

use crate::{
    ast::*,
    diagnostics::{Diagnostic, Diagnostics, FixEdit, Span},
    incremental::{function_key, Key},
    lexer::{integer_value, Token, TokenKind},
};

pub struct Parser<'a> {
    tokens: Vec<Token>,
    pos: usize,
    function_start: usize,
    unroll_product: usize,
    in_task: bool,
    diagnostics: &'a mut Diagnostics,
    needs_std_bytes: bool,
    format: Option<&'a mut FormatHints>,
}

#[derive(Default)]
pub(crate) struct FormatHints {
    pub multiline_lists: BTreeSet<usize>,
    pub groups: BTreeSet<usize>,
    pub awaits: BTreeSet<usize>,
    pub task_declarations: BTreeSet<usize>,
    pub expression_braces: BTreeSet<usize>,
}

impl<'a> Parser<'a> {
    pub fn new(tokens: Vec<Token>, diagnostics: &'a mut Diagnostics) -> Self {
        Self {
            tokens,
            pos: 0,
            function_start: 0,
            unroll_product: 1,
            in_task: false,
            diagnostics,
            needs_std_bytes: false,
            format: None,
        }
    }

    pub(crate) fn with_format_hints(mut self, format: &'a mut FormatHints) -> Self {
        self.format = Some(format);
        self
    }

    fn peek(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }
    fn span(&self) -> Span {
        self.tokens[self.pos].span
    }
    fn bump(&mut self) -> &mut TokenKind {
        let kind = &mut self.tokens[self.pos].kind;
        if *kind != TokenKind::Eof {
            self.pos += 1;
        }
        kind
    }

    fn take_kind(&mut self) -> TokenKind {
        // Consumed tokens still supply spans to since().
        std::mem::replace(self.bump(), TokenKind::Invalid)
    }

    fn since(&self, start: Span) -> Span {
        Span {
            end: self.tokens[self.pos - 1].span.end,
            ..start
        }
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        if *self.peek() != kind {
            return false;
        }
        self.bump();
        true
    }

    fn error<T>(&mut self, message: impl Into<String>) -> Option<T> {
        if *self.peek() != TokenKind::Invalid {
            self.diagnostics
                .push(Diagnostic::error(self.span(), "S001", message));
        }
        None
    }

    fn expect(&mut self, kind: TokenKind, text: &str) -> Option<()> {
        if self.eat(kind) {
            Some(())
        } else {
            self.error(format!("expected {text}"))
        }
    }

    fn at_word(&self, offset: usize, word: &str) -> bool {
        matches!(self.tokens.get(self.pos + offset), Some(Token { kind: TokenKind::Ident(name), .. }) if name == word)
    }

    fn eat_word(&mut self, word: &str) -> bool {
        if self.at_word(0, word) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn symbol(&mut self, symbol: char) -> Option<()> {
        if self.eat(TokenKind::Symbol(symbol)) {
            Some(())
        } else {
            self.error(format!("expected `{symbol}`"))
        }
    }

    fn ident(&mut self) -> Option<String> {
        if !matches!(self.peek(), TokenKind::Ident(_)) {
            return self.error("expected identifier");
        }
        let TokenKind::Ident(name) = self.take_kind() else {
            unreachable!()
        };
        Some(name)
    }

    fn lifetime(&mut self) -> Option<String> {
        if !matches!(self.peek(), TokenKind::Lifetime(_)) {
            return self.error("expected lifetime");
        }
        let TokenKind::Lifetime(name) = self.take_kind() else {
            unreachable!()
        };
        Some(name)
    }

    fn list<T>(
        &mut self,
        end: char,
        allow_empty: bool,
        mut item: impl FnMut(&mut Self) -> Option<T>,
    ) -> Option<Vec<T>> {
        let open = self.tokens[self.pos - 1].span.start;
        let mut values = Vec::new();
        if allow_empty && self.eat(TokenKind::Symbol(end)) {
            return Some(values);
        }
        loop {
            values.push(item(self)?);
            if !self.eat(TokenKind::Symbol(',')) {
                break;
            }
            if self.eat(TokenKind::Symbol(end)) {
                if let Some(format) = &mut self.format {
                    format.multiline_lists.insert(open);
                }
                return Some(values);
            }
        }
        self.symbol(end)?;
        Some(values)
    }

    pub fn parse_program(&mut self) -> Program {
        self.parse_program_with_keys(None)
    }

    pub(crate) fn parse_program_with_keys(
        &mut self,
        mut keys: Option<(&str, &mut Vec<Option<Key>>)>,
    ) -> Program {
        let mut program = Program {
            functions: Vec::new(),
            enums: Vec::new(),
            modules: Vec::new(),
            imports: Vec::new(),
            needs_std_bytes: false,
        };
        while *self.peek() != TokenKind::Eof {
            let position = self.pos;
            self.function_start = position;
            let start = self.span();
            let public = self.eat(TokenKind::Keyword("pub"));
            let parsed = match self.peek() {
                TokenKind::Keyword("mod") => self
                    .module(start, public)
                    .map(|module| program.modules.push(module)),
                TokenKind::Keyword("use") if !public => self
                    .import(start)
                    .map(|import| program.imports.push(import)),
                TokenKind::Keyword("enum") => self
                    .enum_decl(start, public)
                    .map(|decl| program.enums.push(decl)),
                _ => {
                    if self.at_word(0, "async") || self.at_word(0, "coroutine") {
                        let modifier = self.span().start;
                        if let Some(format) = &mut self.format {
                            format.task_declarations.insert(modifier);
                        }
                    }
                    self.function(start, public).map(|function| {
                        if let Some((source, keys)) = keys.as_mut() {
                            keys.push(function_key(self.tokens[position..self.pos].iter().map(
                                |token| &source.as_bytes()[token.span.start..token.span.end],
                            )));
                        }
                        program.functions.push(function);
                    })
                }
            };
            if parsed.is_none() {
                if self.pos == position {
                    self.bump();
                }
                while !self.at_declaration() {
                    self.bump();
                }
            }
        }
        program.needs_std_bytes = self.needs_std_bytes;
        program
    }

    fn at_declaration(&self) -> bool {
        matches!(
            self.peek(),
            TokenKind::Eof | TokenKind::Keyword("fn" | "enum" | "extern" | "pub" | "mod" | "use")
        ) || ((self.at_word(0, "async") || self.at_word(0, "coroutine"))
            && self.tokens[self.pos + 1].kind == TokenKind::Keyword("fn"))
    }

    fn enum_decl(&mut self, start: Span, public: bool) -> Option<EnumDecl> {
        self.bump();
        let name = self.ident()?;
        self.symbol('{')?;
        let variants = self.list('}', false, Self::variant_decl)?;
        Some(EnumDecl {
            name,
            public,
            variants,
            span: self.since(start),
        })
    }

    fn variant_decl(&mut self) -> Option<VariantDecl> {
        let start = self.span();
        let name = self.ident()?;
        let payload = self.variant_payload(Self::ty)?;
        Some(VariantDecl {
            name,
            payload,
            span: self.since(start),
        })
    }

    fn variant_payload<T>(&mut self, parse: fn(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        if self.eat(TokenKind::Symbol('(')) {
            self.list(')', false, parse)
        } else {
            Some(Vec::new())
        }
    }

    fn module(&mut self, start: Span, public: bool) -> Option<ModuleDecl> {
        self.bump();
        let name = self.ident()?;
        self.symbol(';')?;
        Some(ModuleDecl {
            name,
            public,
            span: self.since(start),
        })
    }

    fn import(&mut self, start: Span) -> Option<Import> {
        self.bump();
        let from_root = self.eat(TokenKind::Keyword("crate"));
        if from_root {
            self.expect(TokenKind::PathSeparator, "`::`")?;
        }
        let mut modules = Vec::new();
        let mut name = self.ident()?;
        if !from_root && *self.peek() != TokenKind::PathSeparator {
            return self.error("expected `::` after the module name");
        }
        while self.eat(TokenKind::PathSeparator) {
            modules.push(name);
            name = self.ident()?;
        }
        self.symbol(';')?;
        Some(Import {
            from_root,
            modules,
            name,
            span: self.since(start),
        })
    }

    fn function(&mut self, start: Span, public: bool) -> Option<Function> {
        let foreign = self.eat(TokenKind::Keyword("extern"));
        let abi = if !foreign {
            Abi::Akrilogos
        } else if self.eat(TokenKind::StringLiteral("builtin".into())) {
            Abi::Builtin
        } else if self.eat(TokenKind::StringLiteral("system".into())) {
            Abi::System
        } else if self.eat(TokenKind::StringLiteral("system-vararg".into())) {
            Abi::SystemVararg
        } else {
            self.expect(TokenKind::CAbi, "\"c\"")?;
            Abi::C
        };
        let asynchronous = !foreign && self.eat_word("async");
        let coroutine = !foreign && !asynchronous && self.eat_word("coroutine");
        self.expect(TokenKind::Keyword("fn"), "`fn`")?;
        let name = self.ident()?;
        let formals = if self.eat(TokenKind::Symbol('[')) {
            self.list(']', false, Self::formal)?
        } else {
            vec![]
        };
        self.symbol('(')?;
        let params = self.list(')', true, Self::param)?;
        self.expect(TokenKind::Arrow, "`->`")?;
        let result = self.ty()?;
        let kind = if coroutine {
            if !self.eat_word("yields") {
                return self.error("expected `yields`");
            }
            let item = self.plain_type()?;
            let input = if self.eat_word("resumes") {
                self.plain_type()?
            } else {
                "unit".into()
            };
            FunctionKind::Coroutine(item, input)
        } else if asynchronous {
            FunctionKind::Async
        } else {
            FunctionKind::Sync
        };
        let origins = self.clause("from")?;
        let effects = self.clause("effects")?;
        let body = if foreign {
            self.symbol(';')?;
            None
        } else {
            self.in_task = kind.is_task();
            let body = self.block();
            self.in_task = false;
            Some(body?)
        };
        Some(Function {
            public,
            abi,
            kind,
            name,
            formals,
            params,
            result,
            origins,
            effects,
            body,
            span: self.since(start),
        })
    }

    fn clause(&mut self, keyword: &'static str) -> Option<Vec<String>> {
        if self.eat(TokenKind::Keyword(keyword)) {
            self.symbol('(')?;
            self.list(')', false, Self::ident)
        } else {
            Some(vec![])
        }
    }

    fn formal(&mut self) -> Option<Formal> {
        if matches!(self.peek(), TokenKind::Lifetime(_)) {
            return Some(Formal::Lifetime(self.lifetime()?));
        }
        let name = self.ident()?;
        self.symbol(':')?;
        Some(Formal::Type {
            name,
            bound: self.ident()?,
        })
    }

    fn param(&mut self) -> Option<Param> {
        let start = self.span();
        let comptime = self.eat(TokenKind::Keyword("comptime"));
        let name = self.ident()?;
        self.symbol(':')?;
        let ty = self.ty()?;
        Some(Param {
            comptime,
            name,
            ty,
            span: self.since(start),
        })
    }

    fn plain_type(&mut self) -> Option<String> {
        if self.eat(TokenKind::Keyword("unit")) {
            Some("unit".into())
        } else {
            self.ident()
        }
    }

    fn ty(&mut self) -> Option<Type> {
        if self.eat(TokenKind::Keyword("own")) {
            let name = self.ident()?;
            return Some(Type::Own(self.type_name(name)?));
        }
        if self.eat(TokenKind::Symbol('&')) {
            let lifetime = self.lifetime()?;
            let mutable = self.eat(TokenKind::Keyword("mut"));
            if self.eat(TokenKind::Symbol('[')) {
                if !mutable || self.plain_type()? != "u8" {
                    return self.error("only exclusive byte views are supported");
                }
                self.symbol(']')?;
                return Some(Type::ByteView { lifetime });
            }
            let name = self.plain_type()?;
            return Some(Type::Ref {
                lifetime,
                mutable,
                target: self.type_name(name)?,
            });
        }
        let name = self.plain_type()?;
        if matches!(name.as_str(), "Poll" | "CoroutineState" | "Timeout")
            && self.eat(TokenKind::Symbol('['))
        {
            let kind = match name.as_str() {
                "Poll" => TaskStepKind::Poll,
                "Timeout" => TaskStepKind::Timeout,
                _ => {
                    let item = self.plain_type()?;
                    self.symbol(',')?;
                    TaskStepKind::Coroutine(item)
                }
            };
            let output = self.plain_type()?;
            self.symbol(']')?;
            return Some(Type::TaskStep {
                kind,
                output: Box::new(Type::Plain(output)),
            });
        }
        Some(Type::Plain(name))
    }

    fn type_name(&mut self, name: String) -> Option<TypeName> {
        let args = if self.eat(TokenKind::Symbol('[')) {
            self.list(']', false, Self::plain_type)?
        } else {
            Vec::new()
        };
        Some(TypeName { name, args })
    }

    fn block(&mut self) -> Option<Block> {
        let start = self.span();
        self.symbol('{')?;
        let mut statements = Vec::new();
        while !self.eat(TokenKind::Symbol('}')) {
            statements.push(self.statement()?);
        }
        Some(Block {
            statements,
            span: self.since(start),
        })
    }

    fn statement(&mut self) -> Option<Stmt> {
        let start = self.span();
        let statement = match self.peek() {
            TokenKind::Keyword("let" | "var") => {
                let mutable = *self.bump() == TokenKind::Keyword("var");
                let name = self.ident()?;
                let ty = if self.eat(TokenKind::Symbol(':')) {
                    Some(self.ty()?)
                } else {
                    None
                };
                self.symbol('=')?;
                let value = self.expr()?;
                Stmt::Bind {
                    name,
                    mutable,
                    ty,
                    value,
                    span: start,
                }
            }
            TokenKind::Ident(name)
                if name == "yield"
                    && !matches!(
                        self.tokens[self.pos + 1].kind,
                        TokenKind::Symbol('=' | '[' | '(' | '.')
                            | TokenKind::PathSeparator
                            | TokenKind::Arrow
                    )
                    && self.in_task =>
            {
                self.bump();
                let value = if *self.peek() == TokenKind::Symbol(';') {
                    Expr {
                        kind: ExprKind::Unit,
                        span: start,
                    }
                } else {
                    self.expr()?
                };
                Stmt::Yield(value, start)
            }
            TokenKind::Keyword("return") => {
                self.bump();
                Stmt::Return(self.expr()?, start)
            }
            TokenKind::Keyword("break" | "continue") => {
                if *self.bump() == TokenKind::Keyword("break") {
                    Stmt::Break(start)
                } else {
                    Stmt::Continue(start)
                }
            }
            TokenKind::Keyword("if") => {
                self.bump();
                let condition = self.expr()?;
                let yes = self.block()?;
                let no = if !self.eat(TokenKind::Keyword("else")) {
                    Block {
                        statements: Vec::new(),
                        span: self.tokens[self.pos - 1].span,
                    }
                } else if *self.peek() == TokenKind::Keyword("if") {
                    let start = self.span();
                    Block {
                        statements: vec![self.statement()?],
                        span: self.since(start),
                    }
                } else {
                    self.block()?
                };
                return Some(Stmt::If { condition, yes, no });
            }
            TokenKind::Keyword("match") => {
                self.bump();
                let value = self.expr()?;
                self.symbol('{')?;
                let mut arms = Vec::new();
                while !self.eat(TokenKind::Symbol('}')) {
                    arms.push(self.match_arm()?);
                }
                return Some(Stmt::Match {
                    value,
                    arms,
                    span: self.since(start),
                });
            }
            TokenKind::Keyword("comptime") => return self.unroll(),
            TokenKind::Keyword("loop") => {
                self.bump();
                return Some(Stmt::Loop(self.block()?));
            }
            TokenKind::Keyword("while") => {
                self.bump();
                let condition = self.expr()?;
                let yes = self.block()?;
                // The condition runs inside the loop so continue rechecks it.
                let no = Block {
                    statements: vec![Stmt::Break(start)],
                    span: self.tokens[self.pos - 1].span,
                };
                return Some(Stmt::Loop(Block {
                    span: self.since(start),
                    statements: vec![Stmt::If { condition, yes, no }],
                }));
            }
            TokenKind::Keyword("region") => {
                self.bump();
                let lifetime = self.lifetime()?;
                return Some(Stmt::Region {
                    lifetime,
                    body: self.block()?,
                    span: start,
                });
            }
            TokenKind::Symbol('*')
                if matches!(self.tokens[self.pos + 1].kind, TokenKind::Ident(_))
                    && self.tokens[self.pos + 2].kind == TokenKind::Symbol('=') =>
            {
                self.assignment()?
            }
            TokenKind::Ident(_) if self.tokens[self.pos + 1].kind == TokenKind::Symbol('=') => {
                self.assignment()?
            }
            _ => Stmt::Expr(self.expr()?),
        };
        if matches!(statement, Stmt::Return(..)) && *self.peek() == TokenKind::Symbol('}') {
            let end = self.since(start).end;
            let mut diagnostic = Diagnostic::error(self.span(), "S001", "expected `;`");
            diagnostic.fix = Some(FixEdit {
                span: Span {
                    start: end,
                    end,
                    ..start
                },
                replacement: ";",
            });
            self.diagnostics.push(diagnostic);
            return None;
        }
        self.symbol(';')?;
        Some(statement)
    }

    fn unroll(&mut self) -> Option<Stmt> {
        let span = self.span();
        self.bump();
        self.expect(TokenKind::Ident("for".into()), "`for`")?;
        let name = self.ident()?;
        self.expect(TokenKind::Ident("in".into()), "`in`")?;
        let range_span = self.span();
        let start = self.unroll_bound()?;
        self.expect(TokenKind::Range, "`..`")?;
        let end = self.unroll_bound()?;
        let range = start..end;
        let iterations = range.len();
        if start > end || iterations > 256 || self.unroll_product * iterations.max(1) > 4096 {
            self.diagnostics.push(Diagnostic::error(
                self.since(range_span),
                "T002",
                "comptime range must be ascending with at most 256 iterations and 4096 nested iterations",
            ));
            return None;
        }
        let enclosing = self.unroll_product;
        self.unroll_product *= iterations.max(1);
        let body = self.block();
        self.unroll_product = enclosing;
        Some(Stmt::Unroll {
            name,
            range,
            body: body?,
            span,
        })
    }

    fn unroll_bound(&mut self) -> Option<u32> {
        let TokenKind::Integer { digits, ty } = self.peek() else {
            return self.error("expected a u32 integer literal");
        };
        if ty.as_deref().is_some_and(|ty| ty != "u32") {
            return self.error("expected a u32 integer literal");
        }
        let Some(value) = integer_value(digits)
            .ok()
            .and_then(|value| u32::try_from(value).ok())
        else {
            return self.error("comptime range bound is out of range for u32");
        };
        self.bump();
        Some(value)
    }

    fn match_arm(&mut self) -> Option<MatchArm> {
        let start = self.span();
        self.symbol('.')?;
        let variant = self.ident()?;
        let bindings = if self.eat(TokenKind::Symbol('(')) {
            Some(self.list(')', true, Self::ident)?)
        } else {
            None
        };
        Some(MatchArm {
            variant,
            bindings,
            body: self.block()?,
            span: self.since(start),
        })
    }

    fn assignment(&mut self) -> Option<Stmt> {
        let place = self.place()?;
        self.symbol('=')?;
        Some(Stmt::Assign {
            place,
            value: self.expr()?,
        })
    }

    fn place(&mut self) -> Option<Place> {
        let start = self.span();
        let deref = self.eat(TokenKind::Symbol('*'));
        let name = self.ident()?;
        Some(Place {
            name,
            deref,
            span: self.since(start),
        })
    }

    fn actual(&mut self) -> Option<Actual> {
        if matches!(self.peek(), TokenKind::Lifetime(_)) {
            Some(Actual::Lifetime(self.lifetime()?))
        } else {
            Some(Actual::Type(self.plain_type()?))
        }
    }

    fn arg(&mut self, allow_view_place: bool) -> Option<Expr> {
        if allow_view_place
            && matches!(self.peek(), TokenKind::Ident(_))
            && matches!(self.tokens[self.pos + 1].kind, TokenKind::Symbol(',' | ')'))
        {
            let start = self.span();
            let name = self.ident()?;
            Some(Expr {
                kind: ExprKind::ViewPlace(name),
                span: self.since(start),
            })
        } else {
            self.expr()
        }
    }

    fn expr(&mut self) -> Option<Expr> {
        self.logical_expr(false)
    }

    fn logical_expr(&mut self, conjunction: bool) -> Option<Expr> {
        let start = self.span();
        let operand = |parser: &mut Self| {
            if conjunction {
                parser.variant_test()
            } else {
                parser.logical_expr(true)
            }
        };
        let mut left = operand(self)?;
        let operator = if conjunction { "and" } else { "or" };
        while matches!(self.peek(), TokenKind::Ident(name) if name == operator) {
            let operator_span = self.span();
            self.bump();
            let right = operand(self)?;
            let constant = Expr {
                kind: ExprKind::Bool(!conjunction),
                span: operator_span,
            };
            let (yes, no) = if conjunction {
                (right, constant)
            } else {
                (constant, right)
            };
            left = Expr {
                kind: ExprKind::Conditional {
                    logical: true,
                    condition: Box::new(left),
                    yes: Box::new(yes),
                    no: Box::new(no),
                },
                span: self.since(start),
            };
        }
        Some(left)
    }

    fn variant_test(&mut self) -> Option<Expr> {
        let start = self.span();
        let value = self.unary_expr()?;
        if !matches!(self.peek(), TokenKind::Ident(name) if name == "is") {
            return Some(value);
        }
        self.bump();
        let variant_start = self.span();
        self.symbol('.')?;
        let variant = self.ident()?;
        Some(Expr {
            kind: ExprKind::IsVariant {
                value: Box::new(value),
                variant,
                variant_span: self.since(variant_start),
            },
            span: self.since(start),
        })
    }

    fn unary_expr(&mut self) -> Option<Expr> {
        let start = self.span();
        if self.eat(TokenKind::Symbol('!')) {
            let inner = self.unary_expr()?;
            return Some(Expr {
                kind: ExprKind::Not(Box::new(inner)),
                span: self.since(start),
            });
        }
        let mut value = self.primary_expr()?;
        if *self.peek() == TokenKind::Symbol('.') && self.at_word(1, "await") {
            let dot = self.span().start;
            if let Some(format) = &mut self.format {
                format.awaits.insert(dot);
            }
            self.bump();
            self.bump();
            value = Expr {
                kind: ExprKind::Await(Box::new(value)),
                span: self.since(start),
            };
        }
        Some(value)
    }

    fn primary_expr(&mut self) -> Option<Expr> {
        let start = self.span();
        let kind = match self.peek() {
            TokenKind::Symbol('(') => {
                if let Some(format) = &mut self.format {
                    format.groups.insert(start.start);
                }
                self.bump();
                let value = self.expr()?;
                self.symbol(')')?;
                return Some(value);
            }
            TokenKind::Ident(name)
                if self.in_task
                    && name == "yield"
                    && self.tokens[self.pos + 1].kind == TokenKind::Arrow =>
            {
                self.bump();
                self.bump();
                ExprKind::Yield(Box::new(self.braced_expr()?))
            }
            TokenKind::Keyword("if") => {
                self.bump();
                let condition = self.expr()?;
                let yes = self.braced_expr()?;
                self.expect(TokenKind::Keyword("else"), "else")?;
                let no = if *self.peek() == TokenKind::Keyword("if") {
                    self.primary_expr()?
                } else {
                    self.braced_expr()?
                };
                ExprKind::Conditional {
                    logical: false,
                    condition: Box::new(condition),
                    yes: Box::new(yes),
                    no: Box::new(no),
                }
            }
            TokenKind::Symbol('*') => ExprKind::Copy(self.place()?),
            TokenKind::Keyword("unsafe") => {
                self.bump();
                ExprKind::Unsafe(Box::new(self.braced_expr()?))
            }
            TokenKind::Symbol('&') => {
                self.bump();
                ExprKind::ThreadEntry(self.ident()?)
            }
            TokenKind::Keyword("move") => {
                self.bump();
                self.symbol('(')?;
                let name = self.ident()?;
                self.symbol(')')?;
                ExprKind::Move(name)
            }
            TokenKind::Keyword("borrow" | "borrow_mut") => {
                let mutable = *self.bump() == TokenKind::Keyword("borrow_mut");
                let lifetime = if self.eat(TokenKind::Symbol('[')) {
                    let lifetime = self.lifetime()?;
                    self.symbol(']')?;
                    Some(lifetime)
                } else {
                    None
                };
                self.symbol('(')?;
                let name = self.ident()?;
                self.symbol(')')?;
                match lifetime {
                    Some(lifetime) => ExprKind::Borrow {
                        mutable,
                        lifetime,
                        name,
                    },
                    None => ExprKind::TemporaryBorrow { mutable, name },
                }
            }
            TokenKind::Ident(_) => {
                let token_offset = self.pos - self.function_start;
                let name = self.ident()?;
                if self.eat(TokenKind::PathSeparator) {
                    let variant = self.ident()?;
                    let payload = self.variant_payload(Self::expr)?;
                    return Some(Expr {
                        kind: ExprKind::Variant {
                            ty: name,
                            variant,
                            payload,
                        },
                        span: self.since(start),
                    });
                }
                if !matches!(self.peek(), TokenKind::Symbol('(' | '[')) {
                    let span = self.since(start);
                    return Some(Expr {
                        kind: ExprKind::Copy(Place {
                            name,
                            deref: false,
                            span,
                        }),
                        span,
                    });
                }
                let actuals = if self.eat(TokenKind::Symbol('[')) {
                    self.list(']', false, Self::actual)?
                } else {
                    vec![]
                };
                self.symbol('(')?;
                let op = ByteViewOp::named(&name);
                self.needs_std_bytes |= matches!(op, Some(ByteViewOp::Create | ByteViewOp::Load));
                let mut allow_view_place = matches!(
                    op,
                    Some(ByteViewOp::Len | ByteViewOp::Load | ByteViewOp::Store)
                );
                let mut index = 0;
                let args = self.list(')', true, |parser| {
                    index += 1;
                    if name == "start_task" && actuals.is_empty() && index == 3 {
                        let start = parser.span();
                        if parser.eat(TokenKind::Keyword("return")) {
                            let value = parser.expr()?;
                            return Some(Expr {
                                kind: ExprKind::TaskFailure(Box::new(value)),
                                span: parser.since(start),
                            });
                        }
                    }
                    parser.arg(std::mem::take(&mut allow_view_place))
                })?;
                ExprKind::Call {
                    name,
                    actuals,
                    args,
                    token_offset,
                }
            }
            TokenKind::Integer { .. } | TokenKind::Float { .. } | TokenKind::StringLiteral(_) => {
                let token_offset = self.pos - self.function_start;
                match self.take_kind() {
                    TokenKind::Integer { digits, ty } => ExprKind::Integer {
                        digits,
                        ty,
                        token_offset,
                    },
                    TokenKind::Float { number, ty } => ExprKind::Float { number, ty },
                    TokenKind::StringLiteral(text) => ExprKind::StringLiteral(text),
                    _ => unreachable!(),
                }
            }
            TokenKind::CAbi => {
                self.bump();
                ExprKind::StringLiteral("c".into())
            }
            TokenKind::Keyword("true" | "false") => {
                ExprKind::Bool(*self.bump() == TokenKind::Keyword("true"))
            }
            TokenKind::Keyword("unit") => {
                self.bump();
                ExprKind::Unit
            }
            _ => return self.error("expected expression"),
        };
        Some(Expr {
            kind,
            span: self.since(start),
        })
    }

    fn braced_expr(&mut self) -> Option<Expr> {
        let open = self.span().start;
        self.symbol('{')?;
        if let Some(format) = &mut self.format {
            format.expression_braces.insert(open);
        }
        let value = self.expr()?;
        self.symbol('}')?;
        Some(value)
    }
}
