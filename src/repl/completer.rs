//! Smart autocomplete for commands, aliases, and paths.

use reedline::{Completer, Suggestion};
use std::fs;
use std::path::{Path, PathBuf};

/// Completes builtin command names, aliases, and filesystem paths.
pub struct LumenCompleter {
    commands: Vec<String>,
    aliases: Vec<String>,
}

impl LumenCompleter {
    pub fn new(commands: Vec<String>) -> Self {
        let mut commands = commands;
        commands.sort();
        commands.dedup();
        Self {
            commands,
            aliases: Vec::new(),
        }
    }

    /// Refresh alias names (call when prefs may have changed).
    pub fn set_aliases(&mut self, aliases: Vec<String>) {
        self.aliases = aliases;
        self.aliases.sort();
        self.aliases.dedup();
    }
}

impl Completer for LumenCompleter {
    fn complete(&mut self, line: &str, pos: usize) -> Vec<Suggestion> {
        let slice = &line[..pos.min(line.len())];
        let (start, token) = current_token(slice);

        // After a pipe, complete as a new command.
        let before = &slice[..start];
        let after_pipe = before.trim_end().ends_with('|')
            || !before.chars().any(|c| !c.is_whitespace())
            || is_first_token(before);

        if after_pipe {
            let mut out = Vec::new();
            for c in self.commands.iter().filter(|c| c.starts_with(token)) {
                out.push(Suggestion {
                    value: c.clone(),
                    description: Some("cmd".into()),
                    style: None,
                    extra: None,
                    span: reedline::Span::new(start, pos),
                    append_whitespace: true,
                });
            }
            for a in self.aliases.iter().filter(|a| a.starts_with(token)) {
                out.push(Suggestion {
                    value: a.clone(),
                    description: Some("alias".into()),
                    style: None,
                    extra: None,
                    span: reedline::Span::new(start, pos),
                    append_whitespace: true,
                });
            }
            // Subcommands for known first tokens.
            return out;
        }

        // `theme <preset>` completion
        if let Some(rest) = command_arg_context(slice, "theme") {
            if rest.0 {
                return preset_suggestions(
                    &["lumen", "aurora", "ember", "mono"],
                    token,
                    start,
                    pos,
                );
            }
        }
        // `set <key>`
        if let Some(rest) = command_arg_context(slice, "set") {
            if rest.0 && rest.1 == 0 {
                return preset_suggestions(
                    &["dry_run", "confirm", "luminous", "adaptive"],
                    token,
                    start,
                    pos,
                );
            }
            if rest.1 == 1 {
                return preset_suggestions(&["true", "false"], token, start, pos);
            }
        }
        // `audit` — no special args beyond optional number; path fallthrough

        path_suggestions(token, start, pos)
    }
}

fn is_first_token(before: &str) -> bool {
    !before.chars().any(|c| !c.is_whitespace())
}

/// Returns (is_completing_this_cmd_args, arg_index) when line starts with cmd.
fn command_arg_context(slice: &str, cmd: &str) -> Option<(bool, usize)> {
    let trimmed = slice.trim_start();
    if !trimmed.starts_with(cmd) {
        return None;
    }
    let after = &trimmed[cmd.len()..];
    if !after.is_empty() && !after.starts_with(char::is_whitespace) {
        return None;
    }
    let args: Vec<&str> = after.split_whitespace().collect();
    let ends_space = after.ends_with(char::is_whitespace) || after.is_empty();
    let arg_index = if ends_space {
        args.len()
    } else {
        args.len().saturating_sub(1)
    };
    Some((true, arg_index))
}

fn preset_suggestions(options: &[&str], token: &str, start: usize, pos: usize) -> Vec<Suggestion> {
    options
        .iter()
        .filter(|o| o.starts_with(token))
        .map(|o| Suggestion {
            value: (*o).to_string(),
            description: None,
            style: None,
            extra: None,
            span: reedline::Span::new(start, pos),
            append_whitespace: true,
        })
        .collect()
}

fn current_token(slice: &str) -> (usize, &str) {
    let mut start = slice.len();
    for (i, c) in slice.char_indices().rev() {
        if c.is_whitespace() || c == '|' || c == '<' || c == '>' {
            start = i + c.len_utf8();
            break;
        }
        start = i;
    }
    (start, &slice[start..])
}

fn path_suggestions(token: &str, start: usize, pos: usize) -> Vec<Suggestion> {
    let path = Path::new(token);
    let (dir, prefix) = if token.ends_with('/') || token.ends_with('\\') {
        (PathBuf::from(token), String::new())
    } else if token.is_empty() {
        (PathBuf::from("."), String::new())
    } else {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let file = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        (parent, file)
    };

    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(_) => return vec![],
    };

    let mut out = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !prefix.is_empty() && !name.starts_with(&prefix) {
            continue;
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let mut value = if dir == Path::new(".") {
            name.clone()
        } else {
            dir.join(&name).to_string_lossy().into_owned()
        };
        if is_dir && !value.ends_with(std::path::MAIN_SEPARATOR) {
            value.push(std::path::MAIN_SEPARATOR);
        }
        out.push(Suggestion {
            value,
            description: if is_dir { Some("dir".into()) } else { None },
            style: None,
            extra: None,
            span: reedline::Span::new(start, pos),
            append_whitespace: !is_dir,
        });
    }
    out.sort_by(|a, b| a.value.cmp(&b.value));
    out.truncate(40);
    out
}
