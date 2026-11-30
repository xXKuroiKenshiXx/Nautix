//! Single-instance hand-off.
//!
//! The first Nautix process listens on a random loopback port (127.0.0.1 only,
//! never reachable from the network) and writes `port token` to a file inside the
//! user's private local-data folder. A second launch reads that file, sends
//! `token\npath\n`, and exits; the first process opens a new *window* instead of a
//! whole new process — so ten windows cost about as much RAM as one.
//!
//! Hardening: loopback only, per-run random token compared in constant time,
//! 4 KiB message cap, 500 ms read timeout, the only accepted command is
//! "open a window at this existing directory".

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;

fn instance_file() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("nautix").join("instance"))
}

fn random_token() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    // RandomState keys are seeded from the OS CSPRNG.
    let part = |salt: u64| {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(salt ^ std::process::id() as u64);
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
        h.finish()
    };
    format!("{:016x}{:016x}", part(0x9e37_79b9), part(0x7f4a_7c15))
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Tries to hand `path` to an already-running instance. Returns true on success.
pub fn forward(path: Option<&Path>) -> bool {
    let Some(text) = instance_file().and_then(|f| std::fs::read_to_string(f).ok()) else { return false };
    let mut it = text.split_whitespace();
    let (Some(port), Some(token)) = (it.next().and_then(|p| p.parse::<u16>().ok()), it.next()) else { return false };
    // Windows only lets the process that received the user's input (this one,
    // started by Win+E) bring a window to the front; pass that right on.
    if let Some(pid) = it.next().and_then(|p| p.parse::<u32>().ok()) {
        allow_foreground(pid);
    }
    let Ok(mut s) = TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(300)) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
    let msg = format!("{token}\n{}\n", path.map(|p| p.display().to_string()).unwrap_or_default());
    if s.write_all(msg.as_bytes()).is_err() {
        return false;
    }
    let mut ack = [0u8; 2];
    s.read_exact(&mut ack).is_ok() && &ack == b"ok"
}

/// Starts the listener. Each accepted request yields `Some(dir)` or `None` (default location).
pub fn serve(notify: impl Fn() + Send + 'static) -> Option<Receiver<Option<PathBuf>>> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let token = random_token();
    let file = instance_file()?;
    std::fs::create_dir_all(file.parent()?).ok()?;
    std::fs::write(&file, format!("{port} {token} {}", std::process::id())).ok()?;
    let (tx, rx) = channel();
    std::thread::Builder::new()
        .name("ipc".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            for conn in listener.incoming() {
                let Ok(mut c) = conn else { continue };
                let _ = c.set_read_timeout(Some(Duration::from_millis(500)));
                let (mut tok, mut line) = (String::new(), String::new());
                {
                    let mut r = BufReader::new((&c).take(4096));
                    if r.read_line(&mut tok).is_err() || r.read_line(&mut line).is_err() {
                        continue;
                    }
                }
                if !constant_time_eq(tok.trim().as_bytes(), token.as_bytes()) {
                    continue;
                }
                let line = line.trim();
                let dir = (!line.is_empty()).then(|| PathBuf::from(line)).filter(|p| p.is_dir());
                let _ = c.write_all(b"ok");
                if tx.send(dir).is_err() {
                    break;
                }
                notify();
            }
        })
        .ok()?;
    Some(rx)
}

#[cfg(windows)]
fn allow_foreground(pid: u32) {
    #[link(name = "user32")]
    extern "system" {
        fn AllowSetForegroundWindow(pid: u32) -> i32;
    }
    // SAFETY: plain call with a process id.
    unsafe { AllowSetForegroundWindow(pid) };
}

#[cfg(not(windows))]
fn allow_foreground(_: u32) {}
