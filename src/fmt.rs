//! Formatter for `.pds` source (Phase 5), written from scratch.
//!
//! The formatter is purely lexical: it never parses or rewrites values,
//! so string literals and comments survive byte-for-byte. Rules:
//!
//! - two-space indent per block level (`fn` bodies and `loop` bodies);
//!   a line that is exactly `}` dedents first;
//! - one space between tokens, no space before `,` / `)` / `:`, no
//!   space after `(`, spaces around `=` and `->`, a space before `{`;
//!   `fn name(lane, lane) -> lane {` and `cap stdio, random` are the
//!   canonical shapes;
//! - a trailing comment is separated from code by two spaces;
//! - runs of blank lines collapse to one; no leading/trailing blank
//!   lines; the file ends with exactly one newline.
//!
//! Formatting is idempotent: `format(format(x)) == format(x)`. Braces
//! inside string literals and comments do not affect indentation.
//! Unbalanced braces are an error, so a truncated file is never
//! silently "formatted".

/// Split a line into (code, comment). The comment includes its leading
/// `#`; a `#` inside a string literal is not a comment.
fn split_comment(line: &str) -> (&str, Option<&str>) {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut in_str = false;
    while i < bytes.len() {
        match bytes[i] {
            b'"' if !in_str => in_str = true,
            b'"' => in_str = false,
            b'\\' if in_str => i += 1, // skip the escaped byte too
            b'#' if !in_str => return (&line[..i], Some(line[i..].trim_end())),
            _ => {}
        }
        i += 1;
    }
    (line, None)
}

/// Tokenize one line of code. String literals stay one token, verbatim;
/// `{ } ( ) , =` are single tokens; `->` is one token; everything else
/// (names, `%values`, numbers including a leading `-`, `label:` names,
/// `vec<f64>`) is a word token.
fn tokenize(code: &str) -> Result<Vec<String>, String> {
    let chars: Vec<char> = code.chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
        } else if c == '"' {
            let mut tok = String::new();
            tok.push(c);
            i += 1;
            loop {
                if i >= chars.len() {
                    return Err("unterminated string literal".into());
                }
                let ch = chars[i];
                tok.push(ch);
                i += 1;
                if ch == '\\' {
                    if i < chars.len() {
                        tok.push(chars[i]);
                        i += 1;
                    }
                } else if ch == '"' {
                    break;
                }
            }
            tokens.push(tok);
        } else if matches!(c, '{' | '}' | '(' | ')' | ',' | '=') {
            tokens.push(c.to_string());
            i += 1;
        } else if c == '-' && chars.get(i + 1) == Some(&'>') {
            tokens.push("->".to_string());
            i += 2;
        } else {
            let mut tok = String::new();
            while i < chars.len() {
                let ch = chars[i];
                if ch.is_whitespace() || matches!(ch, '{' | '}' | '(' | ')' | ',' | '=' | '"') {
                    break;
                }
                if ch == '-' && chars.get(i + 1) == Some(&'>') && !tok.is_empty() {
                    break;
                }
                tok.push(ch);
                i += 1;
            }
            tokens.push(tok);
        }
    }
    Ok(tokens)
}

/// Join tokens with canonical spacing.
fn join_tokens(tokens: &[String]) -> String {
    let mut out = String::new();
    for (i, tok) in tokens.iter().enumerate() {
        if i > 0 {
            let prev = tokens[i - 1].as_str();
            let space = match tok.as_str() {
                "," | ")" | ":" => false,
                "(" => false, // fn name( / call-ish shapes hug the paren
                _ => prev != "(",
            };
            if space {
                out.push(' ');
            }
        }
        out.push_str(tok);
    }
    out
}

/// Format `.pds` source text. See the module docs for the rules.
pub fn format_source(source: &str) -> Result<String, String> {
    let mut out_lines: Vec<String> = Vec::new();
    let mut depth: i32 = 0;
    let mut pending_blank = false;

    for (ln, raw) in source.lines().enumerate() {
        let line_no = ln + 1;
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let (code, comment) = split_comment(raw);
        let tokens = tokenize(code).map_err(|e| format!("line {line_no}: {e}"))?;

        if tokens.is_empty() && comment.is_none() {
            // Blank line: remember it, emit at most one, and never at
            // the start of the file.
            if !out_lines.is_empty() {
                pending_blank = true;
            }
            continue;
        }
        if pending_blank {
            out_lines.push(String::new());
            pending_blank = false;
        }

        let opens = tokens.iter().filter(|t| t.as_str() == "{").count() as i32;
        let closes = tokens.iter().filter(|t| t.as_str() == "}").count() as i32;
        // A leading `}` belongs to the outer level.
        let line_depth = if tokens.first().map(|t| t.as_str()) == Some("}") {
            depth - 1
        } else {
            depth
        };
        if line_depth < 0 {
            return Err(format!("line {line_no}: closing brace without a block"));
        }
        let indent = "  ".repeat(line_depth as usize);
        let mut line = indent;
        line.push_str(&join_tokens(&tokens));
        if let Some(comment) = comment {
            if !tokens.is_empty() {
                line.push_str("  ");
            }
            line.push_str(comment.trim_end());
        }
        out_lines.push(line);
        depth += opens - closes;
        if depth < 0 {
            return Err(format!("line {line_no}: closing brace without a block"));
        }
    }
    if depth != 0 {
        return Err(format!(
            "unbalanced braces: {depth} block(s) never closed"
        ));
    }
    // No trailing blank lines (pending_blank is simply dropped).
    let mut out = out_lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    Ok(out)
}

/// True when `source` is already in canonical format.
pub fn is_formatted(source: &str) -> Result<bool, String> {
    Ok(format_source(source)? == source)
}
