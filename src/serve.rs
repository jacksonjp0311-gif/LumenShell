//! Native static file server — no Python / Node / PHP required.

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use crate::commands::{Command, CommandOutput, CommandRegistry};
use crate::error::{LumenError, LumenResult};
use crate::shell::ShellSession;
use crate::theme::LumenTheme;

pub fn register(reg: &mut CommandRegistry) {
    reg.register(Box::new(ServeCmd));
    reg.register(Box::new(StopCmd));
}

struct ServeCmd;
impl Command for ServeCmd {
    fn name(&self) -> &str {
        "serve"
    }
    fn summary(&self) -> &str {
        "Native static file server (localhost)"
    }
    fn help(&self) -> &str {
        "serve [dir] [--port N | PORT]\n\
         serve                 — serve cwd on a free port\n\
         serve 4173            — serve cwd on port 4173\n\
         serve . --port 4173   — serve path on port 4173\n\
         stop lumen:serve/01   — stop a managed server"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let (dir, port_opt) = parse_serve_args(args, &session.cwd)?;
        let root = fs::canonicalize(&dir).unwrap_or(dir);
        if !root.is_dir() {
            return Ok(CommandOutput::err(
                1,
                format!("not a directory: {}", root.display()),
            ));
        }

        let listener = bind_listener(port_opt)?;
        let addr = listener
            .local_addr()
            .map_err(|e| LumenError::Other(format!("bind addr: {e}")))?;
        let port = addr.port();
        let url = format!("http://localhost:{port}");

        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let root_thread = root.clone();

        // Keep the listener accept loop responsive to stop.
        listener
            .set_nonblocking(true)
            .map_err(|e| LumenError::Other(format!("set nonblocking: {e}")))?;

        thread::spawn(move || {
            run_accept_loop(listener, root_thread, stop_thread);
        });

        let short = short_path(&root, &session.cwd);
        let label = session
            .jobs
            .register_managed(format!("serve {short}"), stop, "serve")?;
        println!(
            "{} Serving {}",
            LumenTheme::accent().paint("✦"),
            LumenTheme::body().paint(short)
        );
        println!(
            "{} URL      {}",
            LumenTheme::muted().paint("│"),
            LumenTheme::success_style().paint(&url)
        );
        println!(
            "{} Process  {}",
            LumenTheme::muted().paint("│"),
            LumenTheme::accent().paint(&label)
        );
        println!(
            "{} Stop     {}",
            LumenTheme::muted().paint("│"),
            LumenTheme::body().paint(format!("stop {label}"))
        );

        session.last_value = Some(crate::value::Value::Record(
            [
                ("url".into(), crate::value::Value::String(url.clone())),
                ("port".into(), crate::value::Value::Int(port as i64)),
                ("process".into(), crate::value::Value::String(label)),
                (
                    "root".into(),
                    crate::value::Value::String(root.display().to_string()),
                ),
            ]
            .into_iter()
            .collect(),
        ));

        Ok(CommandOutput::ok())
    }
}

struct StopCmd;
impl Command for StopCmd {
    fn name(&self) -> &str {
        "stop"
    }
    fn summary(&self) -> &str {
        "Stop a managed Lumen process (e.g. serve)"
    }
    fn help(&self) -> &str {
        "stop <id|lumen:serve/01|%id>"
    }
    fn run(&self, args: &[String], session: &mut ShellSession) -> LumenResult<CommandOutput> {
        let target = args
            .first()
            .ok_or_else(|| LumenError::InvalidArgs("usage: stop <process>".into()))?;
        session.jobs.stop_named(target)?;
        println!(
            "{} stopped {}",
            LumenTheme::success_style().paint("✦"),
            LumenTheme::body().paint(target.as_str())
        );
        Ok(CommandOutput::ok())
    }
}

fn parse_serve_args(args: &[String], cwd: &Path) -> LumenResult<(PathBuf, Option<u16>)> {
    let mut dir = cwd.to_path_buf();
    let mut port: Option<u16> = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--port" || a == "-p" {
            let p = args
                .get(i + 1)
                .ok_or_else(|| LumenError::InvalidArgs("serve --port <n>".into()))?;
            port = Some(
                p.parse()
                    .map_err(|_| LumenError::InvalidArgs(format!("invalid port: {p}")))?,
            );
            i += 2;
            continue;
        }
        if a.starts_with("--port=") {
            let p = &a[7..];
            port = Some(
                p.parse()
                    .map_err(|_| LumenError::InvalidArgs(format!("invalid port: {p}")))?,
            );
            i += 1;
            continue;
        }
        // Bare number → port
        if a.chars().all(|c| c.is_ascii_digit()) && port.is_none() {
            port = Some(
                a.parse()
                    .map_err(|_| LumenError::InvalidArgs(format!("invalid port: {a}")))?,
            );
            i += 1;
            continue;
        }
        // Otherwise path
        dir = if Path::new(a).is_absolute() {
            PathBuf::from(a)
        } else {
            cwd.join(a)
        };
        i += 1;
    }
    Ok((dir, port))
}

