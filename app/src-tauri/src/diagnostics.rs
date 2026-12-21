use crate::{firewall, settings::Settings, sys, vpn};
use serde::Serialize;
use std::net::{Ipv4Addr, UdpSocket};
use std::time::Duration;
#[cfg(windows)]
use windows_sys::Win32::NetworkManagement::IpHelper::GetBestInterface;
#[cfg(windows)]
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;

#[derive(Serialize)]
pub struct Report {
    version: &'static str,
    server: &'static str,
    connection: &'static str,
    core: &'static str,
    tunnel: &'static str,
    https: &'static str,
    dns: &'static str,
    kill_switch: &'static str,
    error: Option<&'static str>,
}

pub fn check(handle: &tauri::AppHandle, manager: &vpn::Vpn) -> Report {
    let before = manager.snapshot();
    let settings = Settings::load();
    let index = sys::tun_index();
    let connected = before.status == "on";
    let mut report = Report {
        version: env!("CARGO_PKG_VERSION"),
        server: server_label(if before.server.is_empty() { &settings.server } else { &before.server }),
        connection: match before.status.as_str() {
            "on" => "on",
            "connecting" => "connecting",
            "reconnecting" => "reconnecting",
            _ => "off",
        },
        core: if !vpn::core_path(handle).is_file() { "missing" } else if before.core_started { "started" } else { "ready" },
        tunnel: if connected && index.is_some() { "ok" } else if connected { "failed" } else { "skipped" },
        https: "skipped",
        dns: "skipped",
        kill_switch: if before.kill_switch_engaged && !connected {
            "blocking"
        } else if before.kill_switch_engaged {
            "protected"
        } else if settings.kill_switch {
            "ready"
        } else {
            "disabled"
        },
        error: before.error.as_deref().map(error_code),
    };
    if let Some(index) = index.filter(|_| connected) {
        report.https = check_https(index);
        report.dns = check_dns(index);
        let after = manager.snapshot();
        if after.status != "on" || after.since != before.since {
            report.https = "changed";
            report.dns = "changed";
            report.tunnel = "changed";
        }
    }
    report
}

#[cfg(target_os = "linux")]
fn routed_via(address: Ipv4Addr, interface: u32) -> bool {
    sys::run_hidden("/usr/bin/ip", &["route", "get", &address.to_string()])
        .is_ok_and(|out| out.status.success() && sys::tun_index() == Some(interface)
            && String::from_utf8_lossy(&out.stdout).split_whitespace().collect::<Vec<_>>()
                .windows(2).any(|pair| pair == ["dev", sys::TUN_NAME]))
}

#[cfg(windows)]
fn routed_via(address: Ipv4Addr, interface: u32) -> bool {
    let mut found = 0;
    let result = unsafe { GetBestInterface(u32::from_ne_bytes(address.octets()), &mut found) };
    result == 0 && found == interface
}

fn check_https(index: u32) -> &'static str {
    if !routed_via(Ipv4Addr::new(1, 1, 1, 1), index) {
        return "outside_tunnel";
    }
    #[cfg(target_os = "linux")]
    let program = "/usr/bin/curl";
    #[cfg(windows)]
    let program = {
    let mut system_dir = [0u16; 260];
    let size = unsafe { GetSystemDirectoryW(system_dir.as_mut_ptr(), system_dir.len() as u32) } as usize;
    if size == 0 || size >= system_dir.len() {
        return "skipped";
    }
    let dir = String::from_utf16_lossy(&system_dir[..size]);
    let curl = std::path::Path::new(&dir).join("curl.exe");
    let Some(program) = curl.to_str().filter(|_| curl.is_file()) else {
        return "skipped";
    };
        program.to_owned()
    };
    match sys::run_hidden(&program, &[
        "-q", "--fail", "--silent", "--ipv4", "--noproxy", "*", "--interface", firewall::TUN_IP4,
        "--connect-timeout", "4", "--max-time", "6", "--output", if cfg!(windows) { "NUL" } else { "/dev/null" }, "https://1.1.1.1/cdn-cgi/trace",
    ]) {
        Ok(out) if out.status.success() => "ok",
        _ => "failed",
    }
}

fn check_dns(index: u32) -> &'static str {
    #[cfg(target_os = "linux")]
    let Some(server) = std::fs::read_to_string("/etc/resolv.conf").ok().and_then(|text|
        text.lines().find_map(|line| {
            let mut fields = line.split_whitespace();
            if fields.next()? != "nameserver" { return None; }
            fields.next()?.parse::<Ipv4Addr>().ok().filter(|ip| !ip.is_loopback())
        })) else { return "skipped" };
    #[cfg(windows)]
    let script = format!(
        "(Get-DnsClientServerAddress -InterfaceIndex {index} -AddressFamily IPv4 -ErrorAction Stop).ServerAddresses"
    );
    #[cfg(windows)]
    let Some(server) = sys::powershell(&script).ok().filter(|out| out.status.success()).and_then(|out| {
        String::from_utf8_lossy(&out.stdout).lines().find_map(|line| line.trim().parse::<Ipv4Addr>().ok())
    }) else {
        return "skipped";
    };
    if !routed_via(server, index) {
        return "outside_tunnel";
    }
    let query = b"\x43\xaf\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x03com\x00\x00\x01\x00\x01";
    let result = (|| -> std::io::Result<bool> {
        let socket = UdpSocket::bind((firewall::TUN_IP4, 0))?;
        socket.connect((server, 53))?;
        socket.set_read_timeout(Some(Duration::from_secs(3)))?;
        socket.set_write_timeout(Some(Duration::from_secs(3)))?;
        socket.send(query)?;
        let mut reply = [0u8; 512];
        let len = socket.recv(&mut reply)?;
        Ok(len >= 12 && reply[..2] == query[..2] && reply[2] & 0x80 != 0
            && reply[3] & 0x0f == 0 && u16::from_be_bytes([reply[6], reply[7]]) > 0)
    })();
    if matches!(result, Ok(true)) { "ok" } else { "failed" }
}

fn server_label(value: &str) -> &'static str {
    const NAMES: &[&str] = &["Main", "Main ISP", "Reserve", "Reserve ISP", "Bismellyah", "Sweden", "Netherlands", "Germany"];
    NAMES.iter().copied().find(|name| name.eq_ignore_ascii_case(value)).unwrap_or(
        if value == "auto" || value.is_empty() { "auto" } else { "other" }
    )
}

fn error_code(value: &str) -> &'static str {
    match value {
        "core" => "core",
        "token" => "token",
        "login" => "login",
        "dns" => "dns",
        "gateway" => "gateway",
        "firewall" => "firewall",
        "firewall_path" => "firewall_path",
        "firewall_restore" => "firewall_restore",
        "unavailable" => "unavailable",
        _ => "connect",
    }
}
