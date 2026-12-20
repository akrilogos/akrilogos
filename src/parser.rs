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
    impl_target: Option<Type>,
    expression_count: usize,
    type_depth: usize,
    unroll_product: usize,
    in_task: bool,
    match_scrutinee: bool,
    known_structs: BTreeSet<String>,
    diagnostics: &'a mut Diagnostics,
    needs_std_bytes: bool,
    format: Option<&'a mut FormatHints>,
}

#[derive(Default)]
pub(crate) struct FormatHints {
    pub multiline_lists: BTreeSet<usize>,
    pub groups: BTreeSet<usize>,
    pub postfix_dots: BTreeSet<usize>,
    pub task_declarations: BTreeSet<usize>,
    pub expression_braces: BTreeSet<usize>,
    pub prefix_operators: BTreeSet<usize>,
}

impl<'a> Parser<'a> {
    pub fn new(tokens: Vec<Token>, diagnostics: &'a mut Diagnostics) -> Self {
        let mut known_structs = BTreeSet::new();
        // Empty literals have no field colon to disambiguate them from a
        // trailing control-flow block. Imports can follow their first use.
        let mut in_import = false;
        for pair in tokens.windows(2) {
            if pair[0].kind == TokenKind::Keyword("use") {
                in_import = true;
            }
            if in_import && pair[1].kind == TokenKind::Symbol(';') {
                if let TokenKind::Ident(name) = &pair[0].kind {
                    known_structs.insert(name.clone());
                }
                in_import = false;
            }
            if matches!(&pair[0].kind, TokenKind::Ident(word) if word == "struct") {
                if let TokenKind::Ident(name) = &pair[1].kind {
                    known_structs.insert(name.clone());
                }
            }
        }
        Self {
            tokens,
            pos: 0,
            function_start: 0,
            impl_target: None,
            expression_count: 0,
            type_depth: 0,
            unroll_product: 1,
            in_task: false,
            match_scrutinee: false,
            known_structs,
            diagnostics,
            needs_std_bytes: false,
            format: None,
        }
    }

    pub(crate) fn with_format_hints(mut self, format: &'a mut FormatHints) -> Self {
        self.format = Some(format);
        self
    }

