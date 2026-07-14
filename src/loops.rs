//! Loop constructs so the system can run repeatedly (v0.4).
//!
//! ```text
//! repeat 3 { echo hi }
//! for i in 1 2 3 { echo $i }
//! for i in 1..5 { echo item $i }
//! each f in a.txt b.txt { echo $f }
//! while $i <= 3 { echo $i ; setvar i ... }  # see while notes
//! ```
//!
//! Multi-line blocks: open `{` and keep typing until braces balance.

use crate::error::{LumenError, LumenResult};
use std::collections::HashMap;

/// A parsed loop / block ready to execute.
#[derive(Debug, Clone)]
pub enum LoopForm {
    /// `repeat N { body }`
    Repeat { count: u32, body: String },
    /// `for name in items... { body }` or `for name in A..B { body }`
    For {
        var: String,
        items: Vec<String>,
        body: String,
    },
    /// `while <condition tokens> { body }` — condition re-evaluated each pass
    While { condition: String, body: String },
}

/// True if this line looks like a loop keyword start.
pub fn looks_like_loop(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("repeat ")
        || t.starts_with("for ")
        || t.starts_with("while ")
        || t.starts_with("each ")
        || t.starts_with("loop ")
        || t == "repeat"
        || t == "for"
        || t == "while"
        || t == "each"
}

/// Count `{` minus `}` outside quotes.
pub fn brace_balance(s: &str) -> i32 {
    let mut bal = 0i32;
    let mut in_single = false;
    let mut in_double = false;
    for c in s.chars() {
        match c {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '{' if !in_single && !in_double => bal += 1,
            '}' if !in_single && !in_double => bal -= 1,
            _ => {}
        }
    }
    bal
}

/// True if the accumulated buffer still needs more lines (unclosed `{`).
pub fn needs_more_lines(buffer: &str) -> bool {
    brace_balance(buffer) > 0
}

/// Parse a complete loop block (braces balanced).
pub fn parse_loop(input: &str) -> LumenResult<LoopForm> {
    let input = input.trim();
    let (head, body) = split_head_body(input)?;

    let tokens = tokenize_head(&head);
    if tokens.is_empty() {
        return Err(LumenError::InvalidArgs("empty loop".into()));
    }

    match tokens[0].as_str() {
        "repeat" | "loop" => {
            let count: u32 = tokens
                .get(1)
                .ok_or_else(|| LumenError::InvalidArgs("repeat <n> { body }".into()))?
                .parse()
                .map_err(|_| LumenError::InvalidArgs("repeat count must be a number".into()))?;
            if count > 10_000 {
                return Err(LumenError::InvalidArgs(
                    "repeat count too large (max 10000)".into(),
                ));
            }
            Ok(LoopForm::Repeat { count, body })
        }
        "for" | "each" => {
            // for VAR in ITEMS... { body }
            // for VAR in A..B { body }
            if tokens.len() < 4 || tokens[2] != "in" {
                return Err(LumenError::InvalidArgs(
                    "for <var> in <items...> { body }".into(),
                ));
            }
            let var = tokens[1].clone();
            let rest = &tokens[3..];
            let items = expand_items(rest)?;
            Ok(LoopForm::For { var, items, body })
        }
        "while" => {
            // while condition... { body }
            if tokens.len() < 2 {
                return Err(LumenError::InvalidArgs("while <condition> { body }".into()));
            }
            let condition = tokens[1..].join(" ");
            Ok(LoopForm::While { condition, body })
        }
        other => Err(LumenError::InvalidArgs(format!(
            "unknown loop form: {other}"
        ))),
    }
}

fn split_head_body(input: &str) -> LumenResult<(String, String)> {
    // Find first `{` outside quotes, matching `}`.
    let mut in_single = false;
    let mut in_double = false;
    let mut start = None;
    let mut bal = 0i32;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '{' if !in_single && !in_double => {
                if start.is_none() {
                    start = Some(i);
                    bal = 1;
                } else {
                    bal += 1;
                }
            }
            '}' if !in_single && !in_double => {
                bal -= 1;
                if bal == 0 {
                    let s =
                        start.ok_or_else(|| LumenError::InvalidArgs("unbalanced braces".into()))?;
                    let head = input[..s].trim().to_string();
                    let body = input[s + 1..i].trim().to_string();
                    return Ok((head, body));
                }
            }
            _ => {}
        }
        i += 1;
    }
    Err(LumenError::InvalidArgs(
        "loop requires a { body } block".into(),
    ))
}

fn tokenize_head(head: &str) -> Vec<String> {
    crate::commands::tokenize(head)
}

fn expand_items(tokens: &[String]) -> LumenResult<Vec<String>> {
    if tokens.len() == 1 && tokens[0].contains("..") {
        let parts: Vec<&str> = tokens[0].split("..").collect();
        if parts.len() == 2 {
            if let (Ok(a), Ok(b)) = (parts[0].parse::<i64>(), parts[1].parse::<i64>()) {
                if (b - a).abs() > 10_000 {
                    return Err(LumenError::InvalidArgs("range too large".into()));
                }
                let mut out = Vec::new();
                if a <= b {
                    let mut x = a;
                    while x <= b {
                        out.push(x.to_string());
                        x += 1;
                    }
                } else {
                    let mut x = a;
                    while x >= b {
                        out.push(x.to_string());
                        x -= 1;
                    }
                }
                return Ok(out);
            }
        }
    }
    Ok(tokens.to_vec())
}

