//! LumenShell visual theme — luminous cyan / blue / gold on dark.
//!
//! v0.2: runtime theme presets (lumen / aurora / ember / mono).
//! v0.3: width-perfect banner rectangles (no broken box ends).

use nu_ansi_term::{Color, Style};
use once_cell::sync::Lazy;
use std::sync::RwLock;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone)]
struct Palette {
    cyan: (u8, u8, u8),
    blue: (u8, u8, u8),
    gold: (u8, u8, u8),
    soft_white: (u8, u8, u8),
    dim: (u8, u8, u8),
    success: (u8, u8, u8),
    warn: (u8, u8, u8),
    error: (u8, u8, u8),
    agent: (u8, u8, u8),
}

impl Palette {
    fn lumen() -> Self {
        Self {
            cyan: (0, 220, 255),
            blue: (80, 140, 255),
            gold: (255, 200, 80),
            soft_white: (220, 230, 240),
            dim: (100, 110, 130),
            success: (80, 220, 140),
            warn: (255, 180, 60),
            error: (255, 90, 100),
            agent: (180, 140, 255),
        }
    }

    fn aurora() -> Self {
        Self {
            cyan: (100, 255, 210),
            blue: (120, 180, 255),
            gold: (200, 255, 160),
            soft_white: (230, 245, 240),
            dim: (90, 120, 120),
            success: (80, 255, 180),
            warn: (255, 220, 100),
            error: (255, 100, 140),
            agent: (160, 200, 255),
        }
    }

    fn ember() -> Self {
        Self {
            cyan: (255, 160, 80),
            blue: (255, 100, 80),
            gold: (255, 210, 100),
            soft_white: (245, 230, 220),
            dim: (130, 100, 90),
            success: (180, 220, 100),
            warn: (255, 160, 40),
            error: (255, 70, 70),
            agent: (255, 140, 180),
        }
    }

    fn mono() -> Self {
        Self {
            cyan: (200, 200, 210),
            blue: (170, 170, 180),
            gold: (230, 230, 240),
            soft_white: (220, 220, 230),
            dim: (110, 110, 120),
            success: (180, 180, 190),
            warn: (200, 200, 200),
            error: (240, 240, 250),
            agent: (190, 190, 200),
        }
    }
}

static PALETTE: Lazy<RwLock<Palette>> = Lazy::new(|| RwLock::new(Palette::lumen()));

/// Apply a named theme preset.
pub fn apply_preset(name: &str) {
    let p = match name.to_lowercase().as_str() {
        "aurora" => Palette::aurora(),
        "ember" => Palette::ember(),
        "mono" => Palette::mono(),
        _ => Palette::lumen(),
    };
    if let Ok(mut guard) = PALETTE.write() {
        *guard = p;
    }
}

fn rgb(c: (u8, u8, u8)) -> Color {
    Color::Rgb(c.0, c.1, c.2)
}

fn with_palette<F, R>(f: F) -> R
where
    F: FnOnce(&Palette) -> R,
{
    let guard = PALETTE.read().unwrap_or_else(|e| e.into_inner());
    f(&guard)
}

/// Named colors for the Lumen aesthetic.
pub struct LumenTheme;

impl LumenTheme {
    pub fn cyan() -> Color {
        with_palette(|p| rgb(p.cyan))
    }

    pub fn blue() -> Color {
        with_palette(|p| rgb(p.blue))
    }

    pub fn gold() -> Color {
        with_palette(|p| rgb(p.gold))
    }

    pub fn soft_white() -> Color {
        with_palette(|p| rgb(p.soft_white))
    }

    pub fn dim() -> Color {
        with_palette(|p| rgb(p.dim))
    }

    pub fn success() -> Color {
        with_palette(|p| rgb(p.success))
    }

    pub fn warn() -> Color {
        with_palette(|p| rgb(p.warn))
    }

    pub fn error() -> Color {
        with_palette(|p| rgb(p.error))
    }

    pub fn agent() -> Color {
        with_palette(|p| rgb(p.agent))
    }

    /// Cybernetic aloe green — mind/PHI output voice.
    pub fn aloe() -> Color {
        Color::Rgb(110, 220, 160)
    }

    pub fn aloe_style() -> Style {
        Style::new().fg(Self::aloe())
    }

    pub fn aloe_bold() -> Style {
        Style::new().fg(Self::aloe()).bold()
    }

    pub fn prompt_name() -> Style {
        Style::new().fg(Self::cyan()).bold()
    }

    pub fn prompt_path() -> Style {
        Style::new().fg(Self::blue())
    }

    pub fn prompt_glyph() -> Style {
        Style::new().fg(Self::gold()).bold()
    }

    pub fn prompt_status_ok() -> Style {
        Style::new().fg(Self::success())
    }

    pub fn prompt_status_err() -> Style {
        Style::new().fg(Self::error())
    }

    pub fn prompt_mode() -> Style {
        Style::new().fg(Self::dim())
    }

    pub fn heading() -> Style {
        Style::new().fg(Self::cyan()).bold()
    }

    pub fn accent() -> Style {
        Style::new().fg(Self::gold())
    }

    pub fn muted() -> Style {
        Style::new().fg(Self::dim())
    }

    pub fn body() -> Style {
        Style::new().fg(Self::soft_white())
    }

    pub fn success_style() -> Style {
        Style::new().fg(Self::success())
    }

    pub fn error_style() -> Style {
        Style::new().fg(Self::error()).bold()
    }

