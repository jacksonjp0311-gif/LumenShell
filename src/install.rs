//! Desktop install helpers — copy icon, create shortcut / .desktop entry.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config::Config;
use crate::error::{LumenError, LumenResult};
use crate::theme::LumenTheme;

/// Bundled icon bytes (ICO — best for Windows shortcuts).
pub const ICON_ICO: &[u8] = include_bytes!("../assets/lumenshell-icon.ico");
/// PNG for Linux .desktop / docs.
pub const ICON_PNG: &[u8] = include_bytes!("../assets/lumenshell-icon.png");

/// Result of an install operation.
#[derive(Debug)]
pub struct InstallReport {
    pub binary: PathBuf,
    pub icon: PathBuf,
    pub shortcut: Option<PathBuf>,
    pub notes: Vec<String>,
}

/// Install LumenShell assets for the current user:
/// - icon → `~/.lumenshell/lumenshell-icon.ico` (+ `.png`)
/// - desktop shortcut (Windows) or `.desktop` file (Linux)
pub fn install_desktop() -> LumenResult<InstallReport> {
    Config::ensure_dirs()?;
    let data = Config::data_dir()?;

    let icon_ico = data.join("lumenshell-icon.ico");
    let icon_png = data.join("lumenshell-icon.png");
    fs::write(&icon_ico, ICON_ICO)?;
    fs::write(&icon_png, ICON_PNG)?;

    let binary = resolve_binary_path()?;
    let mut notes = Vec::new();
    notes.push(format!("binary: {}", binary.display()));
    notes.push(format!("icon:   {}", icon_ico.display()));

    let shortcut = create_desktop_launcher(&binary, &icon_ico, &icon_png, &mut notes)?;

    Ok(InstallReport {
        binary,
        icon: icon_ico,
        shortcut,
        notes,
    })
}

fn resolve_binary_path() -> LumenResult<PathBuf> {
    // Prefer the currently running executable.
    if let Ok(exe) = env::current_exe() {
        if exe.is_file() {
            // If we're running from target/debug during development, still OK.
            return Ok(exe);
        }
    }
    // Fall back to PATH lookup.
    if let Some(p) = which("lumen") {
        return Ok(p);
    }
    Err(LumenError::Other(
        "could not locate lumen binary — run from the built exe or install with cargo install"
            .into(),
    ))
}

fn which(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    for dir in env::split_paths(&path) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            for ext in ["exe", "cmd", "bat"] {
                let c = dir.join(format!("{name}.{ext}"));
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }
    None
}

fn desktop_dir() -> LumenResult<PathBuf> {
    dirs::desktop_dir().ok_or_else(|| LumenError::Other("desktop directory not found".into()))
}

#[cfg(windows)]
fn create_desktop_launcher(
    binary: &Path,
    icon_ico: &Path,
    _icon_png: &Path,
    notes: &mut Vec<String>,
) -> LumenResult<Option<PathBuf>> {
    let desktop = desktop_dir()?;
    let lnk = desktop.join("LumenShell.lnk");
    let project_root = binary
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent);
    let silent_launcher = project_root
        .map(|root| root.join("launch-terminal.vbs"))
        .filter(|path| path.is_file());
    let terminal_launcher = project_root
        .map(|root| root.join("launch-terminal.ps1"))
        .filter(|path| path.is_file());
    let (target, arguments, work) = if let Some(launcher) = silent_launcher {
        let windows = env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        (
            windows.join("System32").join("wscript.exe"),
            format!("\"{}\"", launcher.display()),
            launcher
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf(),
        )
    } else if let Some(launcher) = terminal_launcher {
        (
            PathBuf::from("powershell.exe"),
            format!(
                "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"",
                launcher.display()
            ),
            launcher
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf(),
        )
    } else if let Some(run_cmd) = project_root
        .map(|root| root.join("run.cmd"))
        .filter(|path| path.is_file())
    {
        // Prefer run.cmd so desktop/start launches rebuild release first.
        (
            PathBuf::from("cmd.exe"),
            format!("/c \"{}\"", run_cmd.display()),
            run_cmd
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf(),
        )
    } else {
        (
            binary.to_path_buf(),
            String::new(),
            binary
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf(),
        )
    };

    // PowerShell COM shortcut — reliable on Windows without extra crates.
    let ps = format!(
        r#"
$WshShell = New-Object -ComObject WScript.Shell
$Shortcut = $WshShell.CreateShortcut('{lnk}')
$Shortcut.TargetPath = '{target}'
$Shortcut.Arguments = '{arguments}'
$Shortcut.WorkingDirectory = '{work}'
$Shortcut.IconLocation = '{icon},0'
$Shortcut.Description = 'LumenShell — Light through the geometry'
$Shortcut.Save()
"#,
        lnk = escape_ps(lnk.to_string_lossy().as_ref()),
        target = escape_ps(target.to_string_lossy().as_ref()),
        arguments = escape_ps(&arguments),
        work = escape_ps(work.to_string_lossy().as_ref()),
        icon = escape_ps(icon_ico.to_string_lossy().as_ref()),
    );

    let status = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &ps,
        ])
        .status()
        .map_err(|e| LumenError::Other(format!("powershell failed: {e}")))?;

    if !status.success() {
        return Err(LumenError::Other(
            "failed to create desktop shortcut (PowerShell COM error)".into(),
        ));
    }

    notes.push(format!("desktop shortcut: {}", lnk.display()));
    Ok(Some(lnk))
}

#[cfg(not(windows))]
fn create_desktop_launcher(
    binary: &Path,
    _icon_ico: &Path,
    icon_png: &Path,
    notes: &mut Vec<String>,
) -> LumenResult<Option<PathBuf>> {
    // Prefer XDG desktop, fall back to ~/Desktop
    let desktop = desktop_dir()?;
    let desktop_file = desktop.join("LumenShell.desktop");
    let content = format!(
        r#"[Desktop Entry]
Type=Application
Name=LumenShell
Comment=Light through the geometry — intelligent CLI for humans and AIs
Exec="{exec}"
Icon={icon}
Terminal=true
Categories=System;TerminalEmulator;Utility;
Keywords=shell;cli;ai;terminal;
"#,
        exec = binary.display(),
        icon = icon_png.display(),
    );
    fs::write(&desktop_file, content)?;
    // Mark executable so desktops trust it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&desktop_file)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&desktop_file, perms)?;
    }
    notes.push(format!("desktop entry: {}", desktop_file.display()));
    Ok(Some(desktop_file))
}

#[cfg(windows)]
fn escape_ps(s: &str) -> String {
    s.replace('\'', "''")
}

/// Print a friendly install report.
pub fn print_report(report: &InstallReport) {
    println!("{}", LumenTheme::heading().paint("✦ LumenShell installed"));
    for note in &report.notes {
        println!("  {}", LumenTheme::body().paint(note.as_str()));
    }
    if report.shortcut.is_some() {
        println!(
            "  {}",
            LumenTheme::success_style().paint("Desktop icon ready — double-click to launch.")
        );
    }
    println!(
        "  {}",
        LumenTheme::muted().paint("Re-run anytime: lumen install")
    );
}
