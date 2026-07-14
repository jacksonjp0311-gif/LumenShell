//! Interconnected system commands — desktop, network, host (v0.4).
//!
//! All privileged actions go through [`Permissions`].

use std::env;
use std::net::ToSocketAddrs;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::error::{LumenError, LumenResult};
use crate::permissions::{Permissions, Scope};
use crate::shell::ShellSession;
use crate::theme::{self, LumenTheme};

/// `sys` — host / OS information.
pub fn cmd_sys(args: &[String], session: &mut ShellSession) -> LumenResult<i32> {
    session.permissions.require(Scope::System)?;
    let sub = args.first().map(|s| s.as_str()).unwrap_or("info");
    match sub {
        "info" | "status" => {
            print_sys_info();
            Ok(0)
        }
        "env" => {
            let mut vars: Vec<(String, String)> = env::vars().collect();
            vars.sort_by(|a, b| a.0.cmp(&b.0));
            let limit = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(40usize);
            for (k, v) in vars.into_iter().take(limit) {
                println!(
                    "{}={}",
                    LumenTheme::accent().paint(k),
                    LumenTheme::body().paint(truncate(&v, 80))
                );
            }
            Ok(0)
        }
        "path" => {
            if let Ok(path) = env::var("PATH") {
                for p in env::split_paths(&path) {
                    println!("  {}", LumenTheme::body().paint(p.display().to_string()));
                }
            }
            Ok(0)
        }
        "who" => {
            let user = env::var("USERNAME")
                .or_else(|_| env::var("USER"))
                .unwrap_or_else(|_| "?".into());
            let host = hostname();
            println!(
                "{}@{}",
                LumenTheme::accent().paint(user),
                LumenTheme::body().paint(host)
            );
            Ok(0)
        }
        "help" | _ if sub == "help" => {
            println!(
                "{}",
                LumenTheme::muted().paint("sys info | sys who | sys env [n] | sys path")
            );
            Ok(0)
        }
        other => {
            eprintln!(
                "{}",
                LumenTheme::error_style().paint(format!("unknown sys subcommand: {other}"))
            );
            Ok(1)
        }
    }
}

fn print_sys_info() {
    let os = env::consts::OS;
    let arch = env::consts::ARCH;
    let family = env::consts::FAMILY;
    let host = hostname();
    let user = env::var("USERNAME")
        .or_else(|_| env::var("USER"))
        .unwrap_or_else(|_| "?".into());
    let home = dirs::home_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "?".into());
    let cwd = env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "?".into());

    let lines = [
        format!("host     {host}"),
        format!("user     {user}"),
        format!("os       {os} ({family})"),
        format!("arch     {arch}"),
        format!("home     {home}"),
        format!("cwd      {cwd}"),
    ];
    let refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
    theme::print_box("System", &refs);
}

fn hostname() -> String {
    env::var("COMPUTERNAME")
        .or_else(|_| env::var("HOSTNAME"))
        .unwrap_or_else(|_| {
            Command::new("hostname")
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "unknown".into())
        })
}

/// `net` — local network connectivity.
pub fn cmd_net(args: &[String], session: &mut ShellSession) -> LumenResult<i32> {
    session.permissions.require(Scope::Network)?;
    let sub = args.first().map(|s| s.as_str()).unwrap_or("help");
    match sub {
        "ping" => {
            let host = args
                .get(1)
                .ok_or_else(|| LumenError::InvalidArgs("net ping <host>".into()))?;
            let count = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2u32);
            run_ping(host, count)
        }
        "resolve" | "lookup" | "dns" => {
            let host = args
                .get(1)
                .ok_or_else(|| LumenError::InvalidArgs("net resolve <host>".into()))?;
            resolve_host(host)
        }
        "local" | "lan" => {
            show_local_identity();
            Ok(0)
        }
        "check" => {
            // Quick connectivity check to a well-known DNS (local network path).
            let target = args.get(1).map(|s| s.as_str()).unwrap_or("1.1.1.1");
            println!(
                "{}",
                LumenTheme::muted().paint(format!("checking route toward {target} ..."))
            );
            run_ping(target, 1)
        }
        "help" | _ => {
            println!(
                "{}",
                LumenTheme::muted().paint(
                    "net ping <host> [count] | net resolve <host> | net local | net check [host]"
                )
            );
            if sub != "help" && sub != "net" {
                eprintln!(
                    "{}",
                    LumenTheme::error_style().paint(format!("unknown net subcommand: {sub}"))
                );
                return Ok(1);
            }
            Ok(0)
        }
    }
}

