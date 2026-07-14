//! Integration-style tests for the agent protocol, tokenizer, NL, and pipelines.

use lumenshell::commands::{tokenize, interpret_natural_language};
use lumenshell::nl;
use lumenshell::pipeline::{has_pipeline_syntax, parse_pipeline};
use lumenshell::protocol::{format_agent_message, parse_agent_message};

#[test]
fn agent_protocol_full_example() {
    let input = r#"[AGENT:lumen-bot]
intent: show workspace files
context: first look at the project
action: ls
governance: dry_run=true confirm=false
"#;
    let msg = parse_agent_message(input).expect("parse");
    assert_eq!(msg.agent, "lumen-bot");
    assert_eq!(msg.action.as_deref(), Some("ls"));
    assert_eq!(msg.dry_run(), Some(true));

    let formatted = format_agent_message(&msg);
    assert!(formatted.contains("[AGENT:lumen-bot]"));
    assert!(formatted.contains("action: ls"));
}

#[test]
fn tokenize_quotes() {
    let tokens = tokenize(r#"echo "hello world" 'x y'"#);
    assert_eq!(tokens, vec!["echo", "hello world", "x y"]);
}

#[test]
fn tokenize_windows_path_keeps_backslashes() {
    let tokens = tokenize(r#"C:\Users\jacks\LumenShell\run.cmd -c echo"#);
    assert_eq!(
        tokens[0],
        r"C:\Users\jacks\LumenShell\run.cmd",
        "backslash must not be eaten as escape"
    );
    assert_eq!(tokens[1], "-c");
    assert_eq!(tokens[2], "echo");
}

#[test]
fn natural_language_pwd() {
    let mapped = interpret_natural_language("where am I right now?").unwrap();
    assert_eq!(mapped, vec!["pwd"]);
}

#[test]
fn natural_language_ls() {
    let mapped = interpret_natural_language("list files please").unwrap();
    assert_eq!(mapped, vec!["ls"]);
}

#[test]
fn natural_language_install() {
    let intent = nl::interpret("put icon on desktop").unwrap();
    assert_eq!(intent.tokens, vec!["install"]);
}

#[test]
fn pipeline_parse_pipe() {
    assert!(has_pipeline_syntax("echo hi | more"));
    let p = parse_pipeline("echo hello | findstr h").unwrap();
    assert_eq!(p.stages.len(), 2);
}

#[test]
fn pipeline_redirect() {
    let p = parse_pipeline("echo hi > out.txt").unwrap();
    assert!(p.stages[0].stdout_file.is_some());
}
