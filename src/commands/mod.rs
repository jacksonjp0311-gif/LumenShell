//! Extensible command framework.

mod builtins;

use std::collections::HashMap;

use crate::error::{LumenError, LumenResult};
use crate::shell::ShellSession;

pub use builtins::register_builtins;

/// Result of running a command.
#[derive(Debug)]
pub struct CommandOutput {
    pub exit_code: i32,
    pub message: Option<String>,
}

impl CommandOutput {
    pub fn ok() -> Self {
        Self {
            exit_code: 0,
            message: None,
        }
    }

    pub fn ok_msg(msg: impl Into<String>) -> Self {
        Self {
            exit_code: 0,
            message: Some(msg.into()),
        }
    }

    pub fn err(code: i32, msg: impl Into<String>) -> Self {
        Self {
            exit_code: code,
            message: Some(msg.into()),
        }
    }
}

/// Trait implemented by every built-in (and future plugin) command.
pub trait Command: Send + Sync {
    fn name(&self) -> &str;
    fn aliases(&self) -> &[&str] {
        &[]
    }
    fn summary(&self) -> &str;
    fn help(&self) -> &str {
        self.summary()
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput>;
}

/// Registry of named commands.
pub struct CommandRegistry {
    commands: HashMap<String, Box<dyn Command>>,
    /// alias → canonical name
    aliases: HashMap<String, String>,
}

impl CommandRegistry {
    pub fn new() -> Self {
        Self {
            commands: HashMap::new(),
            aliases: HashMap::new(),
        }
    }

    pub fn register(&mut self, cmd: Box<dyn Command>) {
        let name = cmd.name().to_string();
        for alias in cmd.aliases() {
            self.aliases.insert(alias.to_string(), name.clone());
        }
        self.aliases.insert(name.clone(), name.clone());
        self.commands.insert(name, cmd);
    }

    pub fn get(&self, name: &str) -> Option<&dyn Command> {
        let canonical = self.aliases.get(name).map(|s| s.as_str()).unwrap_or(name);
        self.commands.get(canonical).map(|c| c.as_ref())
    }

    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.commands.keys().map(|s| s.as_str()).collect();
        names.sort_unstable();
        names
    }

    pub fn all(&self) -> Vec<&dyn Command> {
        let mut cmds: Vec<_> = self.commands.values().map(|c| c.as_ref()).collect();
        cmds.sort_by_key(|c| c.name());
        cmds
    }

    pub fn dispatch(
        &self,
        name: &str,
        args: &[String],
        session: &mut ShellSession,
    ) -> LumenResult<CommandOutput> {
        match self.get(name) {
            Some(cmd) => cmd.run(args, session),
            None => Err(LumenError::CommandNotFound(name.to_string())),
        }
    }
}

impl Default for CommandRegistry {
    fn default() -> Self {
        let mut reg = Self::new();
        register_builtins(&mut reg);
        reg
    }
}

/// Simple shell-like tokenizer (handles basic quotes).
///
/// **Windows paths stay intact:** backslash is literal outside quotes
/// (`C:\Users\...` is NOT mangled). Inside double quotes, only `\"` and `\\`
/// are escapes.
pub fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut chars = input.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;

    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
            }
            '"' if !in_single => {
                in_double = !in_double;
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            '\\' if !in_single && in_double => {
                // Inside "...": allow \" and \\
                match chars.peek().copied() {
                    Some('"') | Some('\\') => {
                        current.push(chars.next().unwrap());
                    }
                    Some(other) => {
                        // Keep backslash + char (Windows-friendly even in quotes)
                        current.push('\\');
                        current.push(other);
                        chars.next();
                    }
                    None => current.push('\\'),
                }
            }
            '\\' if !in_single && !in_double => {
                // Outside quotes: always literal (critical for C:\ paths)
                current.push('\\');
            }
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Heuristic: does this look like natural language rather than a command?
pub fn looks_like_natural_language(input: &str) -> bool {
    crate::nl::looks_like_natural_language(input)
}

/// Natural-language → command mapper (v0.2 intent router).
pub fn interpret_natural_language(input: &str) -> Option<Vec<String>> {
    crate::nl::interpret(input).map(|i| i.tokens)
}

/// Natural-language with explanation string for the UI.
pub fn interpret_natural_language_rich(input: &str) -> Option<crate::nl::Intent> {
    crate::nl::interpret(input)
}
