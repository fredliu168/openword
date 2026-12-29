//! Built-in GUI host: serves the embedded Writer-style web client and bridges
//! it to the Rust document engine. Pure std networking; no external web server.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use serde::Deserialize;
use serde_json::{json, Value};

use crate::error::{Error, Result};
use crate::model::Document;
use crate::{read_docx, read_file, to_html, to_markdown, to_text, write_docx, write_file};

const INDEX_HTML: &str = include_str!("../gui/index.html");
const APP_CSS: &str = include_str!("../gui/app.css");
const APP_JS: &str = include_str!("../gui/app.js");

const MAX_BODY: usize = 64 * 1024 * 1024;

#[derive(Deserialize)]
struct SaveRequest {
    name: String,
    doc: Document,
}

#[derive(Deserialize)]
struct NameRequest {
    name: String,
}

#[derive(Deserialize)]
struct ExportRequest {
    format: String,
    #[allow(dead_code)]
    name: String,
    doc: Document,
}

struct Response {
    status: u16,
    content_type: String,
    extra: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn ok_json(v: Value) -> Self {
        Self { status: 200, content_type: "application/json; charset=utf-8".into(), extra: Vec::new(), body: v.to_string().into_bytes() }
    }
    fn err(status: u16, msg: impl Into<String>) -> Self {
        Self { status, content_type: "application/json; charset=utf-8".into(), extra: Vec::new(), body: json!({"ok": false, "error": msg.into()}).to_string().into_bytes() }
    }
    fn text(content_type: &str, body: &str) -> Self {
        Self { status: 200, content_type: content_type.into(), extra: Vec::new(), body: body.as_bytes().to_vec() }
    }
    fn bytes(content_type: &str, body: Vec<u8>, filename: Option<&str>) -> Self {
        let mut extra = Vec::new();
        if let Some(f) = filename {
            extra.push(("Content-Disposition".into(), format!("attachment; filename*=UTF-8''{}", percent_encode(f))));
        }
        Self { status: 200, content_type: content_type.into(), extra, body }
    }
    fn status_text(&self) -> &'static str {
        match self.status {
            200 => "OK",
            204 => "No Content",
            400 => "Bad Request",
            404 => "Not Found",
            405 => "Method Not Allowed",
            413 => "Payload Too Large",
            500 => "Internal Server Error",
            _ => "OK",
        }
    }
}

