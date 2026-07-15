//! Richer natural-language intent router (v0.2).

use once_cell::sync::Lazy;
use regex::Regex;

/// A mapped intent ready for the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Intent {
    pub tokens: Vec<String>,
    pub explanation: String,
}

static RE_GO_TO: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^(?:go|cd|change|switch|move)\s+(?:to|into)\s+(.+)$").unwrap());
static RE_OPEN_DIR: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:open|enter)\s+(?:the\s+)?(?:folder|directory)\s+(.+)$").unwrap()
});
static RE_LIST: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:list|show|display)\s+(?:(?:all|my)\s+)?(?:files?|dirs?|directories|contents?)(?:\s+(?:in|of)\s+(.+))?$").unwrap()
});
static RE_FIND_FILE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:find|search(?:\s+for)?|locate)\s+(?:file\s+)?(.+)$").unwrap()
});
static RE_MAKE_DIR: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)^(?:make|create)\s+(?:a\s+)?(?:folder|directory)\s+(?:called\s+|named\s+)?(.+)$",
    )
    .unwrap()
});
static RE_RUN: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^(?:run|execute|launch)\s+(.+)$").unwrap());
static RE_SET_FLAG: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)^(?:enable|disable|turn\s+on|turn\s+off)\s+(dry[\s-]?run|confirm|adaptive|luminous)$",
    )
    .unwrap()
});
static RE_WHAT_IS: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^what(?:'s| is)\s+(?:the\s+)?(.+?)\??$").unwrap());

/// True if this looks like a question / chat for PHI (not a shell command).
pub fn looks_like_question(input: &str) -> bool {
    let t = input.trim();
    if t.is_empty() || t.starts_with('[') {
        return false;
    }
    if t.ends_with('?') {
        return true;
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    if words.is_empty() {
        return false;
    }
    let first = words[0].to_lowercase();

    // Greetings
    if matches!(first.as_str(), "hey" | "hi" | "hello" | "yo" | "sup") {
        return true;
    }
    // "help me …" is chat; bare "help" / "help <command>" stay shell.
    if first == "help" && words.len() >= 2 {
        let second = words[1].to_lowercase();
        if second == "me" || second == "with" || second == "please" {
            return true;
        }
        // `help perci` / `help forge` are catalog lookups, not chat.
        if is_known_command_head(&second) || second == "commands" {
            return false;
        }
        return true;
    }
    // Question starters with at least 2 words: "what is this"
    if words.len() >= 2
        && matches!(
            first.as_str(),
            "what"
                | "what's"
                | "whats"
                | "where"
                | "where's"
                | "wheres"
                | "how"
                | "why"
                | "who"
                | "when"
                | "which"
                | "can"
                | "could"
                | "would"
                | "should"
                | "is"
                | "are"
                | "do"
                | "does"
                | "did"
                | "please"
                | "explain"
                | "tell"
                | "thanks"
                | "thank"
                | "ok"
                | "okay"
                | "so"
                | "wait"
                | "huh"
                | "hmm"
        )
    {
        return true;
    }
    // Trailing conversational tags
    if words.len() >= 2 {
        let last = words[words.len() - 1].to_lowercase();
        if matches!(
            last.as_str(),
            "right?" | "right" | "yeah?" | "no?" | "ok?" | "okay?"
        ) {
            return true;
        }
    }
    false
}

/// Detect natural language (heuristic).
pub fn looks_like_natural_language(input: &str) -> bool {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return false;
    }
    // Don't treat agent protocol as NL.
    if trimmed.starts_with('[') {
        return false;
    }
    // PowerShell / shell code is never chat.
    if looks_like_powershell(trimmed) || looks_like_shell_code(trimmed) {
        return false;
    }
    // Don't treat clear shell syntax as NL.
    if trimmed.contains('|')
        || trimmed.contains('>')
        || trimmed.contains('<')
        || trimmed.contains('{')
    {
        return false;
    }

    let words: Vec<&str> = trimmed.split_whitespace().collect();
    if words.is_empty() {
        return false;
    }
    let first = words[0].to_lowercase();

    // Real commands (builtin or common external) are never NL chat.
    if is_command_like_head(&first) {
        return false;
    }

    if looks_like_question(trimmed) {
        return true;
    }

    if words.len() < 2 {
        return false;
    }

    // Known shell command heads are never natural language (unless multi-word help/question).
    if is_known_command_head(&first) && !looks_like_question(trimmed) {
        return false;
    }

    const STARTERS: &[&str] = &[
        "what", "where's", "where", "how", "why", "who", "when", "please", "can", "could", "would",
        "show", "list", "find", "tell", "i", "open", "create", "make", "explain", "go", "change",
        "switch", "move", "run", "execute", "launch", "search", "locate", "enable", "disable",
        "turn", "take", "give", "display", "print", "enter", "hey", "hi", "hello", "thanks",
        "thank",
    ];
    if STARTERS
        .iter()
        .any(|s| first == *s || first.starts_with(&format!("{s}'")))
    {
        // "create a file" is NL; bare create without English is rare
        return true;
    }
    if trimmed.ends_with('?') {
        return true;
    }
    // Multi-word English only — never treat `git add --all` style as chat.
    // Require at least one function-word so tooling lines stay commands.
    if words.len() >= 3
        && !trimmed.contains('\\')
        && !trimmed.contains('/')
        && !trimmed.contains('.')
        && !first.starts_with('-')
        && !first.starts_with('$')
        && has_english_glue(&words)
    {
        return true;
    }
    false
}

/// External / shell heads that must never route to PHI chat.
pub fn is_command_like_head(first: &str) -> bool {
    if is_known_command_head(first) {
        return true;
    }
    if looks_like_path_or_exe(first) {
        return true;
    }
    const EXTERNAL: &[&str] = &[
        "git",
        "cargo",
        "rustc",
        "npm",
        "npx",
        "node",
        "python",
        "python3",
        "py",
        "pip",
        "pip3",
        "docker",
        "kubectl",
        "curl",
        "wget",
        "ssh",
        "scp",
        "rsync",
        "make",
        "cmake",
        "go",
        "dotnet",
        "java",
        "javac",
        "mvn",
        "gradle",
        "php",
        "ruby",
        "bundle",
        "composer",
        "code",
        "powershell",
        "pwsh",
        "cmd",
        "bash",
        "sh",
        "zsh",
        "brew",
        "choco",
        "winget",
        "scoop",
        "terraform",
        "aws",
        "az",
        "gcloud",
        "gh",
        "rg",
        "fd",
        "jq",
        "forge",
        "ollama",
        "lumen",
    ];
    EXTERNAL.contains(&first)
}

/// PowerShell pasted into Lumen by mistake.
pub fn looks_like_powershell(input: &str) -> bool {
    let t = input.trim();
    if t.starts_with('$') {
        return true;
    }
    let first = t
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_start_matches('&')
        .to_lowercase();
    matches!(
        first.as_str(),
        "if" | "else"
            | "elseif"
            | "foreach"
            | "while"
            | "function"
            | "param"
            | "switch"
            | "try"
            | "catch"
            | "finally"
            | "throw"
            | "return"
            | "set-location"
            | "get-location"
            | "get-command"
            | "get-childitem"
            | "test-path"
            | "write-host"
            | "write-output"
            | "write-error"
            | "select-object"
            | "where-object"
            | "foreach-object"
            | "invoke-webrequest"
            | "invoke-expression"
            | "new-item"
            | "remove-item"
            | "copy-item"
            | "move-item"
            | "start-process"
            | "stop-process"
    ) || first.starts_with("get-")
        || first.starts_with("set-")
        || first.starts_with("new-")
        || first.starts_with("remove-")
        || first.starts_with("invoke-")
        || first.starts_with("write-")
}

pub fn looks_like_shell_code(input: &str) -> bool {
    let t = input.trim();
    // assignment / expansion
    if t.contains("=$") || t.contains("$(") || t.contains("${") {
        return true;
    }
    // `export FOO=` bash
    let first = t.split_whitespace().next().unwrap_or("").to_lowercase();
    matches!(
        first.as_str(),
        "export" | "unset" | "source" | "alias" | "eval" | "sudo" | "nohup"
    )
}

fn has_english_glue(words: &[&str]) -> bool {
    const GLUE: &[&str] = &[
        "a", "an", "the", "to", "for", "of", "in", "on", "at", "is", "are", "was", "were", "be",
        "been", "with", "from", "this", "that", "it", "my", "your", "me", "you", "we", "and", "or",
        "but", "if", "then", "so", "do", "did", "does", "can", "could", "would", "should",
        "please", "how", "what", "why", "when", "where", "who",
    ];
    words
        .iter()
        .any(|w| GLUE.contains(&w.to_lowercase().as_str()))
}

/// Known first tokens that are Lumen / shell commands (not free chat).
pub fn is_known_command_head(first: &str) -> bool {
    const COMMANDS: &[&str] = &[
        "help",
        "about",
        "mission",
        "status",
        "exit",
        "quit",
        "clear",
        "cls",
        "pwd",
        "cd",
        "ls",
        "dir",
        "echo",
        "history",
        "set",
        "alias",
        "audit",
        "which",
        "exec",
        "env",
        "prefs",
        "protocol",
        "install",
        "theme",
        "jobs",
        "job",
        "plugins",
        "plugin",
        "agent",
        "agents",
        "channel",
        "perm",
        "permissions",
        "perms",
        "sys",
        "system",
        "host",
        "net",
        "network",
        "desktop",
        "desk",
        "mesh",
        "connect",
        "interconnect",
        "link",
        "setvar",
        "var",
        "let",
        "vars",
        "sleep",
        "loops",
        "inc",
        "dec",
        "repeat",
        "for",
        "while",
        "each",
        "loop",
        "break",
        "continue",
        "pulse",
        "map",
        "inventory",
        "inv",
        "discover",
        "caps",
        "evolve",
        "find",
        "tree",
        "search",
        "grep",
        "cat",
        "read",
        "write",
        "mkdir",
        "rm",
        "cp",
        "mv",
        "touch",
        "stat",
        "head",
        "count",
        "procs",
        "ps",
        "json",
        "get",
        "where",
        "filter",
        "last",
        "table",
        "remember",
        "recall",
        "forget",
        "note",
        "ctx",
        "context",
        "recipe",
        "recipes",
        "pin",
        "jump",
        "z",
        "todo",
        "project",
        "http",
        "curl",
        "time",
        "snapshot",
        "snap",
        "checkpoint",
        "revert",
        "rollback",
        "restore",
        "mind",
        "phi",
        "watch",
        "watcher",
        "api",
        "provider",
        "providers",
        "models",
        "cortex",
        "hippo",
        "hippocampus",
        "forge",
        "rna",
        "align",
        "nexus",
        "aware",
        "lessons",
        "lesson",
        "bridge",
        "serve",
        "stop",
        "perci",
        "bitwork",
        "flow",
        "conductor",
        "lflow",
        "drive",
        "daily",
        "morning",
        "board",
        "quest",
        "research",
        "lab",
        "horizon",
        "constitution",
        "charter",
        "law",
        "selfmod",
        "self-mod",
        "h4",
    ];
    COMMANDS.contains(&first)
}

/// Looks like a filesystem / executable path, not chat.
pub fn looks_like_path_or_exe(token: &str) -> bool {
    token.contains('\\')
        || token.contains('/')
        || token.ends_with(".exe")
        || token.ends_with(".cmd")
        || token.ends_with(".bat")
        || token.ends_with(".ps1")
        || token.starts_with('.')
        || (token.len() >= 2 && token.as_bytes()[1] == b':') // C:
}

/// Map natural language to a shell **action**.
/// Conversational questions (who are you, what can you do, …) return `None`
/// so PHI answers — we no longer dump the full help table on every chat.
pub fn interpret(input: &str) -> Option<Intent> {
    let trimmed = input.trim().trim_end_matches('?');
    let lower = trimmed.to_lowercase();

    // Explicit command dumps only when the user asks for the command list itself
    if matches_exact(
        &lower,
        &[
            "show commands",
            "list commands",
            "show help",
            "show all commands",
            "list all commands",
        ],
    ) || lower == "help"
    {
        return Some(Intent {
            tokens: vec!["help".into()],
            explanation: "help".into(),
        });
    }
    if matches_exact(&lower, &["show mission", "mission", "the mission"]) {
        return Some(Intent {
            tokens: vec!["mission".into()],
            explanation: "mission".into(),
        });
    }
    if matches_exact(
        &lower,
        &["session status", "show status", "shell status", "status"],
    ) {
        return Some(Intent {
            tokens: vec!["status".into()],
            explanation: "status".into(),
        });
    }
    // Bare about box only on explicit about request
    if matches_exact(
        &lower,
        &["about", "about lumen", "about lumenshell", "show about"],
    ) {
        return Some(Intent {
            tokens: vec!["about".into()],
            explanation: "about".into(),
        });
    }

    // Location → pwd (action)
    if matches_exact(
        &lower,
        &[
            "where am i",
            "where am i right now",
            "current directory",
            "what directory am i in",
            "what's my path",
            "whats my path",
            "print working directory",
            "show cwd",
            "show path",
            "pwd",
        ],
    ) {
        return Some(Intent {
            tokens: vec!["pwd".into()],
            explanation: "pwd".into(),
        });
    }

    // Clear
    if matches_any(
        &lower,
        &["clear screen", "clear the screen", "wipe screen", "cls"],
    ) {
        return Some(Intent {
            tokens: vec!["clear".into()],
            explanation: "clear".into(),
        });
    }

    // Install / desktop
    if matches_any(
        &lower,
        &[
            "install desktop icon",
            "add desktop shortcut",
            "put icon on desktop",
            "create desktop shortcut",
            "install lumen",
        ],
    ) {
        return Some(Intent {
            tokens: vec!["install".into()],
            explanation: "install".into(),
        });
    }

    // Protocol help
    if matches_any(
        &lower,
        &[
            "how do agents work",
            "agent protocol",
            "show protocol",
            "ai protocol",
        ],
    ) {
        return Some(Intent {
            tokens: vec!["protocol".into()],
            explanation: "protocol".into(),
        });
    }

    // Audit
    if matches_any(&lower, &["show audit", "audit log", "show audit log"]) {
        return Some(Intent {
            tokens: vec!["audit".into()],
            explanation: "audit".into(),
        });
    }

    // Preferences
    if matches_any(
        &lower,
        &[
            "show preferences",
            "show prefs",
            "my preferences",
            "usage stats",
        ],
    ) {
        return Some(Intent {
            tokens: vec!["prefs".into()],
            explanation: "prefs".into(),
        });
    }

    // History
    if matches_any(
        &lower,
        &["show history", "command history", "what did i run"],
    ) {
        return Some(Intent {
            tokens: vec!["history".into()],
            explanation: "history".into(),
        });
    }

    // Enable / disable flags
    if let Some(caps) = RE_SET_FLAG.captures(trimmed) {
        let raw = caps
            .get(0)
            .map(|m| m.as_str().to_lowercase())
            .unwrap_or_default();
        let key = caps
            .get(1)
            .map(|m| {
                m.as_str()
                    .to_lowercase()
                    .replace('-', "_")
                    .replace(' ', "_")
            })
            .unwrap_or_default();
        let key = match key.as_str() {
            "dry_run" | "dryrun" => "dry_run",
            other => other,
        };
        let val = if raw.starts_with("enable") || raw.contains("turn on") {
            "true"
        } else {
            "false"
        };
        return Some(Intent {
            tokens: vec!["set".into(), key.into(), val.into()],
            explanation: format!("set {key} {val}"),
        });
    }

    // cd patterns
    if let Some(caps) = RE_GO_TO.captures(trimmed) {
        let path = clean_path(caps.get(1).map(|m| m.as_str()).unwrap_or(""));
        if !path.is_empty() {
            return Some(Intent {
                tokens: vec!["cd".into(), path.clone()],
                explanation: format!("cd {path}"),
            });
        }
    }
    if let Some(caps) = RE_OPEN_DIR.captures(trimmed) {
        let path = clean_path(caps.get(1).map(|m| m.as_str()).unwrap_or(""));
        if !path.is_empty() {
            return Some(Intent {
                tokens: vec!["cd".into(), path.clone()],
                explanation: format!("cd {path}"),
            });
        }
    }
    if lower == "go home" || lower == "take me home" {
        return Some(Intent {
            tokens: vec!["cd".into(), "~".into()],
            explanation: "cd ~".into(),
        });
    }

    // list files
    if let Some(caps) = RE_LIST.captures(trimmed) {
        let mut tokens = vec!["ls".into()];
        if let Some(m) = caps.get(1) {
            let p = clean_path(m.as_str());
            if !p.is_empty() {
                tokens.push(p);
            }
        }
        return Some(Intent {
            explanation: tokens.join(" "),
            tokens,
        });
    }
    if matches_any(
        &lower,
        &[
            "what's here",
            "whats here",
            "what is here",
            "show files",
            "list files please",
            "list the files",
        ],
    ) {
        return Some(Intent {
            tokens: vec!["ls".into()],
            explanation: "ls".into(),
        });
    }

    // make directory → mkdir via exec-like: we use a small builtin path later;
    // for now map to external mkdir on Windows/Linux.
    if let Some(caps) = RE_MAKE_DIR.captures(trimmed) {
        let name = clean_path(caps.get(1).map(|m| m.as_str()).unwrap_or(""));
        if !name.is_empty() {
            #[cfg(windows)]
            {
                return Some(Intent {
                    tokens: vec!["mkdir".into(), name.clone()],
                    explanation: format!("mkdir {name}"),
                });
            }
            #[cfg(not(windows))]
            {
                return Some(Intent {
                    tokens: vec!["mkdir".into(), name.clone()],
                    explanation: format!("mkdir {name}"),
                });
            }
        }
    }

    // run / execute
    if let Some(caps) = RE_RUN.captures(trimmed) {
        let rest = caps.get(1).map(|m| m.as_str().trim()).unwrap_or("");
        if !rest.is_empty() {
            let tokens = crate::commands::tokenize(rest);
            if !tokens.is_empty() {
                return Some(Intent {
                    explanation: tokens.join(" "),
                    tokens,
                });
            }
        }
    }

    // find file → which or ls heuristic
    if let Some(caps) = RE_FIND_FILE.captures(trimmed) {
        let q = clean_path(caps.get(1).map(|m| m.as_str()).unwrap_or(""));
        if !q.is_empty() {
            return Some(Intent {
                tokens: vec!["which".into(), q.clone()],
                explanation: format!("which {q}"),
            });
        }
    }

    // what is X — only map clear *actions*; identity/chat stays for PHI
    if let Some(caps) = RE_WHAT_IS.captures(trimmed) {
        let subject = caps
            .get(1)
            .map(|m| m.as_str().trim().to_lowercase())
            .unwrap_or_default();
        match subject.as_str() {
            "cwd" | "directory" | "working directory" | "path" | "my path" | "my directory"
            | "the cwd" => {
                return Some(Intent {
                    tokens: vec!["pwd".into()],
                    explanation: "pwd".into(),
                });
            }
            "protocol" | "agent protocol" => {
                return Some(Intent {
                    tokens: vec!["protocol".into()],
                    explanation: "protocol".into(),
                });
            }
            "pulse" | "a pulse" | "the pulse" => {
                return Some(Intent {
                    tokens: vec!["pulse".into()],
                    explanation: "pulse".into(),
                });
            }
            // "what is this", "what is lumen", "what type system" → PHI
            _ => {}
        }
    }

    None
}

/// Exact phrase match (no prefix traps like "what is this" ⊂ "what is this system").
fn matches_exact(lower: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| lower == *p)
}

