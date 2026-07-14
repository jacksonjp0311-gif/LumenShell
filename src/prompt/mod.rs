//! Brand prompt with a living cybernetic face.
//!
//! Shape:  `◈ ✦ Lumen · PHI · project [main ✓] ▸`
//! - Face (◈/◌) — mind watch on/off, aloe when awake
//! - Star + Lumen — brand cyan
//! - · NAME — active mind voice (PHI / GROK / …), aloe
//! - · dir [branch dirty] — workspace context
//! - ▸/▹ — last exit (ok / err)
//!
//! All state is already in-memory — zero network, no measurable latency.

use nu_ansi_term::Style;
use reedline::{Prompt, PromptEditMode, PromptHistorySearch, PromptHistorySearchStatus};
use std::borrow::Cow;

use crate::providers::ProviderKind;
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

/// Snapshot of prompt face (cheap clone for reedline).
#[derive(Debug, Clone)]
pub struct LumenPrompt {
    pub last_exit: i32,
    pub luminous: bool,
    /// Mind watch is active (enabled + not Off).
    pub mind_awake: bool,
    /// Display name: PHI, GROK, …
    pub mind_name: String,
    /// Soft signal that cortex has memories (not a count dump).
    pub cortex_alive: bool,
    /// Current directory basename.
    pub dir: String,
    /// Git branch when inside a repo.
    pub git_branch: Option<String>,
    /// Dirty working tree.
    pub git_dirty: bool,
}

impl LumenPrompt {
    pub fn from_session(session: &ShellSession) -> Self {
        let mind_awake = session.watcher_enabled && session.watcher_provider != ProviderKind::Off;
        Self {
            last_exit: session.last_exit,
            luminous: session.config.luminous_prompt,
            mind_awake,
            mind_name: session.mind_name(),
            cortex_alive: !session.cortex.events.is_empty(),
            dir: session.prompt_dir.clone(),
            git_branch: session.git_branch.clone(),
            git_dirty: session.git_dirty,
        }
    }

    fn left_plain(&self) -> String {
        let face = if self.mind_awake { "◈" } else { "◌" };
        let tri = if self.last_exit == 0 { "▸" } else { "▹" };
        let place = place_segment_plain(&self.dir, self.git_branch.as_deref(), self.git_dirty);
        if self.mind_awake {
            format!("{face} * Lumen · {} · {place} {tri} ", self.mind_name)
        } else {
            format!("{face} * Lumen · {place} {tri} ")
        }
    }
}

impl Prompt for LumenPrompt {
    fn render_prompt_left(&self) -> Cow<'_, str> {
        if !self.luminous {
            return Cow::Owned(self.left_plain());
        }
        Cow::Owned(render_face(
            self.last_exit,
            self.mind_awake,
            &self.mind_name,
            self.cortex_alive,
            &self.dir,
            self.git_branch.as_deref(),
            self.git_dirty,
        ))
    }

    fn render_prompt_right(&self) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    fn render_prompt_indicator(&self, _edit_mode: PromptEditMode) -> Cow<'_, str> {
        Cow::Borrowed("")
    }

    fn render_prompt_multiline_indicator(&self) -> Cow<'_, str> {
        let s = Style::new().fg(LumenTheme::dim()).paint("… ").to_string();
        Cow::Owned(s)
    }

    fn render_prompt_history_search_indicator(
        &self,
        history_search: PromptHistorySearch,
    ) -> Cow<'_, str> {
        let prefix = match history_search.status {
            PromptHistorySearchStatus::Passing => "",
            PromptHistorySearchStatus::Failing => "failing ",
        };
        let s = LumenTheme::muted()
            .paint(format!(
                "({}reverse-search: {}) ",
                prefix, history_search.term
            ))
            .to_string();
        Cow::Owned(s)
    }
}

fn place_segment_plain(dir: &str, branch: Option<&str>, dirty: bool) -> String {
    match branch {
        Some(b) => {
            let mark = if dirty { "*" } else { "✓" };
            format!("{dir} [{b} {mark}]")
        }
        None => dir.to_string(),
    }
}

/// Shared face renderer for basic REPL + reedline.
pub fn render_face(
    last_exit: i32,
    mind_awake: bool,
    mind_name: &str,
    cortex_alive: bool,
    dir: &str,
    git_branch: Option<&str>,
    git_dirty: bool,
) -> String {
    let brand = LumenTheme::prompt_name();
    let tri = if last_exit == 0 { "▸" } else { "▹" };
    let tri_style = if last_exit == 0 {
        LumenTheme::prompt_status_ok()
    } else {
        LumenTheme::prompt_status_err()
    };

    // Face: open eye when mind is watching; dim hollow when off.
    let face = if mind_awake {
        LumenTheme::aloe_bold().paint("◈")
    } else {
        LumenTheme::muted().paint("◌")
    };

    // Cortex pulse — tiny aloe spark if memories exist (alive, not noisy).
    let cortex = if cortex_alive {
        format!("{}", LumenTheme::aloe_style().paint("·"))
    } else {
        format!("{}", LumenTheme::muted().paint("·"))
    };

    let place = render_place(dir, git_branch, git_dirty);

    if mind_awake {
        format!(
            "{} {} {} {} {} {} {} ",
            face,
            brand.paint("✦"),
            brand.paint("Lumen"),
            cortex,
            LumenTheme::aloe_bold().paint(mind_name),
            place,
            tri_style.paint(tri),
        )
    } else {
        format!(
            "{} {} {} {} {} ",
            face,
            brand.paint("✦"),
            brand.paint("Lumen"),
            place,
            tri_style.paint(tri),
        )
    }
}

fn render_place(dir: &str, git_branch: Option<&str>, git_dirty: bool) -> String {
    let dir_s = LumenTheme::prompt_path().paint(dir).to_string();
    match git_branch {
        Some(branch) => {
            let mark = if git_dirty {
                LumenTheme::warn_style().paint("*").to_string()
            } else {
                LumenTheme::success_style().paint("✓").to_string()
            };
            format!(
                "{} {}{} {} {}{}",
                LumenTheme::muted().paint("·"),
                dir_s,
                LumenTheme::muted().paint(" ["),
                LumenTheme::body().paint(branch),
                mark,
                LumenTheme::muted().paint("]"),
            )
        }
        None => {
            format!("{} {}", LumenTheme::muted().paint("·"), dir_s)
        }
    }
}

/// Print the basic (non-reedline) prompt to stderr.
pub fn print_basic(session: &ShellSession) {
    use std::io::{self, Write};

    if session.config.luminous_prompt && crate::tty::stdout_is_tty() {
        let face = LumenPrompt::from_session(session);
        eprint!(
            "{}",
            render_face(
                face.last_exit,
                face.mind_awake,
                &face.mind_name,
                face.cortex_alive,
                &face.dir,
                face.git_branch.as_deref(),
                face.git_dirty,
            )
        );
    } else {
        let face = LumenPrompt::from_session(session);
        eprint!("{}", face.left_plain());
    }
    let _ = io::stderr().flush();
}
