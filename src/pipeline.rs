//! Simple pipelines and redirections for LumenShell 0.2.
//!
//! Supports:
//! - `cmd1 | cmd2 | cmd3`  (external commands get real OS pipes)
//! - `cmd > file` / `cmd >> file`  (stdout redirect)
//! - `cmd < file`  (stdin redirect)
//!
//! Built-ins in a multi-stage pipeline run with captured stdout when possible.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::commands::{tokenize, CommandOutput, CommandRegistry};
use crate::error::{LumenError, LumenResult};
use crate::shell::ShellSession;

/// One stage in a pipeline.
#[derive(Debug, Clone)]
pub struct Stage {
    pub tokens: Vec<String>,
    pub stdin_file: Option<PathBuf>,
    pub stdout_file: Option<(PathBuf, bool)>, // path, append
}

/// A full line: zero or more stages joined by `|`.
#[derive(Debug, Clone)]
pub struct Pipeline {
    pub stages: Vec<Stage>,
}

/// Parse a command line into a pipeline (respects quotes).
pub fn parse_pipeline(input: &str) -> LumenResult<Pipeline> {
    let segments = split_unquoted(input, '|');
    if segments.is_empty() {
        return Err(LumenError::InvalidArgs("empty pipeline".into()));
    }

    let mut stages = Vec::new();
    for seg in segments {
        stages.push(parse_stage(&seg)?);
    }
    Ok(Pipeline { stages })
}

fn parse_stage(seg: &str) -> LumenResult<Stage> {
    // Extract redirects then tokenize the remainder.
    let mut stdin_file = None;
    let mut stdout_file = None;

    // Work on a copy for scanning redirects outside quotes.
    let mut cleaned = String::new();
    let mut chars = seg.chars().peekable();
    let mut in_single = false;
    let mut in_double = false;

    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
                cleaned.push(c);
            }
            '"' if !in_single => {
                in_double = !in_double;
                cleaned.push(c);
            }
            '>' if !in_single && !in_double => {
                let append = chars.peek() == Some(&'>');
                if append {
                    chars.next();
                }
                skip_ws(&mut chars);
                let path = read_path_token(&mut chars)?;
                stdout_file = Some((PathBuf::from(path), append));
            }
            '<' if !in_single && !in_double => {
                skip_ws(&mut chars);
                let path = read_path_token(&mut chars)?;
                stdin_file = Some(PathBuf::from(path));
            }
            _ => cleaned.push(c),
        }
    }

    let tokens = tokenize(cleaned.trim());
    if tokens.is_empty() {
        return Err(LumenError::InvalidArgs("empty pipeline stage".into()));
    }

    Ok(Stage {
        tokens,
        stdin_file,
        stdout_file,
    })
}

fn skip_ws(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    while chars.peek().is_some_and(|c| c.is_whitespace()) {
        chars.next();
    }
}

fn read_path_token(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> LumenResult<String> {
    skip_ws(chars);
    let mut out = String::new();
    let mut in_single = false;
    let mut in_double = false;
    while let Some(&c) = chars.peek() {
        match c {
            '\'' if !in_double => {
                chars.next();
                in_single = !in_single;
            }
            '"' if !in_single => {
                chars.next();
                in_double = !in_double;
            }
            c if c.is_whitespace() && !in_single && !in_double => break,
            '|' | '<' | '>' if !in_single && !in_double => break,
            _ => {
                out.push(c);
                chars.next();
            }
        }
    }
    if out.is_empty() {
        return Err(LumenError::InvalidArgs("redirect missing path".into()));
    }
    Ok(out)
}

/// Split `input` on `sep` when not inside quotes.
pub fn split_unquoted(input: &str, sep: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    for c in input.chars() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
                current.push(c);
            }
            '"' if !in_single => {
                in_double = !in_double;
                current.push(c);
            }
            c if c == sep && !in_single && !in_double => {
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(c),
        }
    }
    parts.push(current);
    parts
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// True if the line uses pipe or redirect syntax.
pub fn has_pipeline_syntax(input: &str) -> bool {
    let mut in_single = false;
    let mut in_double = false;
    for c in input.chars() {
        match c {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '|' | '<' | '>' if !in_single && !in_double => return true,
            _ => {}
        }
    }
    false
}

/// Execute a parsed pipeline.
pub fn run_pipeline(
    pipeline: &Pipeline,
    session: &mut ShellSession,
    registry: &CommandRegistry,
) -> LumenResult<i32> {
    if pipeline.stages.len() == 1 {
        return run_single(&pipeline.stages[0], session, registry, None, true);
    }

    // Multi-stage: chain via captured strings for mixed builtin/external safety.
    let mut carry: Option<Vec<u8>> = None;
    let last = pipeline.stages.len() - 1;
    let mut code = 0;

    for (i, stage) in pipeline.stages.iter().enumerate() {
        let is_last = i == last;
        let (exit, stdout) = run_stage_captured(stage, session, registry, carry.take(), is_last)?;
        code = exit;
        if !is_last {
            carry = Some(stdout);
        }
        if code != 0 && !is_last {
            // Stop the pipeline on failure (like pipefail-lite).
            break;
        }
    }
    Ok(code)
}

fn run_single(
    stage: &Stage,
    session: &mut ShellSession,
    registry: &CommandRegistry,
    stdin_data: Option<Vec<u8>>,
    write_to_console: bool,
) -> LumenResult<i32> {
    let (code, out) = run_stage_captured(stage, session, registry, stdin_data, write_to_console)?;
    if write_to_console && stage.stdout_file.is_none() && !out.is_empty() {
        // Already written inside for console path when applicable.
    }
    Ok(code)
}

