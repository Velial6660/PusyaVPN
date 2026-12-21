use std::io::Write;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

pub const HELPER: &str = "/usr/lib/pusyavpn/helper";
pub const TUN_NAME: &str = "PusyaVPN";

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").expect("HOME")).join(".config"))
}

pub fn dpapi_protect(data: &[u8]) -> Option<Vec<u8>> {
    let id = std::fs::read_to_string("/proc/sys/kernel/random/uuid").ok()?;
    let mut proc = Command::new("/usr/bin/secret-tool")
        .args([
            "store",
            "--label=PusyaVPN",
            "application",
            "PusyaVPN",
            "id",
            id.trim(),
        ])
        .stdin(Stdio::piped())
        .spawn()
        .ok()?;
    let sent = proc.stdin.take()?.write_all(data);
    let status = proc.wait().ok()?;
    sent.ok()?;
    status.success().then(|| id.trim().as_bytes().to_vec())
}

pub fn dpapi_unprotect(data: &[u8]) -> Option<Vec<u8>> {
    let id = std::str::from_utf8(data).ok()?;
    let out = run_hidden(
        "/usr/bin/secret-tool",
        &["lookup", "application", "PusyaVPN", "id", id],
    )
    .ok()?;
    out.status.success().then_some(out.stdout)
}

pub fn run_hidden(program: &str, args: &[&str]) -> std::io::Result<Output> {
    Command::new(program).args(args).output()
}

fn counter(name: &str) -> Option<u64> {
    std::fs::read_to_string(format!("/sys/class/net/{TUN_NAME}/{name}"))
        .ok()?
        .trim()
        .parse()
        .ok()
}

pub fn tun_index() -> Option<u32> {
    counter("ifindex")?.try_into().ok()
}
pub fn tun_counters() -> Option<(u64, u64)> {
    Some((
        counter("statistics/rx_bytes")?,
        counter("statistics/tx_bytes")?,
    ))
}

fn desktop_file() -> PathBuf {
    config_dir().join("autostart/pusyavpn.desktop")
}
pub fn autostart_enabled() -> bool {
    desktop_file().is_file()
}
pub fn set_autostart(enable: bool) -> Result<(), String> {
    let file = desktop_file();
    if !enable {
        return match std::fs::remove_file(file) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            _ => Err("autostart".into()),
        };
    }
    let exe = match std::env::var_os("APPIMAGE").map(PathBuf::from) {
        Some(path) if path.is_absolute() && path.is_file() => path,
        _ => std::env::current_exe().map_err(|_| "autostart")?,
    };
    let path = exe.to_str().ok_or("autostart")?;
    if path.contains(['\n', '\r', '"', '\\', '$', '`', '%']) {
        return Err("autostart".into());
    }
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|_| "autostart")?;
    std::fs::write(
        file,
        format!("[Desktop Entry]\nType=Application\nName=PusyaVPN\nExec=\"{path}\" --minimized\n"),
    )
    .map_err(|_| "autostart".into())
}
pub fn resolve(host: &str, port: u16) -> Option<SocketAddr> {
    (host, port).to_socket_addrs().ok()?.find(|a| a.is_ipv4())
}

/// TCP connect time in milliseconds (best of two tries).
pub fn tcp_ping(addr: SocketAddr) -> Option<u32> {
    let mut best: Option<u32> = None;
    for _ in 0..2 {
        let t = Instant::now();
        if TcpStream::connect_timeout(&addr, Duration::from_millis(2500)).is_ok() {
            let ms = t.elapsed().as_millis() as u32;
            best = Some(best.map_or(ms, |b| b.min(ms)));
        }
    }
    best
}