    fn next_expr_id(&mut self) -> usize {
        let id = self.expression_count;
        self.expression_count += 1;
        id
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
            structs: Vec::new(),
            traits: Vec::new(),
            trait_impls: Vec::new(),
            modules: Vec::new(),
            imports: Vec::new(),
            needs_std_bytes: false,
        };
        while *self.peek() != TokenKind::Eof {
            let position = self.pos;
            self.function_start = position;
            self.expression_count = 0;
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
                TokenKind::Ident(name) if name == "struct" => self
                    .struct_decl(start, public)
                    .map(|decl| program.structs.push(decl)),
                TokenKind::Ident(name) if name == "trait" => self
                    .trait_decl(start, public, &mut program)
                    .map(|decl| program.traits.push(decl)),
                TokenKind::Ident(name) if name == "impl" && !public => self
                    .trait_impl(start, &mut program)
                    .map(|decl| program.trait_impls.push(decl)),
                _ => {
                    if self.at_word(0, "async") || self.at_word(0, "coroutine") {
                        let modifier = self.span().start;
                        if let Some(format) = &mut self.format {
                            format.task_declarations.insert(modifier);
                        }
                    }
                    self.function(start, public).map(|function| {
                        if let Some((source, keys)) = keys.as_mut() {
                            while keys.len() < program.functions.len() {
                                keys.push(None);
                            }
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
        if let Some((_, keys)) = keys.as_mut() {
            while keys.len() < program.functions.len() {
                keys.push(None);
            }
        }
        program.needs_std_bytes = self.needs_std_bytes;
        program
    }

    fn at_declaration(&self) -> bool {
        matches!(
            self.peek(),
            TokenKind::Eof | TokenKind::Keyword("fn" | "enum" | "extern" | "pub" | "mod" | "use")
        ) || self.at_word(0, "struct")
            || self.at_word(0, "trait")
            || self.at_word(0, "impl")
            || ((self.at_word(0, "async") || self.at_word(0, "coroutine"))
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

    fn struct_decl(&mut self, start: Span, public: bool) -> Option<StructDecl> {
        self.bump();
        let name = self.ident()?;
        let formals = if self.eat(TokenKind::Symbol('[')) {
            self.list(']', false, Self::formal)?
        } else {
            vec![]
        };
        self.symbol('{')?;
        let fields = self.list('}', true, |parser| {
            let start = parser.span();
            let name = parser.ident()?;
            parser.symbol(':')?;
            let ty = parser.ty()?;
            Some(StructField {
                name,
                ty,
                span: parser.since(start),
            })
        })?;
        Some(StructDecl {
            name,
            public,
            formals,
            fields,
            span: self.since(start),
        })
    }

    fn trait_decl(
        &mut self,
        start: Span,
        public: bool,
        program: &mut Program,
    ) -> Option<TraitDecl> {
        self.bump();
        let name = self.ident()?;
        let trait_index = program.traits.len();
        self.symbol('{')?;
        let mut methods = Vec::new();
        while !self.eat(TokenKind::Symbol('}')) {
            let method_start = self.span();
            self.expect(TokenKind::Keyword("fn"), "`fn` in trait declaration")?;
            let method_name = self.ident()?;
            let formals = if self.eat(TokenKind::Symbol('[')) {
                self.list(']', false, Self::formal)?
            } else {
                vec![]
            };
            self.symbol('(')?;
            let params = self.list(')', true, Self::param)?;
            self.expect(TokenKind::Arrow, "`->`")?;
            let mut result = self.ty()?;
            let origins = self.clause("from")?;
            Self::result_lifetime(&params, &origins, &mut result);
            let effects = self.clause("effects")?;
            self.symbol(';')?;
            let mut signature = Function {
                public: false,
                abi: Abi::Akrilogos,
                kind: FunctionKind::Sync,
                name: method_name,
                formals,
                params,
                result,
                origins,
                effects,
                body: None,
                trait_method: None,
                span: self.since(method_start),
            };
            signature.formals.insert(
                0,
                Formal::Type {
                    name: "Self".into(),
                    bounds: vec![name.clone()],
                },
            );
            let dispatch_function = format!("trait.{trait_index}.{}", signature.name);
            let mut dispatch = signature.clone();
            dispatch.name = dispatch_function.clone();
            dispatch.trait_method = Some((name.clone(), signature.name.clone()));
            program.functions.push(dispatch);
            methods.push(TraitMethod {
                name: signature.name.clone(),
                span: signature.span,
                signature,
                dispatch_function,
            });
        }
        Some(TraitDecl {
            name,
            public,
            methods,
            span: self.since(start),
        })
    }

    fn trait_impl(&mut self, start: Span, program: &mut Program) -> Option<TraitImpl> {
        self.bump();
        let formals = if self.eat(TokenKind::Symbol('[')) {
            self.list(']', false, Self::formal)?
        } else {
            vec![]
        };
        let trait_name = self.ident()?;
        if !self.eat_word("for") {
            return self.error("expected `for` in trait implementation");
        }
        let for_type = self.ty()?;
        self.symbol('{')?;
        let impl_index = program.trait_impls.len();
        let mut methods = Vec::new();
        let mut method_names = BTreeSet::new();
        while !self.eat(TokenKind::Symbol('}')) {
            let method_start_pos = self.pos;
            let method_start = self.span();
            self.function_start = method_start_pos;
            self.expression_count = 0;
            self.impl_target = Some(for_type.clone());
            let parsed = self.function(method_start, false);
            self.impl_target = None;
            let mut function = parsed?;
            let method_name = function.name.clone();
            if !method_names.insert(method_name.clone()) {
                return self.error(format!("duplicate trait method `{method_name}`"));
            }
            let hidden_name = format!("impl.{impl_index}.{method_name}");
            for formal in formals.iter().rev() {
                function.formals.insert(0, formal.clone());
            }
            function.name = hidden_name.clone();
            function.public = false;
            function.trait_method = None;
            methods.push(ImplMethod {
                name: method_name,
                function_name: hidden_name,
                span: function.span,
            });
            program.functions.push(function);
        }
        Some(TraitImpl {
            trait_name,
            formals,
            for_type,
            methods,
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
        let mut result = self.ty()?;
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
        Self::result_lifetime(&params, &origins, &mut result);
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
            trait_method: None,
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
        let mut bounds = Vec::new();
        if self.eat(TokenKind::Symbol(':')) {
            loop {
                bounds.push(self.ident()?);
                if !self.eat(TokenKind::Symbol('+')) {
                    break;
                }
            }
        }
        Some(Formal::Type { name, bounds })
    }

    fn param(&mut self) -> Option<Param> {
        let start = self.span();
        let comptime = self.eat(TokenKind::Keyword("comptime"));
        let name = self.ident()?;
        self.symbol(':')?;
        let mut ty = self.ty()?;
        // Each elided parameter gets its own lifetime. The name cannot
        // collide with a lifetime written in source or require an actual.
        if let Type::Slice { lifetime, .. } | Type::Ref { lifetime, .. } = &mut ty {
            if lifetime.is_empty() {
                *lifetime = format!("@param:{name}");
            }
        }
        Some(Param {
            comptime,
            name,
            ty,
            span: self.since(start),
        })
    }

    fn result_lifetime(params: &[Param], origins: &[String], result: &mut Type) {
        if let Type::Slice { lifetime, .. } | Type::Ref { lifetime, .. } = result {
            if lifetime.is_empty() {
                if let Some(source) = origins
                    .first()
                    .and_then(|origin| params.iter().find(|p| &p.name == origin)?.ty.lifetime())
                {
                    *lifetime = source.to_owned();
                }
            }
        }
    }

    fn plain_type(&mut self) -> Option<String> {
        if self.eat(TokenKind::Keyword("unit")) {
            Some("unit".into())
        } else {
            self.ident()
        }
    }

    fn ty(&mut self) -> Option<Type> {
        if self.type_depth >= crate::generics::MAX_TYPE_DEPTH {
            self.diagnostics
                .push(crate::generics::limit_error(self.span()));
            return None;
        }
        self.type_depth += 1;
        let parsed = self.parsed_type();
        self.type_depth -= 1;
        let ty = parsed?;
        match &self.impl_target {
            Some(target) => {
                Some(ty.replace_types(&|name| (name == "Self").then(|| target.clone())))
            }
            None => Some(ty),
        }
    }

    fn parsed_type(&mut self) -> Option<Type> {
        if self.eat(TokenKind::Keyword("own")) {
            let name = self.ident()?;
            let ty = if self.at_array_length() {
                Type::Own(TypeName {
                    nominal: None,
                    name,
                    args: Vec::new(),
                })
            } else {
                Type::Own(self.type_name(name)?)
            };
            return self.fixed_array_suffix(ty);
        }
        if self.eat(TokenKind::Symbol('&')) {
            let lifetime = if matches!(self.peek(), TokenKind::Lifetime(_)) {
                self.lifetime()?
            } else {
                String::new()
            };
            let mutable = self.eat(TokenKind::Keyword("mut"));
            if self.eat(TokenKind::Symbol('[')) {
                let element = self.ty()?;
                self.symbol(']')?;
                return Some(Type::Slice {
                    lifetime,
                    mutable,
                    element: Box::new(element),
                });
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
            && *self.peek() == TokenKind::Symbol('[')
        {
            if self.at_array_length() {
                return self.error("task step type arguments must be type names");
            }
            self.bump();
            let arguments = self.list(']', false, Self::ty)?;
            let expected = if name == "CoroutineState" { 2 } else { 1 };
            if arguments.len() != expected {
                return self.error(format!(
                    "`{name}` expects {expected} type argument{}",
                    if expected == 1 { "" } else { "s" }
                ));
            }
            let plain_arguments = arguments
                .into_iter()
                .map(|argument| match argument {
                    Type::Plain(name) => Some(name),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>();
            let Some(arguments) = plain_arguments else {
                return self.error("task step type arguments must be plain type names");
            };
            let (kind, output) = match name.as_str() {
                "Poll" => (TaskStepKind::Poll, arguments[0].clone()),
                "Timeout" => (TaskStepKind::Timeout, arguments[0].clone()),
                "CoroutineState" => (
                    TaskStepKind::Coroutine(arguments[0].clone()),
                    arguments[1].clone(),
                ),
                _ => unreachable!(),
            };
            return Some(Type::TaskStep {
                kind,
                output: Box::new(Type::Plain(output)),
            });
        }
        let ty = if !self.at_array_length() && self.eat(TokenKind::Symbol('[')) {
            let arguments = self.list(']', false, Self::ty)?;
            Type::Applied {
                name,
                args: arguments,
            }
        } else {
            Type::Plain(name)
        };
        self.fixed_array_suffix(ty)
    }

    fn at_array_length(&self) -> bool {
        *self.peek() == TokenKind::Symbol('[')
            && matches!(
                self.tokens.get(self.pos + 1).map(|token| &token.kind),
                Some(TokenKind::Integer { .. })
            )
    }

    fn fixed_array_suffix(&mut self, mut ty: Type) -> Option<Type> {
        let mut depth = self.type_depth;
        while self.eat(TokenKind::Symbol('[')) {
            depth += 1;
            if depth > crate::generics::MAX_TYPE_DEPTH {
                self.diagnostics
                    .push(crate::generics::limit_error(self.span()));
                return None;
            }
            let TokenKind::Integer { digits, ty: suffix } = self.peek() else {
                return self.error("fixed array length must be a u32 integer literal");
            };
            if suffix.as_deref().is_some_and(|suffix| suffix != "u32") {
                return self.error("fixed array length must be a u32 integer literal");
            }
            let length = integer_value(digits)
                .ok()
                .and_then(|n| u32::try_from(n).ok());
            let Some(length) = length.filter(|length| *length <= 1_000_000) else {
                return self.error("fixed array length must be between 0 and 1000000");
            };
            self.bump();
            self.symbol(']')?;
            ty = Type::Array {
                element: Box::new(ty),
                length,
            };
        }
        Some(ty)
    }

    fn type_name(&mut self, name: String) -> Option<TypeName> {
        let args = if self.eat(TokenKind::Symbol('[')) {
            self.list(']', false, Self::ty)?
        } else {
            Vec::new()
        };
        Some(TypeName {
            name,
            args,
            nominal: None,
        })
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
            TokenKind::Keyword("yield") if self.in_task => {
                self.bump();
                let value = if *self.peek() == TokenKind::Symbol(';') {
                    Expr {
                        id: self.next_expr_id(),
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
                self.match_scrutinee = true;
                let value = self.expr();
                self.match_scrutinee = false;
                let value = value?;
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
            TokenKind::Ident(word)
                if word == "for"
                    && (matches!(self.tokens[self.pos + 1].kind, TokenKind::Ident(_))
                        && self.at_word(2, "in")
                        || matches!(
                            self.tokens[self.pos + 1].kind,
                            TokenKind::Keyword("borrow" | "borrow_mut")
                        )) =>
            {
                self.bump();
                let mode = if self.eat(TokenKind::Keyword("borrow_mut")) {
                    SliceIteration::Exclusive
                } else if self.eat(TokenKind::Keyword("borrow")) {
                    SliceIteration::Shared
                } else {
                    SliceIteration::Value
                };
                let name = self.ident()?;
                if !self.eat_word("in") {
                    return self.error("expected `in` after slice iteration binding");
                }
                let slice = self.expr()?;
                let body = self.block()?;
                return Some(Stmt::ForSlice {
                    mode,
                    name,
                    slice,
                    body,
                    span: start,
                });
            }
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
            TokenKind::Ident(_) | TokenKind::Symbol('*') if self.assignment_ahead() => {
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
        let token_offset = self.pos - self.function_start;
        let start = self.span();
        let deref = self.eat(TokenKind::Symbol('*'));
        if deref {
            if let Some(format) = &mut self.format {
                format.prefix_operators.insert(start.start);
            }
        }
        let name = self.ident()?;
        let mut projections = Vec::new();
        loop {
            if self.eat(TokenKind::Symbol('.')) {
                if let Some(format) = &mut self.format {
                    format
                        .postfix_dots
                        .insert(self.tokens[self.pos - 1].span.start);
                }
                projections.push(Projection::Field(self.ident()?));
            } else if self.eat(TokenKind::Symbol('[')) {
                let index = self.expr()?;
                self.symbol(']')?;
                projections.push(Projection::Index(Box::new(index)));
            } else {
                break;
            }
        }
        Some(Place {
            token_offset,
            name,
            deref,
            projections,
            span: self.since(start),
        })
    }

    fn assignment_ahead(&self) -> bool {
        // Assignment and expression statements share an identifier-led prefix.
        // Treat it as assignment only when a complete place is followed by a
        // single `=` token, leaving `==` to the expression grammar.
        let mut pos = self.pos;
        if self
            .tokens
            .get(pos)
            .is_some_and(|t| t.kind == TokenKind::Symbol('*'))
        {
            pos += 1;
        }
        if !matches!(
            self.tokens.get(pos).map(|t| &t.kind),
            Some(TokenKind::Ident(_))
        ) {
            return false;
        }
        pos += 1;
        loop {
            match self.tokens.get(pos).map(|t| &t.kind) {
                Some(TokenKind::Symbol('.'))
                    if matches!(
                        self.tokens.get(pos + 1).map(|t| &t.kind),
                        Some(TokenKind::Ident(_))
                    ) =>
                {
                    pos += 2
                }
                Some(TokenKind::Symbol('[')) => {
                    pos += 1;
                    let mut depth = 1;
                    while depth != 0 {
                        match self.tokens.get(pos).map(|t| &t.kind) {
                            Some(TokenKind::Symbol('[')) => depth += 1,
                            Some(TokenKind::Symbol(']')) => depth -= 1,
                            Some(TokenKind::Eof) | None => return false,
                            _ => {}
                        }
                        pos += 1;
                    }
                }
                _ => break,
            }
        }
        self.tokens
            .get(pos)
            .is_some_and(|t| t.kind == TokenKind::Symbol('='))
            && !self
                .tokens
                .get(pos + 1)
                .is_some_and(|t| t.kind == TokenKind::Symbol('='))
    }

    fn actual(&mut self) -> Option<Actual> {
        if matches!(self.peek(), TokenKind::Lifetime(_)) {
            Some(Actual::Lifetime(self.lifetime()?))
        } else {
            Some(Actual::Type(self.ty()?))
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
                id: self.next_expr_id(),
                kind: ExprKind::ViewPlace(name),
                span: self.since(start),
            })
        } else {
            self.expr()
        }
    }

    fn expr(&mut self) -> Option<Expr> {
        self.disjunction_expr()
    }

    fn disjunction_expr(&mut self) -> Option<Expr> {
        let start = self.span();
        let mut left = self.conjunction_expr()?;
        while self.eat_word("or") {
            let operator_span = self.tokens[self.pos - 1].span;
            let right = self.conjunction_expr()?;
            left = self.logical_join(left, right, false, operator_span, start);
        }
        Some(left)
    }

    fn conjunction_expr(&mut self) -> Option<Expr> {
        let start = self.span();
        let mut left = self.variant_test()?;
        while self.eat_word("and") {
            let operator_span = self.tokens[self.pos - 1].span;
            let right = self.variant_test()?;
            left = self.logical_join(left, right, true, operator_span, start);
        }
        Some(left)
    }

    fn logical_join(
        &mut self,
        left: Expr,
        right: Expr,
        conjunction: bool,
        operator_span: Span,
        start: Span,
    ) -> Expr {
        let constant = Expr {
            id: self.next_expr_id(),
            kind: ExprKind::Bool(!conjunction),
            span: operator_span,
        };
        let (yes, no) = if conjunction {
            (right, constant)
        } else {
            (constant, right)
        };
        Expr {
            id: self.next_expr_id(),
            kind: ExprKind::Conditional {
                logical: true,
                condition: Box::new(left),
                yes: Box::new(yes),
                no: Box::new(no),
            },
            span: self.since(start),
        }
    }

    fn variant_test(&mut self) -> Option<Expr> {
        let start = self.span();
        let value = self.comparison_expr()?;
        if !matches!(self.peek(), TokenKind::Ident(name) if name == "is") {
            return Some(value);
        }
        self.bump();
        let variant_start = self.span();
        self.symbol('.')?;
        let variant = self.ident()?;
        Some(Expr {
            id: self.next_expr_id(),
            kind: ExprKind::IsVariant {
                value: Box::new(value),
                variant,
                variant_span: self.since(variant_start),
            },
            span: self.since(start),
        })
    }

    fn comparison_expr(&mut self) -> Option<Expr> {
        let start = self.span();
        let mut left = self.additive_expr()?;
        while let Some((op, count)) = self.comparison_operator() {
            for _ in 0..count {
                self.bump();
            }
            let right = self.additive_expr()?;
            left = Expr {
                id: self.next_expr_id(),
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span: self.since(start),
            };
        }
        Some(left)
    }

    fn comparison_operator(&self) -> Option<(BinaryOp, usize)> {
        let adjacent = self
            .tokens
            .get(self.pos)
            .zip(self.tokens.get(self.pos + 1))
            .is_some_and(|(left, right)| left.span.end == right.span.start);
        match (self.peek(), self.tokens.get(self.pos + 1).map(|t| &t.kind)) {
            (TokenKind::Symbol('='), Some(TokenKind::Symbol('='))) if adjacent => {
                Some((BinaryOp::Equal, 2))
            }
            (TokenKind::Symbol('!'), Some(TokenKind::Symbol('='))) if adjacent => {
                Some((BinaryOp::NotEqual, 2))
            }
            (TokenKind::Symbol('<'), Some(TokenKind::Symbol('='))) if adjacent => {
                Some((BinaryOp::LessEqual, 2))
            }
            (TokenKind::Symbol('>'), Some(TokenKind::Symbol('='))) if adjacent => {
                Some((BinaryOp::GreaterEqual, 2))
            }
            (TokenKind::Symbol('<'), _) => Some((BinaryOp::Less, 1)),
            (TokenKind::Symbol('>'), _) => Some((BinaryOp::Greater, 1)),
            _ => None,
        }
    }

    fn additive_expr(&mut self) -> Option<Expr> {
        let start = self.span();
        let mut left = self.multiplicative_expr()?;
        loop {
            let op = match self.peek() {
                TokenKind::Symbol('+') => BinaryOp::Add,
                TokenKind::Symbol('-') => BinaryOp::Subtract,
                _ => break,
            };
            self.bump();
            let right = self.multiplicative_expr()?;
            left = Expr {
                id: self.next_expr_id(),
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span: self.since(start),
            };
        }
        Some(left)
    }

    fn multiplicative_expr(&mut self) -> Option<Expr> {
        let start = self.span();
        let mut left = self.unary_expr()?;
        loop {
            let op = match self.peek() {
                TokenKind::Symbol('*') => BinaryOp::Multiply,
                TokenKind::Symbol('/') => BinaryOp::Divide,
                TokenKind::Symbol('@') => BinaryOp::MatrixMultiply,
                _ => break,
            };
            self.bump();
            let right = self.unary_expr()?;
            left = Expr {
                id: self.next_expr_id(),
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span: self.since(start),
            };
        }
        Some(left)
    }

    fn unary_expr(&mut self) -> Option<Expr> {
        let start = self.span();
        if self.eat(TokenKind::Symbol('!')) {
            let inner = self.unary_expr()?;
            return Some(Expr {
                id: self.next_expr_id(),
                kind: ExprKind::Not(Box::new(inner)),
                span: self.since(start),
            });
        }
        if self.eat(TokenKind::Symbol('-')) {
            if let Some(format) = &mut self.format {
                format.prefix_operators.insert(start.start);
            }
            let inner = self.unary_expr()?;
            return Some(Expr {
                id: self.next_expr_id(),
                kind: ExprKind::Negate(Box::new(inner)),
                span: self.since(start),
            });
        }
        let mut value = self.primary_expr()?;
        let mut awaited = false;
        loop {
            if *self.peek() == TokenKind::Symbol('.') && self.at_word(1, "await") {
                if awaited {
                    return self.error("a primary expression may contain only one `.await`");
                }
                awaited = true;
                let dot = self.span().start;
                if let Some(format) = &mut self.format {
                    format.postfix_dots.insert(dot);
                }
                self.bump();
                self.bump();
                value = Expr {
                    id: self.next_expr_id(),
                    kind: ExprKind::Await(Box::new(value)),
                    span: self.since(start),
                };
            } else if self.eat(TokenKind::Symbol('.')) {
                if let Some(format) = &mut self.format {
                    format
                        .postfix_dots
                        .insert(self.tokens[self.pos - 1].span.start);
                }
                let name = self.ident()?;
                let span = self.since(start);
                value = match value.kind {
                    ExprKind::Copy(mut place) if !place.deref => {
                        place.projections.push(Projection::Field(name));
                        place.span = span;
                        Expr {
                            id: self.next_expr_id(),
                            kind: ExprKind::Copy(place),
                            span,
                        }
                    }
                    kind => Expr {
                        id: self.next_expr_id(),
                        kind: ExprKind::Field {
                            base: Box::new(Expr {
                                id: value.id,
                                kind,
                                span: value.span,
                            }),
                            name,
                        },
                        span,
                    },
                };
            } else if self.eat(TokenKind::Symbol('[')) {
                let index = self.expr()?;
                if self.eat(TokenKind::Range) {
                    let end = self.expr()?;
                    self.symbol(']')?;
                    value = Expr {
                        id: self.next_expr_id(),
                        kind: ExprKind::Slice {
                            operation: SliceOp::Subslice,
                            actuals: vec![],
                            args: vec![value, index, end],
                        },
                        span: self.since(start),
                    };
                    continue;
                }
                self.symbol(']')?;
                let span = self.since(start);
                value = match value.kind {
                    ExprKind::Copy(mut place) if !place.deref => {
                        place.projections.push(Projection::Index(Box::new(index)));
                        place.span = span;
                        Expr {
                            id: self.next_expr_id(),
                            kind: ExprKind::Copy(place),
                            span,
                        }
                    }
                    kind => Expr {
                        id: self.next_expr_id(),
                        kind: ExprKind::Index {
                            base: Box::new(Expr {
                                id: value.id,
                                kind,
                                span: value.span,
                            }),
                            index: Box::new(index),
                        },
                        span,
                    },
                };
            } else {
                break;
            }
        }
        Some(value)
    }

    fn primary_expr(&mut self) -> Option<Expr> {
        let start = self.span();
        let kind = match self.peek() {
            TokenKind::Symbol('(') => {
                self.match_scrutinee = false;
                if let Some(format) = &mut self.format {
                    format.groups.insert(start.start);
                }
                self.bump();
                let value = self.expr()?;
                self.symbol(')')?;
                return Some(value);
            }
            TokenKind::Symbol('[') => {
                self.bump();
                ExprKind::Array(self.list(']', true, Self::expr)?)
            }
            TokenKind::Keyword("yield")
                if self.in_task && self.tokens[self.pos + 1].kind == TokenKind::Arrow =>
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
                let place = self.place()?;
                self.symbol(')')?;
                ExprKind::Move(place)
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
                let place = self.place()?;
                self.symbol(')')?;
                match lifetime {
                    Some(lifetime) => ExprKind::Borrow {
                        mutable,
                        lifetime,
                        place,
                    },
                    None => ExprKind::TemporaryBorrow { mutable, place },
                }
            }
            TokenKind::Ident(_) => {
                let match_scrutinee = std::mem::take(&mut self.match_scrutinee);
                let token_offset = self.pos - self.function_start;
                let name = self.ident()?;
                if self.eat(TokenKind::PathSeparator) {
                    let name = match &self.impl_target {
                        Some(Type::Plain(target)) if name == "Self" => target.clone(),
                        _ => name,
                    };
                    let variant = self.ident()?;
                    let is_call = *self.peek() == TokenKind::Symbol('(')
                        || (*self.peek() == TokenKind::Symbol('[')
                            && self.bracket_followed_by_call(self.pos));
                    if is_call {
                        let actuals = if self.eat(TokenKind::Symbol('[')) {
                            self.list(']', false, Self::actual)?
                        } else {
                            vec![]
                        };
                        self.symbol('(')?;
                        let args = self.list(')', true, Self::expr)?;
                        return Some(Expr {
                            id: self.next_expr_id(),
                            kind: ExprKind::AssociatedCall {
                                name,
                                member: variant,
                                actuals,
                                args,
                                token_offset,
                            },
                            span: self.since(start),
                        });
                    }
                    let payload = self.variant_payload(Self::expr)?;
                    return Some(Expr {
                        id: self.next_expr_id(),
                        kind: ExprKind::Variant {
                            ty: name,
                            variant,
                            payload,
                        },
                        span: self.since(start),
                    });
                }
                // An index just before a condition block (e.g. `if x < a[i] {}`)
                // is not a list of type arguments for a struct literal.
                let bracket = *self.peek() == TokenKind::Symbol('[');
                let open = if bracket {
                    self.after_brackets(self.pos)
                } else {
                    Some(self.pos)
                };
                if open.is_some_and(|pos| self.struct_fields_ahead(pos, &name, match_scrutinee)) {
                    let type_args = if bracket {
                        self.bump();
                        self.list(']', false, Self::ty)?
                    } else {
                        Vec::new()
                    };
                    let (name, type_args) = match &self.impl_target {
                        Some(target) if name == "Self" && type_args.is_empty() => {
                            let Some(target) = target.as_name() else {
                                return self
                                    .error("this implementation target has no struct literal");
                            };
                            (target.name, target.args)
                        }
                        _ => (name, type_args),
                    };
                    let brace = self.span().start;
                    self.symbol('{')?;
                    if let Some(format) = &mut self.format {
                        format.expression_braces.insert(brace);
                    }
                    let fields = self.list('}', true, |parser| {
                        let field = parser.ident()?;
                        parser.symbol(':')?;
                        Some((field, parser.expr()?))
                    })?;
                    return Some(Expr {
                        id: self.next_expr_id(),
                        kind: ExprKind::Struct {
                            name,
                            type_args,
                            fields,
                        },
                        span: self.since(start),
                    });
                }
                let is_generic_call = *self.peek() == TokenKind::Symbol('[')
                    && self.bracket_followed_by_call(self.pos);
                if *self.peek() != TokenKind::Symbol('(') && !is_generic_call {
                    let span = self.since(start);
                    return Some(Expr {
                        id: self.next_expr_id(),
                        kind: ExprKind::Copy(Place {
                            token_offset,
                            name,
                            deref: false,
                            projections: Vec::new(),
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
                let slice_op = SliceOp::named(&name);
                self.needs_std_bytes |= matches!(op, Some(ByteViewOp::Create | ByteViewOp::Load));
                let mut allow_view_place = matches!(
                    op,
                    Some(ByteViewOp::Len | ByteViewOp::Load | ByteViewOp::Store)
                );
                let mut index = 0;
                let mut args = self.list(')', true, |parser| {
                    index += 1;
                    if name == "start_task" && actuals.is_empty() && index == 3 {
                        let start = parser.span();
                        if parser.eat(TokenKind::Keyword("return")) {
                            let value = parser.expr()?;
                            return Some(Expr {
                                id: parser.next_expr_id(),
                                kind: ExprKind::TaskFailure(Box::new(value)),
                                span: parser.since(start),
                            });
                        }
                    }
                    parser.arg(std::mem::take(&mut allow_view_place))
                })?;
                if name == "start_task" && actuals.is_empty() && args.len() == 3 {
                    let failure_arg = args.pop().unwrap();
                    let failure_span = failure_arg.span;
                    match failure_arg.kind {
                        ExprKind::TaskFailure(failure) => {
                            let task = args.pop().unwrap();
                            let allocator = args.pop().unwrap();
                            return Some(Expr {
                                id: self.next_expr_id(),
                                kind: ExprKind::StartTask {
                                    allocator: Box::new(allocator),
                                    task: Box::new(task),
                                    failure,
                                },
                                span: self.since(start),
                            });
                        }
                        kind => args.push(Expr {
                            id: self.next_expr_id(),
                            kind,
                            span: failure_span,
                        }),
                    }
                }
                if let Some(operation) = op {
                    return Some(Expr {
                        id: self.next_expr_id(),
                        kind: ExprKind::ByteView {
                            operation,
                            actuals,
                            args,
                        },
                        span: self.since(start),
                    });
                }
                if let Some(operation) = slice_op {
                    return Some(Expr {
                        id: self.next_expr_id(),
                        kind: ExprKind::Slice {
                            operation,
                            actuals,
                            args,
                        },
                        span: self.since(start),
                    });
                }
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
            id: self.next_expr_id(),
            kind,
            span: self.since(start),
        })
    }

    fn struct_fields_ahead(&self, open: usize, name: &str, match_scrutinee: bool) -> bool {
        let kind = |pos| self.tokens.get(pos).map(|t: &Token| &t.kind);
        if kind(open) != Some(&TokenKind::Symbol('{')) {
            return false;
        }
        match kind(open + 1) {
            Some(TokenKind::Symbol('}')) => {
                !match_scrutinee
                    && (self.known_structs.contains(name)
                        || name == "Self" && self.impl_target.is_some())
            }
            Some(TokenKind::Ident(_)) => kind(open + 2) == Some(&TokenKind::Symbol(':')),
            _ => false,
        }
    }

    fn bracket_followed_by_call(&self, start: usize) -> bool {
        self.after_brackets(start).is_some_and(|pos| {
            self.tokens
                .get(pos)
                .is_some_and(|next| next.kind == TokenKind::Symbol('('))
        })
    }

    fn after_brackets(&self, start: usize) -> Option<usize> {
        let mut depth = 0usize;
        for (index, token) in self.tokens.iter().enumerate().skip(start) {
            match token.kind {
                TokenKind::Symbol('[') => depth += 1,
                TokenKind::Symbol(']') => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(index + 1);
                    }
                }
                TokenKind::Eof => return None,
                _ => {}
            }
        }
        None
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
