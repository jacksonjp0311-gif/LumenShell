//! Syntax highlighting for the input line.

use nu_ansi_term::Style;
use reedline::{Highlighter, StyledText};

use crate::theme::LumenTheme;

pub struct LumenHighlighter {
    commands: Vec<String>,
}

impl LumenHighlighter {
    pub fn new(commands: Vec<String>) -> Self {
        Self { commands }
    }

    fn is_command(&self, word: &str) -> bool {
        self.commands.iter().any(|c| c == word)
    }
}

impl Highlighter for LumenHighlighter {
    fn highlight(&self, line: &str, _cursor: usize) -> StyledText {
        let mut styled = StyledText::new();

        if line.trim_start().starts_with("[AGENT:") || line.contains("[AGENT:") {
            styled.push((LumenTheme::agent_style(), line.to_string()));
            return styled;
        }

        // Highlight first token as keyword if it's a known command.
        let trimmed_start = line.len() - line.trim_start().len();
        if trimmed_start > 0 {
            styled.push((Style::new(), line[..trimmed_start].to_string()));
        }

        let rest = &line[trimmed_start..];
        let mut parts = rest.splitn(2, char::is_whitespace);
        let first = parts.next().unwrap_or("");
        let after = parts.next();

        if self.is_command(first) {
            styled.push((LumenTheme::keyword(), first.to_string()));
        } else if first.starts_with('#') {
            styled.push((LumenTheme::muted(), rest.to_string()));
            return styled;
        } else {
            styled.push((LumenTheme::body(), first.to_string()));
        }

        if let Some(after) = after {
            // Reconstruct the whitespace between first and after.
            let after_offset = rest.find(after).unwrap_or(first.len());
            let mid = &rest[first.len()..after_offset];
            styled.push((Style::new(), mid.to_string()));

            // Strings in quotes get gold tint; flags cyan-ish.
            highlight_args(&mut styled, after);
        }

        styled
    }
}

fn highlight_args(styled: &mut StyledText, args: &str) {
    let mut chars = args.chars().peekable();
    let mut buf = String::new();
    let mut in_single = false;
    let mut in_double = false;

    let flush = |styled: &mut StyledText, buf: &mut String, style: Style| {
        if !buf.is_empty() {
            styled.push((style, std::mem::take(buf)));
        }
    };

    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_double => {
                if in_single {
                    buf.push(c);
                    flush(styled, &mut buf, LumenTheme::accent());
                    in_single = false;
                } else {
                    flush(styled, &mut buf, LumenTheme::body());
                    buf.push(c);
                    in_single = true;
                }
            }
            '"' if !in_single => {
                if in_double {
                    buf.push(c);
                    flush(styled, &mut buf, LumenTheme::accent());
                    in_double = false;
                } else {
                    flush(styled, &mut buf, LumenTheme::body());
                    buf.push(c);
                    in_double = true;
                }
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                // Flush word
                let style = if buf.starts_with('-') {
                    LumenTheme::keyword()
                } else {
                    LumenTheme::body()
                };
                flush(styled, &mut buf, style);
                styled.push((Style::new(), c.to_string()));
            }
            _ => buf.push(c),
        }
    }
    let style = if in_single || in_double {
        LumenTheme::accent()
    } else if buf.starts_with('-') {
        LumenTheme::keyword()
    } else {
        LumenTheme::body()
    };
    flush(styled, &mut buf, style);
}
