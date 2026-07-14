//! Terminal detection helpers — avoid hanging on piped / non-interactive stdin.

use std::io::{self, IsTerminal};

/// True when stdin is an interactive terminal (user can hit Enter).
pub fn stdin_is_tty() -> bool {
    io::stdin().is_terminal()
}

/// True when stdout is a real console (colors OK).
pub fn stdout_is_tty() -> bool {
    io::stdout().is_terminal()
}

/// True when transient status animation can safely rewrite stderr.
pub fn stderr_is_tty() -> bool {
    io::stderr().is_terminal()
}
