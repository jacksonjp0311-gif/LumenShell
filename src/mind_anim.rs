//! Mind thinking animation — single-line DNA double helix.
//!
//! Windows-safe rules:
//! - ONE line, stdout only (same stream as the reply)
//! - No multi-line cursor moves, no `\x1b[2K` alone
//! - Fixed-width space pad every frame so glyphs never leak
//! - No "PHI" badge here — the reply header is the only badge
//! - Re-entrancy safe: concurrent calls share one spinner or no-op

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use unicode_width::UnicodeWidthStr;

use crate::theme::LumenTheme;

const LINE_COLS: usize = 72;

/// True while any helix is running (prevents stacked animations).
static ANIM_LOCK: AtomicBool = AtomicBool::new(false);

/// Run `work` while a DNA helix spins on **stdout**. Always wipes after.
pub fn with_helix<F, T>(_mind_name: &str, work: F) -> T
where
    F: FnOnce() -> T + Send,
    T: Send,
{
    if !crate::tty::stdout_is_tty() {
        return work();
    }

    // If something already animating, just run work silently (no second PHI line)
    let got_lock = ANIM_LOCK
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok();

    let done = Arc::new(AtomicBool::new(false));
    let handle = if got_lock {
        let flag = done.clone();
        Some(thread::spawn(move || spin_helix(&flag)))
    } else {
        None
    };

    let result = work();

    done.store(true, Ordering::SeqCst);
    if let Some(h) = handle {
        let _ = h.join();
        wipe_line();
        // finish the spinner line so next println starts clean
        println!();
        ANIM_LOCK.store(false, Ordering::SeqCst);
    }

    result
}

fn spin_helix(flag: &AtomicBool) {
    let whispers = [
        "unzipping",
        "base-pair",
        "polymerase",
        "crossover",
        "annealing",
        "coherence",
        "transcribe",
        "geometry",
    ];
    let mut phase: u32 = 0;

    while !flag.load(Ordering::Relaxed) {
        let body = helix_segment(phase);
        let whisper = whispers[(phase as usize) % whispers.len()];
        // DNA only — no mind name (avoids "PHI on top of PHI")
        let colored = format!("  {}  {}", body, LumenTheme::muted().paint(whisper),);
        redraw_line(&colored);
        thread::sleep(Duration::from_millis(70));
        phase = phase.wrapping_add(1);
    }
    wipe_line();
}

fn redraw_line(colored: &str) {
    let w = visible_width(colored).min(LINE_COLS);
    let pad = LINE_COLS.saturating_sub(w);
    // CR + content + pad spaces — overwrites previous frame fully
    print!("\r{colored}{}", " ".repeat(pad));
    let _ = io::stdout().flush();
}

fn wipe_line() {
    print!("\r{}\r", " ".repeat(LINE_COLS));
    let _ = io::stdout().flush();
}

fn visible_width(s: &str) -> usize {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for x in chars.by_ref() {
                    if x.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        out.push(c);
    }
    UnicodeWidthStr::width(out.as_str())
}

fn helix_segment(phase: u32) -> String {
    const FRAMES: [&str; 8] = [
        "\u{25cf}\u{2572}  \u{2571}\u{25cb}",
        " \u{2572}\u{25cf}\u{25cb}\u{2571} ",
        "  \u{25cb}\u{25cf}  ",
        " \u{2571}\u{25cb}\u{25cf}\u{2572} ",
        "\u{25cb}\u{2571}  \u{2572}\u{25cf}",
        " \u{2571}\u{25cf}\u{25cb}\u{2572} ",
        "  \u{25cf}\u{25cb}  ",
        " \u{2572}\u{25cb}\u{25cf}\u{2571} ",
    ];
    let frame = FRAMES[(phase as usize) % FRAMES.len()];
    format!(
        "{}  {}",
        LumenTheme::aloe_bold().paint(frame),
        LumenTheme::accent().paint("DNA")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helix_changes() {
        assert_ne!(helix_segment(0), helix_segment(5));
    }
}