fn percent_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn workspace_root() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.join("samples").is_dir() || cwd.join("gui").is_dir() {
            return cwd;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent().and_then(|p| p.parent()) {
            if p.join("samples").is_dir() {
                return p.to_path_buf();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn sanitize_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    let mut filtered: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        .collect();
    while filtered.ends_with('.') || filtered.ends_with(' ') {
        filtered.pop();
    }
    if filtered.is_empty() {
        filtered = "未命名文档".into();
    }
    let lower = filtered.to_ascii_lowercase();
    if !lower.ends_with(".docx") {
        filtered.push_str(".docx");
    }
    let chars: String = filtered.chars().take(140).collect();
    chars
}

fn filename_stem(name: &str) -> String {
    let n = name.trim_end_matches(".docx");
    if n.is_empty() { "文档".into() } else { n.to_string() }
}

fn read_request(stream: &mut TcpStream) -> std::result::Result<(String, String, HashMap<String, String>, Vec<u8>), String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let mut buf: Vec<u8> = Vec::with_capacity(8192);
    let mut tmp = [0u8; 16384];
    let header_end;
    loop {
        let n = stream.read(&mut tmp).map_err(|e| format!("read error: {e}"))?;
        if n == 0 {
            return Err("connection closed before headers".into());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(pos) = find_bytes(&buf, b"\r\n\r\n") {
            header_end = pos + 4;
            break;
        }
        if buf.len() > 128 * 1024 {
            return Err("headers too large".into());
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).into_owned();
    let mut lines = head.split("\r\n");
    let request_line = lines.next().ok_or("missing request line")?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let content_len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if content_len > MAX_BODY {
        return Err("payload too large".into());
    }
    let mut body = buf[header_end..].to_vec();
    while body.len() < content_len {
        let n = stream.read(&mut tmp).map_err(|e| format!("body read error: {e}"))?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
        if body.len() > MAX_BODY {
            return Err("payload too large".into());
        }
    }
    body.truncate(content_len);
    Ok((method, target, headers, body))
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn handle(mut stream: TcpStream, root: &Path) {
    let response = match read_request(&mut stream) {
        Ok((method, target, headers, body)) => route(&method, &target, &headers, &body, root),
        Err(e) => Response::err(400, e),
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n",
        response.status,
        response.status_text(),
        response.content_type,
        response.body.len()
    );
    for (k, v) in &response.extra {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(&response.body);
    let _ = stream.flush();
}

fn route(method: &str, target: &str, headers: &HashMap<String, String>, body: &[u8], root: &Path) -> Response {
    let path = target.split('?').next().unwrap_or(target);
    if method == "OPTIONS" {
        let mut r = Response { status: 204, content_type: "text/plain".into(), extra: Vec::new(), body: Vec::new() };
        r.extra.push(("Allow".into(), "GET, POST, OPTIONS".into()));
        return r;
    }
    if method == "GET" {
        match path {
            "/" | "/index.html" => return Response::text("text/html; charset=utf-8", INDEX_HTML),
            "/app.css" => return Response::text("text/css; charset=utf-8", APP_CSS),
            "/app.js" => return Response::text("application/javascript; charset=utf-8", APP_JS),
            "/api/health" => return Response::ok_json(json!({"ok": true, "app": "wps-word-rs", "version": env!("CARGO_PKG_VERSION")})),
            "/api/new" => return Response::ok_json(json!({"ok": true, "doc": Document::new()})),
            "/api/samples" => return api_samples(root),
            "/favicon.ico" => return Response { status: 204, content_type: "image/x-icon".into(), extra: Vec::new(), body: Vec::new() },
            _ => {}
        }
    }
    if method == "POST" {
        match path {
            "/api/open" => {
                let name = headers.get("x-filename").map(|s| percent_decode(s)).unwrap_or_else(|| "文档.docx".into());
                return match read_docx(body) {
                    Ok(doc) => Response::ok_json(json!({"ok": true, "name": sanitize_filename(&name), "doc": doc})),
                    Err(e) => Response::ok_json(json!({"ok": false, "error": e.to_string()})),
                };
            }
            "/api/open_sample" => {
                let req: NameRequest = match serde_json::from_slice(body) { Ok(v) => v, Err(e) => return Response::err(400, format!("bad json: {e}")) };
                let name = req.name;
                if name.contains('/') || name.contains('\\') || name.contains("..") || !name.to_ascii_lowercase().ends_with(".docx") {
                    return Response::err(400, "invalid sample name");
                }
                return match read_file(root.join("samples").join(&name)) {
                    Ok(doc) => Response::ok_json(json!({"ok": true, "name": name, "doc": doc})),
                    Err(e) => Response::ok_json(json!({"ok": false, "error": e.to_string()})),
                };
            }
            "/api/save" => {
                let req: SaveRequest = match serde_json::from_slice(body) { Ok(v) => v, Err(e) => return Response::err(400, format!("bad json: {e}")) };
                let name = sanitize_filename(&req.name);
                let dir = root.join("saved");
                if let Err(e) = fs::create_dir_all(&dir) {
                    return Response::err(500, format!("cannot create saved dir: {e}"));
                }
                let path = dir.join(&name);
                return match write_file(&path, &req.doc) {
                    Ok(()) => {
                        let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                        Response::ok_json(json!({"ok": true, "name": name, "path": path.display().to_string(), "bytes": bytes}))
                    }
                    Err(e) => Response::err(500, e.to_string()),
                };
            }
            "/api/build" => {
                let req: SaveRequest = match serde_json::from_slice(body) { Ok(v) => v, Err(e) => return Response::err(400, format!("bad json: {e}")) };
                let name = sanitize_filename(&req.name);
                return match write_docx(&req.doc) {
                    Ok(bytes) => Response::bytes("application/vnd.openxmlformats-officedocument.wordprocessingml.document", bytes, Some(&name)),
                    Err(e) => Response::err(500, e.to_string()),
                };
            }
            "/api/export" => {
                let req: ExportRequest = match serde_json::from_slice(body) { Ok(v) => v, Err(e) => return Response::err(400, format!("bad json: {e}")) };
                let stem = filename_stem(&req.name);
                let (ext, mime, content) = match req.format.as_str() {
                    "html" => ("html", "text/html", to_html(&req.doc)),
                    "md" | "markdown" => ("md", "text/markdown", to_markdown(&req.doc)),
                    "txt" | "text" => ("txt", "text/plain", to_text(&req.doc)),
                    "json" => ("json", "application/json", serde_json::to_string_pretty(&req.doc).unwrap_or_default() + "\n"),
                    other => return Response::err(400, format!("unsupported export format: {other}")),
                };
                return Response::ok_json(json!({"ok": true, "extension": ext, "mime": mime, "name": format!("{stem}.{ext}"), "content": content}));
            }
            "/api/shutdown" => {
                // The GUI can stop its local backend cleanly; the HTTP response is
                // flushed before the process exits.
                let _ = std::thread::spawn(|| {
                    thread::sleep(Duration::from_millis(180));
                    std::process::exit(0);
                });
                return Response::ok_json(json!({"ok": true, "bye": true}));
            }
            _ => {}
        }
    }
    Response::err(404, format!("not found: {method} {path}"))
}

fn api_samples(root: &Path) -> Response {
    let dir = root.join("samples");
    let mut order: Vec<String> = vec!["rust_features.docx".into(), "rich_features.docx".into(), "wps_reference.docx".into(), "edit_ops.docx".into()];
    let mut others: Vec<String> = Vec::new();
    if let Ok(rd) = fs::read_dir(&dir) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.to_ascii_lowercase().ends_with(".docx") && !order.contains(&name) {
                others.push(name);
            }
        }
    }
    others.sort();
    order.extend(others);
    let mut arr = Vec::new();
    for name in order {
        let p = dir.join(&name);
        if let Ok(meta) = fs::metadata(&p) {
            let title = read_file(&p).map(|d| d.metadata.title).unwrap_or_default();
            arr.push(json!({"name": name, "size": meta.len(), "title": title}));
        }
    }
    Response::ok_json(json!({"ok": true, "samples": arr}))
}

fn browser_candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(p) = std::env::var("WPS_WORD_BROWSER") {
        if !p.trim().is_empty() {
            out.push(PathBuf::from(p));
        }
    }
    if let Ok(pf86) = std::env::var("ProgramFiles(x86)") {
        out.push(PathBuf::from(&pf86).join("Microsoft/Edge/Application/msedge.exe"));
        out.push(PathBuf::from(&pf86).join("Google/Chrome/Application/chrome.exe"));
    }
    if let Ok(pf) = std::env::var("ProgramFiles") {
        out.push(PathBuf::from(&pf).join("Microsoft/Edge/Application/msedge.exe"));
        out.push(PathBuf::from(&pf).join("Google/Chrome/Application/chrome.exe"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        out.push(PathBuf::from(&local).join("Microsoft/Edge/Application/msedge.exe"));
        out.push(PathBuf::from(&local).join("Google/Chrome/Application/chrome.exe"));
    }
    out
}

fn launch_app_window(url: &str) {
    let profile = std::env::temp_dir().join("wps-word-rs-gui-profile");
    let _ = fs::create_dir_all(&profile);
    for exe in browser_candidates() {
        if exe.is_file() {
            let mut cmd = Command::new(&exe);
            cmd.arg(format!("--app={url}"))
                .arg("--window-size=1480,950")
                .arg(format!("--user-data-dir={}", profile.display()))
                .arg("--no-first-run")
                .arg("--no-default-browser-check")
                .arg("--disable-features=msEdgeFirstRunExperience,msEdgeSidebarV2")
                .arg("--disable-background-mode");
            match cmd.spawn() {
                Ok(child) => {
                    println!("已启动桌面窗口 {} (pid {})", exe.display(), child.id());
                    return;
                }
                Err(e) => eprintln!("启动 {} 失败: {e}", exe.display()),
            }
        }
    }
    // Last-resort fallback: hand the URL to the registered default browser.
    #[cfg(windows)]
    {
        let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

/// Start the local GUI server. Blocking; opens a standalone app window unless `open` is false.
pub fn run_gui(preferred_port: u16, open: bool) -> Result<()> {
    let root = workspace_root();
    let mut listener_opt = None;
    let mut last_err = None;
    let start = if preferred_port == 0 { 0 } else { preferred_port };
    let attempts = if preferred_port == 0 { 1 } else { 20 };
    for offset in 0..attempts {
        let port = if preferred_port == 0 { 0 } else { start.saturating_add(offset) };
        match TcpListener::bind(("127.0.0.1", port)) {
            Ok(l) => {
                listener_opt = Some(l);
                break;
            }
            Err(e) => last_err = Some(e),
        }
    }
    let listener = match listener_opt {
        Some(l) => l,
        None => return Err(Error::Io(last_err.unwrap_or_else(|| std::io::Error::other("no free port")))),
    };
    let port = listener.local_addr()?.port();
    let url = format!("http://127.0.0.1:{port}/");
    println!("wps-word-rs GUI");
    println!("  工作目录: {}", root.display());
    println!("  地址:     {url}");
    println!("  API:      /api/new /api/open /api/open_sample /api/save /api/build /api/export /api/samples");
    println!("  按 Ctrl+C 结束服务（或在界面「帮助 → 退出客户端」）。");
    if open {
        let u = url.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(150));
            launch_app_window(&u);
        });
    }
    for incoming in listener.incoming() {
        match incoming {
            Ok(stream) => {
                let root = root.clone();
                thread::spawn(move || handle(stream, &root));
            }
            Err(e) => eprintln!("accept error: {e}"),
        }
    }
    Ok(())
}
