//! Runs the FPTN core (fptn-client-cli.exe) and keeps the connection alive.

use crate::{firewall, settings::Settings, sys, token};
use serde::Serialize;
use std::io::{BufRead, BufReader, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Debug, Clone, Serialize, Default)]
pub struct VpnState {
    /// "off" | "connecting" | "on" | "reconnecting"
    pub status: String,
    pub server: String,
    pub ip: String,
    /// Unix time in ms when the tunnel came up.
    pub since: u64,
    /// Error code of the last failure (shown once, then cleared by the UI).
    pub error: Option<String>,
    pub kill_switch_engaged: bool,
    pub core_started: bool,
}

#[derive(Default)]
pub struct Vpn {
    pub state: Mutex<VpnState>,
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
    running: Arc<AtomicBool>,
    lifecycle: Mutex<()>,
    stats: Mutex<Option<(Instant, u64, u64)>>,
}

#[derive(Serialize)]
pub struct Stats {
    pub down: f64,
    pub up: f64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(target_os = "linux")]
pub fn core_path(_: &AppHandle) -> PathBuf {
    "/usr/lib/pusyavpn/fptn-client-cli".into()
}

#[cfg(windows)]
pub fn core_path(app: &AppHandle) -> PathBuf {
    let res = app
        .path()
        .resource_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    let p = res.join("core").join("fptn-client-cli.exe");
    if p.exists() {
        return p;
    }
    // Development build: binaries live in src-tauri/resources/core.
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("core")
        .join("fptn-client-cli.exe")
}

impl Vpn {
    fn set(&self, app: &AppHandle, f: impl FnOnce(&mut VpnState)) {
        let snapshot = {
            let mut st = self.state.lock().unwrap();
            f(&mut st);
            st.kill_switch_engaged = firewall::is_engaged();
            st.clone()
        };
        let _ = app.emit("vpn-state", &snapshot);
        crate::tray::update(app, &snapshot);
    }

    pub fn snapshot(&self) -> VpnState {
        let mut state = self.state.lock().unwrap().clone();
        state.kill_switch_engaged = firewall::is_engaged();
        state
    }