fn run_stage_captured(
    stage: &Stage,
    session: &mut ShellSession,
    registry: &CommandRegistry,
    stdin_data: Option<Vec<u8>>,
    emit_console: bool,
) -> LumenResult<(i32, Vec<u8>)> {
    let name = &stage.tokens[0];
    let args = &stage.tokens[1..];

    // Resolve stdin bytes.
    let stdin_bytes = if let Some(ref path) = stage.stdin_file {
        let mut f = File::open(path)
            .map_err(|e| LumenError::Other(format!("cannot open {}: {e}", path.display())))?;
        let mut buf = Vec::new();
        f.read_to_end(&mut buf)?;
        Some(buf)
    } else {
        stdin_data
    };

    let output = if registry.get(name).is_some() {
        run_builtin_captured(name, args, session, registry, stdin_bytes.as_deref())?
    } else {
        run_external_captured(name, args, stdin_bytes.as_deref())?
    };

    // Apply stdout redirect or emit.
    if let Some((ref path, append)) = stage.stdout_file {
        let mut f = if append {
            OpenOptions::new().create(true).append(true).open(path)
        } else {
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(path)
        }
        .map_err(|e| LumenError::Other(format!("cannot write {}: {e}", path.display())))?;
        f.write_all(&output.stdout)?;
        Ok((output.exit_code, Vec::new()))
    } else if emit_console {
        if !output.stdout.is_empty() {
            let _ = io::stdout().write_all(&output.stdout);
            let _ = io::stdout().flush();
        }
        Ok((output.exit_code, output.stdout))
    } else {
        Ok((output.exit_code, output.stdout))
    }
}

struct Captured {
    exit_code: i32,
    stdout: Vec<u8>,
}

fn run_builtin_captured(
    name: &str,
    args: &[String],
    session: &mut ShellSession,
    registry: &CommandRegistry,
    stdin: Option<&[u8]>,
) -> LumenResult<Captured> {
    // Capture stdout of the builtin by temporarily redirecting print via a
    // thread-local is overkill — for 0.2 we re-run known pure builtins and
    // for others capture via a simple approach: only external capture is perfect;
    // builtins still print to real stdout. For pipe-from-builtin, we use
    // specialized cases.
    let _ = stdin; // reserved for future interactive builtins

    // Special pure-ish builtins for pipelines.
    match name {
        "echo" => {
            let mut s = args.join(" ");
            s.push('\n');
            return Ok(Captured {
                exit_code: 0,
                stdout: s.into_bytes(),
            });
        }
        "pwd" => {
            let mut s = session.cwd.display().to_string();
            s.push('\n');
            return Ok(Captured {
                exit_code: 0,
                stdout: s.into_bytes(),
            });
        }
        _ => {}
    }

    // Fall back: run normally (writes to console) — empty capture for next stage.
    match registry.dispatch(name, args, session) {
        Ok(CommandOutput { exit_code, message }) => {
            let stdout = message
                .map(|m| {
                    let mut b = m.into_bytes();
                    b.push(b'\n');
                    b
                })
                .unwrap_or_default();
            Ok(Captured { exit_code, stdout })
        }
        Err(e) => Ok(Captured {
            exit_code: 1,
            stdout: format!("{e}\n").into_bytes(),
        }),
    }
}

fn run_external_captured(
    program: &str,
    args: &[String],
    stdin: Option<&[u8]>,
) -> LumenResult<Captured> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::inherit());
    if stdin.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::inherit());
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Captured {
                exit_code: 127,
                stdout: format!("command not found: {program}\n").into_bytes(),
            });
        }
        Err(e) => {
            return Err(LumenError::Other(format!("failed to run '{program}': {e}")));
        }
    };

    if let Some(data) = stdin {
        if let Some(mut sin) = child.stdin.take() {
            let _ = sin.write_all(data);
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|e| LumenError::Other(format!("wait failed: {e}")))?;

    Ok(Captured {
        exit_code: output.status.code().unwrap_or(1),
        stdout: output.stdout,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_simple_pipe() {
        let p = parse_pipeline("echo hello | something").unwrap();
        assert_eq!(p.stages.len(), 2);
        assert_eq!(p.stages[0].tokens, vec!["echo", "hello"]);
    }

    #[test]
    fn parse_redirect_out() {
        let p = parse_pipeline("echo hi > out.txt").unwrap();
        assert_eq!(p.stages.len(), 1);
        assert!(p.stages[0].stdout_file.is_some());
        let (path, append) = p.stages[0].stdout_file.as_ref().unwrap();
        assert_eq!(path, &PathBuf::from("out.txt"));
        assert!(!append);
    }

    #[test]
    fn parse_append_and_stdin() {
        let p = parse_pipeline("cat < in.txt >> out.txt").unwrap();
        assert!(p.stages[0].stdin_file.is_some());
        assert_eq!(p.stages[0].stdout_file.as_ref().unwrap().1, true);
    }

    #[test]
    fn quoted_pipe_not_split() {
        let p = parse_pipeline(r#"echo "a|b""#).unwrap();
        assert_eq!(p.stages.len(), 1);
        assert_eq!(p.stages[0].tokens, vec!["echo", "a|b"]);
    }
}