fn matches_any(lower: &str, phrases: &[&str]) -> bool {
    // Word-boundary safe: exact, or phrase + space (not bare starts_with).
    phrases
        .iter()
        .any(|p| lower == *p || lower.starts_with(&format!("{p} ")))
}

fn clean_path(s: &str) -> String {
    s.trim()
        .trim_matches('"')
        .trim_matches('\'')
        .trim_end_matches('.')
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_am_i() {
        let i = interpret("where am I right now?").unwrap();
        assert_eq!(i.tokens, vec!["pwd"]);
    }

    #[test]
    fn list_files() {
        let i = interpret("list files please").unwrap();
        assert_eq!(i.tokens, vec!["ls"]);
    }

    #[test]
    fn go_to_path() {
        let i = interpret("go to ~/Documents").unwrap();
        assert_eq!(i.tokens[0], "cd");
        assert!(i.tokens[1].contains("Documents"));
    }

    #[test]
    fn enable_dry_run() {
        let i = interpret("enable dry run").unwrap();
        assert_eq!(i.tokens, vec!["set", "dry_run", "true"]);
    }

    #[test]
    fn install_desktop() {
        let i = interpret("put icon on desktop").unwrap();
        assert_eq!(i.tokens, vec!["install"]);
    }

    #[test]
    fn chat_not_help_table() {
        // These must NOT steal the conversation into help/about
        assert!(interpret("what can you do").is_none());
        assert!(interpret("what can you do?").is_none());
        assert!(interpret("who are you").is_none());
        assert!(interpret("what type system are you").is_none());
        assert!(interpret("what is this system").is_none());
        assert!(interpret("can you see my system").is_none());
        assert!(looks_like_question("what can you do"));
        assert!(looks_like_question("who are you"));
        assert!(looks_like_question("did that work?"));
        assert!(looks_like_question("Whats going on why didnt you answer?"));
        assert!(!looks_like_natural_language("git add --all"));
        assert!(!looks_like_natural_language("git status"));
        assert!(looks_like_powershell("$RepoPath = \"C:\\\\tmp\""));
        assert!(looks_like_powershell("Write-Host \"hi\""));
        assert!(is_command_like_head("git"));
        assert!(is_command_like_head("cargo"));
    }

    #[test]
    fn explicit_help_still_maps() {
        let i = interpret("list commands").unwrap();
        assert_eq!(i.tokens, vec!["help"]);
    }
}