/// Split a body into statements on `;` or newlines (outside quotes/braces).
pub fn split_body(body: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut brace = 0i32;

    for c in body.chars() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
                cur.push(c);
            }
            '"' if !in_single => {
                in_double = !in_double;
                cur.push(c);
            }
            '{' if !in_single && !in_double => {
                brace += 1;
                cur.push(c);
            }
            '}' if !in_single && !in_double => {
                brace -= 1;
                cur.push(c);
            }
            ';' | '\n' if !in_single && !in_double && brace == 0 => {
                let t = cur.trim().to_string();
                if !t.is_empty() {
                    parts.push(t);
                }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    let t = cur.trim().to_string();
    if !t.is_empty() {
        parts.push(t);
    }
    parts
}

/// Expand `$var` and `${var}` using the session variable map.
pub fn expand_vars(input: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' {
            if i + 1 < chars.len() && chars[i + 1] == '{' {
                if let Some(end) = chars[i + 2..].iter().position(|&c| c == '}') {
                    let name: String = chars[i + 2..i + 2 + end].iter().collect();
                    if let Some(v) = vars.get(&name) {
                        out.push_str(v);
                    }
                    i = i + 3 + end;
                    continue;
                }
            } else if i + 1 < chars.len()
                && (chars[i + 1].is_ascii_alphabetic() || chars[i + 1] == '_')
            {
                let start = i + 1;
                let mut j = start;
                while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '_') {
                    j += 1;
                }
                let name: String = chars[start..j].iter().collect();
                if let Some(v) = vars.get(&name) {
                    out.push_str(v);
                }
                i = j;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Evaluate a simple while condition against vars.
/// Supports: `true`, `false`, `$var`, `$var < n`, `$var <= n`, `==`, `!=`, `>`, `>=`
pub fn eval_condition(cond: &str, vars: &HashMap<String, String>) -> LumenResult<bool> {
    let expanded = expand_vars(cond.trim(), vars);
    let t = expanded.trim();
    if t.is_empty() {
        return Ok(false);
    }
    match t.to_lowercase().as_str() {
        "true" | "1" | "yes" => return Ok(true),
        "false" | "0" | "no" => return Ok(false),
        _ => {}
    }

    // Binary compare
    for op in ["<=", ">=", "==", "!=", "<", ">"] {
        if let Some((l, r)) = t.split_once(op) {
            let l = l.trim();
            let r = r.trim();
            if let (Ok(a), Ok(b)) = (l.parse::<i64>(), r.parse::<i64>()) {
                return Ok(match op {
                    "<" => a < b,
                    ">" => a > b,
                    "<=" => a <= b,
                    ">=" => a >= b,
                    "==" => a == b,
                    "!=" => a != b,
                    _ => false,
                });
            }
            return Ok(match op {
                "==" => l == r,
                "!=" => l != r,
                _ => l
                    .parse::<f64>()
                    .ok()
                    .zip(r.parse::<f64>().ok())
                    .is_some_and(|(a, b)| match op {
                        "<" => a < b,
                        ">" => a > b,
                        "<=" => a <= b,
                        ">=" => a >= b,
                        _ => false,
                    }),
            });
        }
    }

    // Non-empty string is true
    Ok(!t.is_empty())
}

/// Control-flow signal from inside a loop body.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Next,
    Break,
    Continue,
}

pub fn detect_flow(line: &str) -> Option<Flow> {
    match line.trim() {
        "break" => Some(Flow::Break),
        "continue" => Some(Flow::Continue),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_repeat() {
        let f = parse_loop("repeat 3 { echo hi }").unwrap();
        match f {
            LoopForm::Repeat { count, body } => {
                assert_eq!(count, 3);
                assert!(body.contains("echo"));
            }
            _ => panic!("expected repeat"),
        }
    }

    #[test]
    fn parse_for_range() {
        let f = parse_loop("for i in 1..3 { echo $i }").unwrap();
        match f {
            LoopForm::For { var, items, .. } => {
                assert_eq!(var, "i");
                assert_eq!(items, vec!["1", "2", "3"]);
            }
            _ => panic!("expected for"),
        }
    }

    #[test]
    fn expand_vars_basic() {
        let mut m = HashMap::new();
        m.insert("i".into(), "7".into());
        assert_eq!(expand_vars("n=$i end", &m), "n=7 end");
        assert_eq!(expand_vars("x=${i}y", &m), "x=7y");
    }

    #[test]
    fn condition_compare() {
        let mut m = HashMap::new();
        m.insert("i".into(), "2".into());
        assert!(eval_condition("$i < 3", &m).unwrap());
        assert!(!eval_condition("$i > 3", &m).unwrap());
    }

    #[test]
    fn brace_balance_works() {
        assert!(needs_more_lines("repeat 2 {"));
        assert!(!needs_more_lines("repeat 2 { echo x }"));
    }
}
