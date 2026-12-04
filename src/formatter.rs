use crate::{
    diagnostics::Diagnostics,
    lexer::{lex_with_comments, TokenKind},
    parser::{FormatHints, Parser},
};

/// Format a syntactically valid source file without discarding its comments.
pub fn format_source(source: &str) -> Result<String, Diagnostics> {
    use TokenKind::{Arrow, Keyword, PathSeparator, Symbol};

    let mut diagnostics = Diagnostics::default();
    let mut comments = Vec::new();
    let tokens = lex_with_comments(source, 0, &mut diagnostics, &mut comments);
    let mut hints = FormatHints::default();
    Parser::new(tokens.clone(), &mut diagnostics)
        .with_format_hints(&mut hints)
        .parse_program();
    if !diagnostics.is_empty() {
        diagnostics.sort();
        return Err(diagnostics);
    }

    let mut output = String::new();
    let mut depth = 0;
    let mut braces = Vec::new();
    // Each delimiter scopes its own commas, including single-line groups.
    let mut lists = Vec::new();
    let mut previous_expression_open = false;
    let mut previous_expression_close = false;
    let mut previous_list_break = false;
    let mut previous: Option<&TokenKind> = None;
    let mut previous_end = 0;
    let mut comments = comments.into_iter().peekable();
    for token in &tokens {
        while comments
            .peek()
            .is_some_and(|comment| comment.start < token.span.start)
        {
            let comment = comments.next().unwrap();
            if !output.is_empty() && !output.ends_with('\n') {
                if source[previous_end..comment.start].contains(['\r', '\n']) {
                    output.push('\n');
                } else {
                    output.push(' ');
                }
            }
            if output.is_empty() || output.ends_with('\n') {
                indent(&mut output, depth);
            }
            output.push_str(source[comment.start..comment.end].trim_end());
            output.push('\n');
        }
        if token.kind == TokenKind::Eof {
            break;
        }

        let current = &token.kind;
        if let TokenKind::MultilineString(text) = current {
            if !output.ends_with('\n') {
                output.push('\n');
            }
            for line in text.split('\n') {
                indent(&mut output, depth + 1);
                output.push_str(r"\\");
                output.push_str(line);
                output.push('\n');
            }
            previous_expression_open = false;
            previous_expression_close = false;
            previous_list_break = false;
            previous = Some(current);
            previous_end = token.span.end;
            continue;
        }
        let multiline_close = match current {
            Symbol(')' | ']' | '}') => lists.pop().expect("parser validated delimiter pairs"),
            _ => false,
        };
        let multiline_open = hints.multiline_lists.contains(&token.span.start);
        let list_comma = *current == Symbol(',') && lists.last() == Some(&true);
        let group_open = hints.groups.contains(&token.span.start);
        let expression_open = hints.expression_braces.contains(&token.span.start);
        let expression_close = if *current == Symbol('}') {
            depth -= 1;
            braces.pop().expect("parser validated brace pairs")
        } else {
            false
        };
        if multiline_close && *current != Symbol('}') {
            depth -= 1;
        }
        if let Some(last) = previous {
            if !output.ends_with('\n') {
                match (last, current) {
                    _ if previous_list_break || multiline_close => output.push('\n'),
                    (Symbol('}'), Symbol(')' | ']' | ',' | ';')) if previous_expression_close => {}
                    _ if previous_expression_open
                        || previous_expression_close
                        || expression_close =>
                    {
                        output.push(' ')
                    }
                    (Symbol('{'), Symbol('}')) => {}
                    (Symbol('}'), Keyword("else")) => output.push(' '),
                    (Symbol('}'), Keyword("fn" | "enum" | "extern" | "pub" | "mod" | "use"))
                        if depth == 0 =>
                    {
                        output.push_str("\n\n")
                    }
                    (Symbol('{' | '}' | ';'), _) | (_, Symbol('}')) => output.push('\n'),
                    (Symbol(','), Symbol(')' | ']')) => {}
                    (_, Symbol('{'))
                    | (Arrow | Symbol(',' | ':' | '='), _)
                    | (_, Arrow | Symbol('=')) => output.push(' '),
                    (Keyword("mut"), Symbol('[')) => output.push(' '),
                    _ if group_open && !matches!(last, Symbol('(' | '[' | '!')) => output.push(' '),
                    (_, PathSeparator | Symbol('(' | '[' | ')' | ']' | ',' | ';' | ':'))
                    | (PathSeparator | Symbol('(' | '[' | '&' | '*' | '.' | '!'), _) => {}
                    _ => output.push(' '),
                }
            }
        }
        if output.is_empty() || output.ends_with('\n') {
            indent(&mut output, depth);
        }
        output.push_str(&source[token.span.start..token.span.end]);
        if *current == Symbol('{') {
            depth += 1;
            braces.push(expression_open);
        } else if multiline_open {
            depth += 1;
        }
        if matches!(current, Symbol('(' | '[' | '{')) {
            lists.push(multiline_open);
        }
        previous_list_break = multiline_open || list_comma;
        previous_expression_open = expression_open;
        previous_expression_close = expression_close;
        previous = Some(current);
        previous_end = token.span.end;
    }
    if !output.is_empty() && !output.ends_with('\n') {
        output.push('\n');
    }
    Ok(output)
}

fn indent(output: &mut String, depth: usize) {
    for _ in 0..depth {
        output.push_str("    ");
    }
}