    pub fn warn_style() -> Style {
        Style::new().fg(Self::warn())
    }

    pub fn agent_style() -> Style {
        Style::new().fg(Self::agent()).bold()
    }

    pub fn keyword() -> Style {
        Style::new().fg(Self::cyan())
    }
}

// ── Perfect rectangles ───────────────────────────────────────────────
//
// Terminals break boxes when padding is hand-counted against emoji or
// when borders are painted as separate strings. LumenShell never does that:
// every row is built as plain text to an exact display width, then colored.

/// Display width in terminal columns (handles wide glyphs correctly).
pub fn col_width(s: &str) -> usize {
    UnicodeWidthStr::width(s)
}

/// Pad or truncate plain text to exactly `width` terminal columns.
pub fn pad_cols(s: &str, width: usize) -> String {
    let w = col_width(s);
    if w == width {
        return s.to_string();
    }
    if w < width {
        let mut out = String::with_capacity(s.len() + (width - w));
        out.push_str(s);
        out.push_str(&" ".repeat(width - w));
        return out;
    }
    // Truncate by columns, then pad if needed.
    let mut out = String::new();
    let mut used = 0usize;
    for ch in s.chars() {
        let cw = UnicodeWidthStr::width(ch.encode_utf8(&mut [0; 4]));
        if used + cw > width {
            break;
        }
        out.push(ch);
        used += cw;
    }
    if used < width {
        out.push_str(&" ".repeat(width - used));
    }
    out
}

/// Print one box row: `│ content_padded │` with perfect alignment.
fn box_row(inner_width: usize, plain: &str, style: Style, border: Style) {
    let content = pad_cols(plain, inner_width);
    // Color only the content; borders stay border-styled. Total geometry is fixed.
    print!("  {}", border.paint("│"));
    print!("{}", style.paint(content));
    println!("{}", border.paint("│"));
}

/// Empty row inside the box.
fn box_blank(inner_width: usize, border: Style) {
    box_row(inner_width, "", Style::new(), border);
}

/// Horizontal rule using a box-drawing character, exact width.
fn box_rule(inner_width: usize, ch: char) -> String {
    ch.to_string().repeat(inner_width)
}

/// Print the LumenShell banner — a perfect rectangle, every time.
///
/// Includes identity and mission so newcomers understand the product.
pub fn print_banner(version: &str) {
    // Inner width chosen so the mission lines fit cleanly on 80-col terminals
    // with a two-space left margin and borders.
    const INNER: usize = 64;

    let border = Style::new().fg(LumenTheme::cyan()).bold();
    // Brand: star + Lumen share the same cyan (prompt_name / heading)
    let brand = LumenTheme::prompt_name();
    let body = LumenTheme::body();
    let muted = LumenTheme::muted();
    let head = LumenTheme::heading();

    let top = format!("┌{}┐", box_rule(INNER, '─'));
    let mid = format!("├{}┤", box_rule(INNER, '─'));
    let bot = format!("└{}┘", box_rule(INNER, '─'));

    println!();
    println!("  {}", border.paint(top));

    // Title band — brand cyan for star + name
    box_row(INNER, "  ✦  Lumen", brand, border);
    box_row(INNER, "  Light through the geometry", body, border);
    box_row(
        INNER,
        &format!("  v{version}  ·  human + AI  ·  local-first  ·  governed"),
        muted,
        border,
    );

    println!("  {}", border.paint(&mid));

    box_row(INNER, "  WHAT IT IS", head, border);
    box_row(
        INNER,
        "  A next-generation shell for humans and AIs in one",
        body,
        border,
    );
    box_row(
        INNER,
        "  session. Structured, reversible, and interconnected -",
        body,
        border,
    );
    box_row(INNER, "  not a Bash or PowerShell clone.", body, border);

    box_blank(INNER, border);

    box_row(INNER, "  MISSION", head, border);
    box_row(
        INNER,
        "  Interconnect systems under permission. Evolve code",
        body,
        border,
    );
    box_row(
        INNER,
        "  with snapshots. Compress context for people and agents.",
        body,
        border,
    );
    box_row(
        INNER,
        "  One luminous interface across tools and machines.",
        body,
        border,
    );

    println!("  {}", border.paint(bot));
    println!(
        "  {}",
        muted.paint("QUICK  help · pulse · phi · cortex · perm    |    phi ask · phi act · exit")
    );
    println!();
}

/// Reusable perfect box for other UI surfaces (status, about, etc.).
pub fn print_box(title: &str, lines: &[&str]) {
    const INNER: usize = 64;
    let border = Style::new().fg(LumenTheme::cyan()).bold();
    let head = LumenTheme::heading();
    let body = LumenTheme::body();

    let top = format!("┌{}┐", box_rule(INNER, '─'));
    let bot = format!("└{}┘", box_rule(INNER, '─'));

    println!("  {}", border.paint(top));
    box_row(INNER, &format!("  {title}"), head, border);
    for line in lines {
        box_row(INNER, &format!("  {line}"), body, border);
    }
    println!("  {}", border.paint(bot));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pad_cols_exact() {
        let s = pad_cols("hello", 10);
        assert_eq!(col_width(&s), 10);
        assert!(s.starts_with("hello"));
    }

    #[test]
    fn pad_cols_truncate() {
        let s = pad_cols("abcdefghij", 5);
        assert_eq!(col_width(&s), 5);
    }

    #[test]
    fn box_rule_width() {
        assert_eq!(col_width(&box_rule(64, '─')), 64);
    }
}
