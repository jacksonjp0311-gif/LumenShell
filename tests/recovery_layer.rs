//! Acceptance tests for Lumen v0.8.1 grounded recovery layer.

use lumenshell::commands::{tokenize, CommandRegistry};
use lumenshell::parse_input::{is_blank_or_comment, strip_comments};
use lumenshell::resolve::{
    classify_failure, evidence_missing_executable, needs_phi_interpretation, resolve_tokens,
    try_local_recovery, FailureType, ResolvedKind,
};
use lumenshell::runtime_caps::CapabilityRegistry;
use lumenshell::shell::ShellSession;

#[test]
fn comment_only_is_ignored() {
    assert!(is_blank_or_comment("# comment"));
    assert!(is_blank_or_comment("  # spaced"));
    let stripped = strip_comments("# comment");
    assert!(stripped.trim().is_empty());
}

#[test]
fn quoted_hash_preserved() {
    let line = "echo \"# valid text\"";
    assert_eq!(strip_comments(line), line);
    let tokens = tokenize(&strip_comments(line));
    assert_eq!(tokens, vec!["echo", "# valid text"]);
}

#[test]
fn inline_comment_stripped() {
    let line = "python3 -m http.server 4173 # comment";
    assert_eq!(strip_comments(line), "python3 -m http.server 4173");
    let tokens = tokenize(&strip_comments(line));
    assert_eq!(tokens, vec!["python3", "-m", "http.server", "4173"]);
}

#[test]
fn url_hash_preserved_in_quotes() {
    let line = r#"open "https://example.com/#section""#;
    assert_eq!(strip_comments(line), line);
}

#[test]
fn exit_127_maps_to_executable_not_found() {
    assert_eq!(
        classify_failure(127, Some("command not found: python3"), Some("python3")),
        FailureType::ExecutableNotFound
    );
    assert_eq!(
        FailureType::ExecutableNotFound.as_str(),
        "executable_not_found"
    );
}

#[test]
fn missing_executable_evidence_shape() {
    let caps = CapabilityRegistry::default();
    let ev = evidence_missing_executable(
        "python3 -m http.server 4173",
        "workspace",
        "python3",
        &caps,
    );
    assert_eq!(ev.exit_code, 127);
    assert_eq!(ev.failure_type, Some(FailureType::ExecutableNotFound));
    assert_eq!(ev.missing_executable.as_deref(), Some("python3"));
    let json = ev.compact_json();
    assert!(json.contains("executable_not_found"));
    assert!(json.contains("python3"));
    assert!(json.contains("workspace"));
}

#[test]
fn phi_suppressed_for_missing_python_http_server() {
    let caps = CapabilityRegistry::default();
    let ev = evidence_missing_executable(
        "python3 -m http.server 4173",
        "workspace",
        "python3",
        &caps,
    );
    let rec = try_local_recovery(&ev, &caps).expect("local recovery");
    assert!(rec.suppress_phi);
    assert_eq!(rec.suggest.as_deref(), Some("serve 4173"));
    assert!(!needs_phi_interpretation(&ev, Some(&rec)));
    // Must not invent port-conflict or permission-denied stories
    let joined = rec.lines.join(" ").to_lowercase();
    assert!(!joined.contains("port in use") && !joined.contains("port conflict"));
    assert!(!joined.contains("permission denied") && !joined.contains("access denied"));
}

#[test]
fn resolve_builtin_serve() {
    let reg = CommandRegistry::default();
    let session = ShellSession::new().expect("session");
    let tokens = vec!["serve".into(), "4173".into()];
    let r = resolve_tokens(&tokens, &reg, &session);
    assert_eq!(r.kind, ResolvedKind::Builtin);
}

#[test]
fn resolve_missing_executable() {
    let reg = CommandRegistry::default();
    let session = ShellSession::new().expect("session");
    let name = "definitely_not_a_real_lumen_bin_xyz_999";
    let tokens = vec![name.into()];
    let r = resolve_tokens(&tokens, &reg, &session);
    match r.kind {
        ResolvedKind::MissingExecutable { name: n } => assert_eq!(n, name),
        other => panic!("expected missing, got {other:?}"),
    }
}

#[test]
fn process_line_comment_no_error() {
    let mut session = ShellSession::new().expect("session");
    // Disable watcher so we can assert no PHI side effects needed
    session.watcher_enabled = false;
    let reg = CommandRegistry::default();
    lumenshell::repl::process_line("# comment", &mut session, &reg).expect("ok");
    assert_eq!(session.last_exit, 0);
    assert!(session.last_evidence.is_none());
}

#[test]
fn process_line_missing_exe_classified() {
    let mut session = ShellSession::new().expect("session");
    session.watcher_enabled = false;
    session.permissions.store.process = lumenshell::permissions::Grant::Allow;
    let reg = CommandRegistry::default();
    let name = "definitely_not_a_real_lumen_bin_xyz_999";
    lumenshell::repl::process_line(name, &mut session, &reg).expect("handled");
    assert_eq!(session.last_exit, 127);
    let ev = session.last_evidence.expect("evidence");
    assert_eq!(ev.failure_type, Some(FailureType::ExecutableNotFound));
    assert_eq!(ev.missing_executable.as_deref(), Some(name));
}

#[test]
fn serve_is_registered() {
    let reg = CommandRegistry::default();
    assert!(reg.get("serve").is_some());
    assert!(reg.get("stop").is_some());
}
