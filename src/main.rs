//! LumenShell entry point — `lumen` binary.
//!
//! Light through the geometry.

use anyhow::Context;
use lumenshell::repl;
use lumenshell::shell::ShellSession;
use lumenshell::theme::LumenTheme;
use lumenshell::tty;

fn main() {
    // Never leave the console broken: catch panics at the edge.
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(real_main));
    match result {
        Ok(Ok(())) => {}
        Ok(Err(e)) => {
            eprintln!("{} {:#}", LumenTheme::error_style().paint("lumen:"), e);
            std::process::exit(1);
        }
        Err(panic) => {
            let msg = panic
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| panic.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "unknown panic".into());
            eprintln!(
                "{} internal error (recovered): {msg}",
                LumenTheme::error_style().paint("lumen:")
            );
            eprintln!(
                "{}",
                LumenTheme::muted().paint(
                    "Try again, or run: lumen -c help   |   report this if it repeats."
                )
            );
            // Ensure raw mode is off if reedline panicked mid-read.
            let _ = crossterm::terminal::disable_raw_mode();
            std::process::exit(101);
        }
    }
}

fn real_main() -> anyhow::Result<()> {
    // Safe VT color enable on Windows — never toggle raw mode here
    // (reedline owns raw mode; toggling it on startup crashes/hangs consoles).
    #[cfg(windows)]
    {
        enable_windows_vt();
    }

    let args: Vec<String> = std::env::args().skip(1).collect();

    // Non-interactive: lumen -c "command"
    if let Some(i) = args.iter().position(|a| a == "-c" || a == "--command") {
        let cmd = args
            .get(i + 1)
            .context("missing argument for -c/--command")?
            .clone();
        return run_oneshot(&cmd);
    }

    if args.iter().any(|a| a == "-h" || a == "--help") {
        print_cli_help();
        return Ok(());
    }

    if args.iter().any(|a| a == "-V" || a == "--version") {
        println!("LumenShell {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    // Desktop install: lumen install
    if args.iter().any(|a| a == "install" || a == "--install") {
        let report = lumenshell::install::install_desktop()
            .context("desktop install failed")?;
        lumenshell::install::print_report(&report);
        return Ok(());
    }

    // Interactive REPL (or simple line mode if stdin is not a TTY).
    let mut session =
        ShellSession::new().context("failed to initialize LumenShell session")?;
    lumenshell::theme::apply_preset(&session.config.theme_preset);

    if tty::stdin_is_tty() {
        repl::run_repl(&mut session).context("REPL terminated with error")?;
    } else {
        repl::run_simple_lines(&mut session).context("line mode failed")?;
    }
    Ok(())
}

fn run_oneshot(cmd: &str) -> anyhow::Result<()> {
    let mut session =
        ShellSession::new().context("failed to initialize LumenShell session")?;
    lumenshell::theme::apply_preset(&session.config.theme_preset);
    let registry = lumenshell::commands::CommandRegistry::default();
    // Multi-line -c support: split on newlines
    for part in cmd.split('\n') {
        // process_line handles blank/comments (no PHI, exit 0)
        let part = part.trim_end_matches(['\r', '\n']);
        if part.is_empty() {
            continue;
        }
        repl::process_line(part, &mut session, &registry)?;
        if session.should_exit {
            break;
        }
    }
    // Keep managed background work (serve, …) alive until stopped or the host ends.
    // Without this, `lumen -c "serve 4173"` would exit and tear down the server thread.
    if session.jobs.has_running() {
        eprintln!(
            "{}",
            LumenTheme::muted().paint("(managed process running — Ctrl+C to stop)")
        );
        session.jobs.wait_all_running();
    }
    std::process::exit(session.last_exit);
}

fn print_cli_help() {
    println!(
        "{}",
        LumenTheme::heading().paint("LumenShell — Light through the geometry")
    );
    println!();
    println!("Usage:");
    println!("  lumen              Start interactive shell");
    println!("  lumen -c <cmd>     Run a single command and exit");
    println!("  lumen install      Install desktop icon + shortcut");
    println!("  lumen -h, --help   Show this help");
    println!("  lumen -V           Show version");
    println!();
    println!("Windows quick launch (no PATH copy/paste):");
    println!("  .\\run.cmd");
    println!("  double-click run.cmd or the Desktop shortcut");
    println!();
    println!("Inside the shell: type help  ·  just press Enter to continue prompts");
}

/// Enable virtual terminal processing without touching raw mode.
#[cfg(windows)]
fn enable_windows_vt() {
    use std::fs::OpenOptions;
    use std::os::windows::io::AsRawHandle;

    // Best-effort: open CONOUT$ and set ENABLE_VIRTUAL_TERMINAL_PROCESSING.
    // Failures are ignored — worst case is monochrome, not a crash.
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
    const ENABLE_PROCESSED_OUTPUT: u32 = 0x0001;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetConsoleMode(h: *mut std::ffi::c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(h: *mut std::ffi::c_void, mode: u32) -> i32;
    }

    if let Ok(file) = OpenOptions::new().read(true).write(true).open("CONOUT$") {
        let handle = file.as_raw_handle() as *mut std::ffi::c_void;
        let mut mode: u32 = 0;
        unsafe {
            if GetConsoleMode(handle, &mut mode) != 0 {
                let _ = SetConsoleMode(
                    handle,
                    mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING | ENABLE_PROCESSED_OUTPUT,
                );
            }
        }
    }
}
