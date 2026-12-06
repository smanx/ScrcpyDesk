//! 应用内投屏截图服务：把 adb screencap 帧以 MJPEG 流提供给前端 <img> 直接显示。
//! AI 任务用 --no-window 启动 scrcpy（只保留虚拟屏和输入），画面改由本服务呈现。
use crate::{adb, config};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;

static STREAM_PORT: OnceLock<Mutex<Option<u16>>> = OnceLock::new();

fn port_cell() -> &'static Mutex<Option<u16>> {
    STREAM_PORT.get_or_init(|| Mutex::new(None))
}

pub fn stream_port() -> Option<u16> {
    *port_cell().lock().unwrap()
}

/// 启动本地流服务（随机端口，仅监听 127.0.0.1）
pub fn start_server(app: AppHandle) {
    let listener = match TcpListener::bind("127.0.0.1:0") {
        Ok(l) => l,
        Err(_) => return,
    };
    let port = match listener.local_addr() {
        Ok(a) => a.port(),
        Err(_) => return,
    };
    *port_cell().lock().unwrap() = Some(port);
    crate::debug_log(&app, &format!("stream server listening on 127.0.0.1:{}", port));

    std::thread::spawn(move || {
        for stream in listener.incoming() {
            match stream {
                Ok(s) => {
                    let a = app.clone();
                    std::thread::spawn(move || serve_client(s, a));
                }
                Err(_) => continue,
            }
        }
    });
}

fn read_request(stream: &mut TcpStream) -> Option<String> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut buf = [0u8; 4096];
    let mut data = String::new();
    for _ in 0..8 {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 { break; }
        data.push_str(&String::from_utf8_lossy(&buf[..n]));
        if data.contains("\r\n\r\n") { break; }
    }
    if data.starts_with("GET ") { Some(data) } else { None }
}

fn query_value(req: &str, key: &str) -> Option<String> {
    let path = req.split_whitespace().nth(1)?;
    let q = path.split_once('?')?.1;
    for pair in q.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return Some(percent_decode(v));
            }
        }
    }
    None
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}
fn hex(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

fn serve_client(mut stream: TcpStream, app: AppHandle) {
    let req = match read_request(&mut stream) {
        Some(r) => r,
        None => return,
    };
    if !req.starts_with("GET /stream") {
        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        return;
    }
    let serial = match query_value(&req, "serial") {
        Some(s) if !s.is_empty() => s,
        _ => {
            let _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n");
            return;
        }
    };
    let display = query_value(&req, "display").and_then(|v| v.parse::<u32>().ok());
    let fps = query_value(&req, "fps").and_then(|v| v.parse::<u64>().ok()).unwrap_or(8).clamp(1, 20);

    let header = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=frame\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-cache,no-store\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(header.as_bytes()).is_err() {
        return;
    }

    let adb = {
        let cfg = config::load(&app);
        adb::resolve(&app, "adb", &cfg.adb_path)
    };
    if adb.as_os_str().is_empty() {
        return;
    }

    let min_gap = Duration::from_millis(1000 / fps);
    let mut dark_streak = 0u32;
    loop {
        let started = Instant::now();
        let bytes = match adb::screencap(&adb, &serial, display) {
            Ok(b) if b.len() > 100 => b,
            _ => {
                std::thread::sleep(Duration::from_millis(300));
                continue;
            }
        };
        // 息屏时 screencap 抓到的是极小的全黑帧（通常 <50KB）。
        // 连续多帧都偏小视为息屏，自动点亮一次，避免页面里一直黑屏。
        if bytes.len() < 40_000 {
            dark_streak += 1;
            if dark_streak == 3 {
                let _ = adb::wake_display(&adb, &serial);
            }
        } else {
            dark_streak = 0;
        }
        let mut part = Vec::with_capacity(bytes.len() + 128);
        part.extend_from_slice(b"--frame\r\nContent-Type: image/png\r\nContent-Length: ");
        part.extend_from_slice(bytes.len().to_string().as_bytes());
        part.extend_from_slice(b"\r\n\r\n");
        part.extend_from_slice(&bytes);
        part.extend_from_slice(b"\r\n");
        if stream.write_all(&part).is_err() || stream.flush().is_err() {
            break;
        }
        let elapsed = started.elapsed();
        if elapsed < min_gap {
            std::thread::sleep(min_gap - elapsed);
        }
    }
}