    pub fn is_active(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn while_disconnected<T>(&self, change: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let _guard = self.lifecycle.try_lock().map_err(|_| "vpn_active".to_string())?;
        if self.is_active() { return Err("vpn_active".into()); }
        change()
    }

    pub fn stats(&self) -> Stats {
        let Some((rx, tx)) = sys::tun_counters() else {
            *self.stats.lock().unwrap() = None;
            return Stats { down: 0.0, up: 0.0 };
        };
        let now = Instant::now();
        let mut last = self.stats.lock().unwrap();
        let res = match *last {
            Some((t, prx, ptx)) => {
                let dt = now.duration_since(t).as_secs_f64().max(0.001);
                Stats {
                    down: rx.saturating_sub(prx) as f64 / dt,
                    up: tx.saturating_sub(ptx) as f64 / dt,
                }
            }
            None => Stats { down: 0.0, up: 0.0 },
        };
        *last = Some((now, rx, tx));
        res
    }

    pub fn connect(self: &Arc<Self>, app: &AppHandle) -> Result<(), String> {
        self.connect_to(app, None)
    }

    pub fn connect_to(self: &Arc<Self>, app: &AppHandle, selected: Option<(u64, &str)>) -> Result<(), String> {
        let _guard = self.lifecycle.try_lock().map_err(|_| "restoring".to_string())?;
        if self.is_active() {
            return Ok(());
        }
        if let Some((key_id, server)) = selected {
            Settings::update(|settings| {
                if settings.active_key_id != key_id { return Err("source_changed"); }
                let token = settings.token().and_then(|raw| token::parse(&raw).ok()).ok_or("token")?;
                if server != "auto" && !token.servers.iter().any(|item| item.name == server) {
                    return Err("unavailable");
                }
                settings.server = server.to_owned();
                Ok(())
            }).map_err(|_| "store".to_string())??;
            let _ = app.emit("tray-server-selected", (key_id, server));
        }
        self.running.store(true, Ordering::SeqCst);
        self.stop.store(false, Ordering::SeqCst);
        self.set(app, |s| {
            *s = VpnState { status: "connecting".into(), ..Default::default() };
        });

        let this = self.clone();
        let app = app.clone();
        std::thread::spawn(move || {
            let result = this.supervise(&app);
            this.set(&app, |s| {
                s.status = "off".into();
                s.ip.clear();
                s.since = 0;
                s.error = result.err();
                this.running.store(false, Ordering::SeqCst);
            });
        });
        Ok(())
    }

    pub fn disconnect(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(mut stdin) = self.stdin.lock().unwrap().take() {
            let _ = stdin.write_all(b"stop\n");
            let _ = stdin.flush();
            // Dropping stdin closes the pipe, which also stops the core.
        }
    }

    pub fn restore_internet(&self, app: &AppHandle) -> Result<(), String> {
        let _guard = self.lifecycle.try_lock().map_err(|_| "restoring".to_string())?;
        if !firewall::is_engaged() {
            return Ok(());
        }
        self.disconnect_and_wait(Duration::from_secs(15));
        if self.is_active() {
            return Err("firewall_restore".into());
        }
        firewall::release()?;
        let _ = Settings::update(|settings| settings.kill_switch_engaged = false);
        self.set(app, |state| state.error = None);
        Ok(())
    }

    /// Blocks until the core has exited (used on application exit).
    pub fn disconnect_and_wait(&self, timeout: Duration) {
        self.disconnect();
        let t = Instant::now();
        while self.is_active() && t.elapsed() < timeout {
            std::thread::sleep(Duration::from_millis(100));
        }
        if let Some(child) = self.child.lock().unwrap().as_mut() {
            let _ = child.kill();
        }
    }

    fn supervise(&self, app: &AppHandle) -> Result<(), String> {
        let mut settings = Settings::load();
        let raw = settings.token().ok_or("token")?;
        let mut tok = token::parse(&raw).map_err(|_| "token".to_string())?;
        let core = core_path(app);
        if !core.exists() {
            return Err("core".into());
        }

        // Kill switch: resolve servers now (DNS will be blocked later) and
        // hand the core a key that contains IP addresses instead of names.
        let mut kill_switch = false;
        if settings.kill_switch {
            let mut ips = Vec::new();
            for s in tok.servers.iter_mut() {
                let ip = sys::resolve(&s.host, s.port)
                    .map(|a| a.ip().to_string())
                    .or_else(|| settings.resolved.get(&s.name).cloned());
                if let Some(ip) = ip {
                    settings.resolved.insert(s.name.clone(), ip.clone());
                    s.host = ip.clone();
                    ips.push(ip);
                }
            }
            let resolved = settings.resolved.clone();
            Settings::update(|s| {
                s.kill_switch_engaged = true;
                if s.token_enc == settings.token_enc { s.resolved.extend(resolved); }
            }).map_err(|_| "firewall".to_string())?;
            firewall::engage(&core.display().to_string(), &ips).map_err(|e| {
                log_line(&format!("firewall: {e}"));
                if e == "core_rule" || e == "app_rule" { "firewall_path" } else { "firewall" }.to_string()
            })?;
            self.set(app, |_| {});
            kill_switch = true;
        }
        let access_token = if kill_switch { token::encode(&tok) } else { raw.clone() };

        let mut args: Vec<String> = vec![
            "--access-token".into(), access_token,
            "--tun-interface-name".into(), sys::TUN_NAME.into(),
            "--tun-interface-ip".into(), firewall::TUN_IP4.into(),
            "--tun-interface-ipv6".into(), firewall::TUN_IP6.into(),
            "--sni".into(), if settings.sni.trim().is_empty() { "github.com".into() } else { settings.sni.trim().into() },
            "--bypass-method".into(), settings.bypass_method.clone(),
            "--connection-strategy".into(), settings.strategy.clone(),
            "--enable-ad-block".into(), settings.ad_block.to_string(),
            "--enable-split-tunnel".into(), settings.split_enabled.to_string(),
            "--split-tunnel-mode".into(), settings.split_mode.clone(),
        ];
        let domains = settings
            .split_domains
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(|d| d.trim().trim_start_matches('.'))
            .filter(|d| !d.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        if !domains.is_empty() {
            args.push("--split-tunnel-domains".into());
            args.push(domains);
        }
        if settings.server != "auto" && tok.servers.iter().any(|s| s.name == settings.server) {
            args.push("--preferred-server".into());
            args.push(settings.server.clone());
        }

        let mut ever_connected = false;
        let mut failures = 0u32;
        let result = loop {
            if self.stop.load(Ordering::SeqCst) {
                break Ok(());
            }
            let outcome = self.run_once(app, &core, &args);
            if self.stop.load(Ordering::SeqCst) {
                break Ok(());
            }
            match outcome {
                RunOutcome::Lost => {
                    ever_connected = true;
                    failures = 0;
                }
                RunOutcome::Failed(code) => {
                    // A bad key or an expired subscription will not fix itself.
                    if matches!(code.as_str(), "token" | "login" | "authorization") {
                        break Err(code);
                    }
                    failures += 1;
                    if !ever_connected && failures >= 3 {
                        break Err(code);
                    }
                }
            }
            self.set(app, |s| {
                s.status = if ever_connected { "reconnecting" } else { "connecting" }.into();
            });
            let wait = Duration::from_secs((2u64 << failures.min(3)).min(15));
            let t = Instant::now();
            while t.elapsed() < wait && !self.stop.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(200));
            }
        };

        if kill_switch {
            firewall::release()?;
            let _ = Settings::update(|s| s.kill_switch_engaged = false);
        }
        result
    }