fn bind_listener(port: Option<u16>) -> LumenResult<TcpListener> {
    match port {
        Some(p) => TcpListener::bind(("127.0.0.1", p))
            .map_err(|e| LumenError::Other(format!("cannot bind 127.0.0.1:{p}: {e}"))),
        None => {
            // Preferred safe ports, then OS-assigned.
            for p in [4173u16, 8080, 5500, 3000, 8000] {
                if let Ok(l) = TcpListener::bind(("127.0.0.1", p)) {
                    return Ok(l);
                }
            }
            TcpListener::bind(("127.0.0.1", 0))
                .map_err(|e| LumenError::Other(format!("cannot bind localhost: {e}")))
        }
    }
}

fn run_accept_loop(listener: TcpListener, root: PathBuf, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let root = root.clone();
                let stop_c = stop.clone();
                thread::spawn(move || {
                    if stop_c.load(Ordering::Relaxed) {
                        return;
                    }
                    let _ = handle_client(stream, &root);
                });
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn handle_client(mut stream: TcpStream, root: &Path) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut buf = [0u8; 8192];
    let n = stream.read(&mut buf)?;
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut lines = req.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path_raw = parts.next().unwrap_or("/");

    if method != "GET" && method != "HEAD" {
        write_response(
            &mut stream,
            405,
            "text/plain; charset=utf-8",
            b"Method Not Allowed",
        )?;
        return Ok(());
    }

    let path_only = path_raw.split('?').next().unwrap_or("/");
    let decoded = url_decode(path_only);
    let rel = decoded.trim_start_matches('/');
    let mut file_path = safe_join(root, rel);

    if file_path.is_dir() {
        file_path = file_path.join("index.html");
    }

    if !file_path.starts_with(root) {
        write_response(&mut stream, 403, "text/plain; charset=utf-8", b"Forbidden")?;
        return Ok(());
    }

    match fs::read(&file_path) {
        Ok(body) => {
            let mime = mime_for(&file_path);
            if method == "HEAD" {
                write_response_headers(&mut stream, 200, mime, body.len())?;
            } else {
                write_response(&mut stream, 200, mime, &body)?;
            }
        }
        Err(_) => {
            write_response(&mut stream, 404, "text/plain; charset=utf-8", b"Not Found")?;
        }
    }
    Ok(())
}

fn safe_join(root: &Path, rel: &str) -> PathBuf {
    let mut out = root.to_path_buf();
    for part in Path::new(rel).components() {
        match part {
            std::path::Component::Normal(p) => out.push(p),
            std::path::Component::CurDir => {}
            _ => {} // skip ParentDir / Prefix / RootDir
        }
    }
    out
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    write_response_headers(stream, status, content_type, body.len())?;
    stream.write_all(body)?;
    Ok(())
}

fn write_response_headers(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    len: usize,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        _ => "Error",
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {len}\r\n\
         Connection: close\r\n\
         Access-Control-Allow-Origin: *\r\n\
         \r\n"
    );
    stream.write_all(header.as_bytes())
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "txt" | "md" => "text/plain; charset=utf-8",
        "wasm" => "application/wasm",
        "glb" => "model/gltf-binary",
        "gltf" => "model/gltf+json",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "map" => "application/json",
        _ => "application/octet-stream",
    }
}

fn url_decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = &s[i + 1..i + 3];
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v as char);
                    i += 3;
                    continue;
                }
                out.push('%');
                i += 1;
            }
            b'+' => {
                out.push(' ');
                i += 1;
            }
            c => {
                out.push(c as char);
                i += 1;
            }
        }
    }
    out
}

fn short_path(path: &Path, cwd: &Path) -> String {
    // Prefer basename when serving cwd (matches prompt style).
    let path_norm = normalize_display(path);
    let cwd_norm = normalize_display(cwd);
    if path_norm.eq_ignore_ascii_case(&cwd_norm) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ".".into());
        return format!("./{name}");
    }
    if let Ok(rel) = path.strip_prefix(cwd) {
        let s = rel.display().to_string();
        if s.is_empty() {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| ".".into());
            return format!("./{name}");
        }
        return format!("./{s}");
    }
    // Fall back to basename if absolute path is noisy (Windows \\?\ …).
    path.file_name()
        .map(|n| format!("./{}", n.to_string_lossy()))
        .unwrap_or_else(|| path_norm)
}

fn normalize_display(path: &Path) -> String {
    let s = path.display().to_string();
    s.trim_start_matches(r"\\?\").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_port_only() {
        let cwd = PathBuf::from(".");
        let (dir, port) = parse_serve_args(&["4173".into()], &cwd).unwrap();
        assert_eq!(port, Some(4173));
        assert_eq!(dir, cwd);
    }

    #[test]
    fn parse_dir_and_port_flag() {
        let cwd = PathBuf::from("/tmp");
        let (dir, port) =
            parse_serve_args(&[".".into(), "--port".into(), "4173".into()], &cwd).unwrap();
        assert_eq!(port, Some(4173));
        assert_eq!(dir, cwd.join("."));
    }

    #[test]
    fn mime_html() {
        assert!(mime_for(Path::new("index.html")).contains("text/html"));
    }

    #[test]
    fn safe_join_blocks_parent() {
        let root = PathBuf::from("/srv/www");
        let joined = safe_join(&root, "../etc/passwd");
        assert!(
            joined.starts_with(&root)
                || joined == root.join("etc").join("passwd")
                || !joined.display().to_string().contains("..")
        );
        // ParentDir components are skipped
        assert_eq!(joined, root.join("etc").join("passwd"));
    }
}