fn run_ping(host: &str, count: u32) -> LumenResult<i32> {
    let count = count.clamp(1, 10);
    println!(
        "{} {}",
        LumenTheme::muted().paint("ping"),
        LumenTheme::accent().paint(host)
    );

    #[cfg(windows)]
    let status = Command::new("ping")
        .args(["-n", &count.to_string(), host])
        .status();

    #[cfg(not(windows))]
    let status = Command::new("ping")
        .args(["-c", &count.to_string(), host])
        .status();

    match status {
        Ok(s) => Ok(s.code().unwrap_or(1)),
        Err(e) => Err(LumenError::Other(format!("ping failed: {e}"))),
    }
}

fn resolve_host(host: &str) -> LumenResult<i32> {
    let start = Instant::now();
    let addrs = match format!("{host}:0").to_socket_addrs() {
        Ok(a) => a.collect::<Vec<_>>(),
        Err(e) => {
            eprintln!(
                "{}",
                LumenTheme::error_style().paint(format!("resolve failed: {e}"))
            );
            return Ok(1);
        }
    };
    let elapsed = start.elapsed();
    if addrs.is_empty() {
        println!("{}", LumenTheme::warn_style().paint("(no addresses)"));
        return Ok(1);
    }
    for a in &addrs {
        println!(
            "  {}  {}",
            LumenTheme::accent().paint(a.ip().to_string()),
            LumenTheme::muted().paint(format!("{elapsed:?}"))
        );
    }
    Ok(0)
}

fn show_local_identity() {
    let host = hostname();
    let line = format!("hostname  {host}");
    theme::print_box(
        "Local network identity",
        &[
            line.as_str(),
            "Use: net ping <host>  |  net resolve <host>",
            "LAN discovery stays explicit - you choose the target.",
        ],
    );
}

/// `desktop` — desktop folder interconnection.
pub fn cmd_desktop(args: &[String], session: &mut ShellSession) -> LumenResult<i32> {
    session.permissions.require(Scope::Desktop)?;
    let sub = args.first().map(|s| s.as_str()).unwrap_or("path");
    let desktop = dirs::desktop_dir()
        .ok_or_else(|| LumenError::Other("could not resolve desktop directory".into()))?;

    match sub {
        "path" | "where" => {
            println!(
                "{}",
                LumenTheme::body().paint(desktop.display().to_string())
            );
            Ok(0)
        }
        "ls" | "list" => match std::fs::read_dir(&desktop) {
            Ok(rd) => {
                let mut names: Vec<_> = rd
                    .flatten()
                    .map(|e| {
                        let n = e.file_name().to_string_lossy().into_owned();
                        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                        (is_dir, n)
                    })
                    .collect();
                names.sort_by(|a, b| a.1.cmp(&b.1));
                for (is_dir, n) in names {
                    if is_dir {
                        println!(
                            "  {} {}",
                            LumenTheme::prompt_glyph().paint(">"),
                            LumenTheme::prompt_path().paint(format!("{n}/"))
                        );
                    } else {
                        println!(
                            "  {} {}",
                            LumenTheme::muted().paint("-"),
                            LumenTheme::body().paint(n)
                        );
                    }
                }
                Ok(0)
            }
            Err(e) => Err(LumenError::Other(format!("desktop list: {e}"))),
        },
        "cd" | "go" => {
            session.set_cwd(desktop)?;
            println!(
                "{}",
                LumenTheme::success_style().paint(format!("cwd -> {}", session.cwd.display()))
            );
            Ok(0)
        }
        "open" => {
            let target = args
                .get(1)
                .map(|s| desktop.join(s))
                .unwrap_or_else(|| desktop.clone());
            open_path(&target)?;
            Ok(0)
        }
        "help" | _ => {
            println!(
                "{}",
                LumenTheme::muted()
                    .paint("desktop path | desktop ls | desktop cd | desktop open [name]")
            );
            if !matches!(sub, "help" | "path" | "where") {
                return Ok(1);
            }
            Ok(0)
        }
    }
}