    fn run_once(&self, app: &AppHandle, core: &PathBuf, args: &[String]) -> RunOutcome {
        #[cfg(windows)]
        let workdir = crate::settings::data_dir();
        let baseline = sys::tun_counters().unwrap_or_default();
        #[cfg(target_os = "linux")]
        let spawned = Command::new("/usr/bin/pkexec")
            .args([sys::HELPER, "run"]).args(&args[2..])
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
        #[cfg(windows)]
        let spawned = Command::new(core)
            .args(args)
            .current_dir(&workdir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(sys::CREATE_NO_WINDOW)
            .spawn();
        let mut child = match spawned {
            Ok(c) => c,
            Err(e) => {
                log_line(&format!("spawn failed: {e}"));
                return RunOutcome::Failed("core".into());
            }
        };
        #[cfg(target_os = "linux")]
        if writeln!(child.stdin.as_mut().unwrap(), "{}", args[1]).is_err() {
            drop(child.stdin.take());
            let _ = child.wait();
            return RunOutcome::Failed("core".into());
        }
        *self.stdin.lock().unwrap() = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        *self.child.lock().unwrap() = Some(child);
        self.set(app, |state| state.core_started = true);

        let error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let connected = Arc::new(AtomicBool::new(false));

        if let Some(err) = stderr {
            std::thread::spawn(move || {
                for_core_line(BufReader::new(err), log_line);
            });
        }
        let reader = stdout.map(|out| {
            let error = error.clone();
            let connected = connected.clone();
            let app = app.clone();
            std::thread::spawn(move || {
                for_core_line(BufReader::new(out), |line| {
                    log_line(line);
                    let mut parts = line.trim().split('\t');
                    match parts.next() {
                        Some("PUSYA:CONNECTED") => {
                            let server = parts.next().unwrap_or_default().to_string();
                            let ip = parts.next().unwrap_or_default().to_string();
                            connected.store(true, Ordering::SeqCst);
                            let vpn = app.state::<Arc<Vpn>>();
                            vpn.set(&app, |s| {
                                *s = VpnState {
                                    status: "on".into(),
                                    server,
                                    ip,
                                    since: if s.status == "on" { s.since } else { now_ms() },
                                    error: None,
                                    ..s.clone()
                                };
                            });
                        }
                        Some("PUSYA:ERROR") => {
                            *error.lock().unwrap() = parts.next().map(str::to_string);
                        }
                        _ => {}
                    }
                });
            })
        });

        // Wait for the core to exit.
        let mut next_adapter_check = Instant::now() + Duration::from_secs(1);
        loop {
            let done = {
                let mut guard = self.child.lock().unwrap();
                match guard.as_mut().map(|c| c.try_wait()) {
                    Some(Ok(Some(_))) | Some(Err(_)) | None => true,
                    Some(Ok(None)) => false,
                }
            };
            if done {
                break;
            }
            // The user asked to stop but the core ignores us: give it 10 s.
            if self.stop.load(Ordering::SeqCst) {
                let t = Instant::now();
                loop {
                    let exited = matches!(
                        self.child.lock().unwrap().as_mut().map(|c| c.try_wait()),
                        Some(Ok(Some(_))) | None
                    );
                    if exited {
                        break;
                    }
                    if t.elapsed() > Duration::from_secs(10) {
                        if let Some(c) = self.child.lock().unwrap().as_mut() {
                            let _ = c.kill();
                        }
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                break;
            }
            if !connected.load(Ordering::SeqCst) && Instant::now() >= next_adapter_check {
                next_adapter_check = Instant::now() + Duration::from_secs(1);
                if sys::tun_counters().is_some_and(|(rx, tx)| rx > baseline.0 && tx > baseline.1)
                    && !connected.swap(true, Ordering::SeqCst)
                {
                    self.set(app, |s| {
                        if s.status != "on" {
                            s.status = "on".into();
                            s.since = now_ms();
                            s.error = None;
                        }
                    });
                }
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if let Some(r) = reader {
            let _ = r.join();
        }
        #[cfg(target_os = "linux")]
        let denied = self.child.lock().unwrap().as_mut()
            .and_then(|child| child.try_wait().ok().flatten())
            .is_some_and(|status| matches!(status.code(), Some(126 | 127)));
        *self.child.lock().unwrap() = None;
        *self.stdin.lock().unwrap() = None;
        *self.stats.lock().unwrap() = None;

        #[cfg(target_os = "linux")]
        if denied {
            return RunOutcome::Failed("authorization".into());
        }
        if connected.load(Ordering::SeqCst) {
            RunOutcome::Lost
        } else {
            RunOutcome::Failed(error.lock().unwrap().clone().unwrap_or_else(|| "connect".into()))
        }
    }
}

fn for_core_line(mut reader: impl BufRead, mut accept: impl FnMut(&str)) {
    let mut bytes = Vec::new();
    loop {
        bytes.clear();
        match reader.read_until(b'\n', &mut bytes) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&bytes);
                accept(line.trim_end_matches(['\r', '\n']));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerates_windows_log_encoding_before_connected_signal() {
        let input = b"[windows] \xff\xe0\r\nPUSYA:CONNECTED\tNetherlands\t192.0.2.1\r\n";
        let mut received = Vec::new();
        for_core_line(&input[..], |line| received.push(line.to_owned()));
        assert_eq!(received.len(), 2);
        assert_eq!(received[1], "PUSYA:CONNECTED\tNetherlands\t192.0.2.1");
    }
}

enum RunOutcome {
    /// The tunnel was up and then dropped.
    Lost,
    /// The core exited before the tunnel came up.
    Failed(String),
}

/// Appends a line to %APPDATA%\PusyaVPN\pusyavpn.log (kept under ~1 MB).
pub fn log_line(line: &str) {
    use std::fs::OpenOptions;
    let path = crate::settings::data_dir().join("pusyavpn.log");
    if std::fs::metadata(&path).map(|m| m.len() > 1_000_000).unwrap_or(false) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        // Never write the access key to the log.
        let safe = if line.contains("fptn:") || line.contains("fptnb:") { "[hidden]" } else { line };
        let _ = writeln!(f, "{} {}", now_ms(), safe);
    }
}