fn open_path(path: &std::path::Path) -> LumenResult<()> {
    #[cfg(windows)]
    {
        Command::new("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
            .spawn()
            .map_err(|e| LumenError::Other(format!("open failed: {e}")))?;
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| LumenError::Other(format!("open failed: {e}")))?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| LumenError::Other(format!("open failed: {e}")))?;
    }
    println!(
        "{}",
        LumenTheme::success_style().paint(format!("opened {}", path.display()))
    );
    Ok(())
}

/// `mesh` — interconnection dashboard (agents + perms + jobs + scopes).
pub fn cmd_mesh(session: &mut ShellSession) -> LumenResult<i32> {
    let perms = &session.permissions;
    let agent = flag(perms, Scope::Agent);
    let fs = flag(perms, Scope::Filesystem);
    let desk = flag(perms, Scope::Desktop);
    let net = flag(perms, Scope::Network);
    let proc = flag(perms, Scope::Process);
    let sys = flag(perms, Scope::System);

    let agents = session.agents.channels.len();
    let jobs = session.jobs.list().len();
    let plugins = session.plugins.plugins.len();
    let active = session
        .agents
        .active
        .clone()
        .unwrap_or_else(|| "human".into());
    let cwd = session.short_cwd();

    let lines = [
        "Human + AI shell bridging local systems under your grants.".to_string(),
        String::new(),
        format!(
            "scopes   agent:{agent}  fs:{fs}  desktop:{desk}  net:{net}  proc:{proc}  sys:{sys}"
        ),
        format!("agents   {agents}  active:{active}"),
        format!("jobs     {jobs}"),
        format!("plugins  {plugins}"),
        format!("cwd      {cwd}"),
    ];
    let refs: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
    theme::print_box("Interconnect mesh", &refs);

    if perms.store.is_allowed(Scope::System) {
        println!(
            "  {} {}@{}",
            LumenTheme::muted().paint("host"),
            LumenTheme::accent().paint(
                env::var("USERNAME")
                    .or_else(|_| env::var("USER"))
                    .unwrap_or_else(|_| "?".into())
            ),
            LumenTheme::body().paint(hostname())
        );
    }
    if perms.store.is_allowed(Scope::Desktop) {
        if let Some(d) = dirs::desktop_dir() {
            println!(
                "  {} {}",
                LumenTheme::muted().paint("desktop"),
                LumenTheme::body().paint(d.display().to_string())
            );
        }
    }
    if perms.store.is_allowed(Scope::Network) {
        println!(
            "  {} {}",
            LumenTheme::muted().paint("network"),
            LumenTheme::body().paint("granted - try: net local | net ping <host>")
        );
    } else {
        println!(
            "  {} {}",
            LumenTheme::muted().paint("network"),
            LumenTheme::warn_style().paint("not granted - perm grant network")
        );
    }

    println!();
    println!(
        "  {}",
        LumenTheme::muted()
            .paint("perm | agent | jobs | net | desktop | sys | plugins | loops: repeat/for/while")
    );
    Ok(0)
}

fn flag(perms: &Permissions, scope: Scope) -> &'static str {
    match perms.check(scope) {
        crate::permissions::Grant::Allow => "on",
        crate::permissions::Grant::Deny => "off",
        crate::permissions::Grant::Ask => "ask",
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{t}...")
    }
}

/// Sleep helper for loops: `sleep <seconds>`
pub fn cmd_sleep(args: &[String]) -> LumenResult<i32> {
    let secs: f64 = args
        .first()
        .ok_or_else(|| LumenError::InvalidArgs("sleep <seconds>".into()))?
        .parse()
        .map_err(|_| LumenError::InvalidArgs("sleep: invalid number".into()))?;
    if secs < 0.0 || secs > 3600.0 {
        return Err(LumenError::InvalidArgs(
            "sleep: range 0..3600 seconds".into(),
        ));
    }
    let dur = Duration::from_secs_f64(secs);
    std::thread::sleep(dur);
    Ok(0)
}
