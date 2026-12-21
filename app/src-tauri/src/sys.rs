//! Small Windows helpers: DPAPI, interface counters, autostart, hidden commands, ping.

use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::os::windows::process::CommandExt;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;
pub const TUN_NAME: &str = "PusyaVPN";
const TASK_NAME: &str = "PusyaVPN";

// ---------------------------------------------------------------- DPAPI

use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
};

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    }
}

pub fn dpapi_protect(data: &[u8]) -> Option<Vec<u8>> {
    unsafe {
        let input = blob(data);
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let ok = CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &mut out,
        );
        if ok == 0 {
            return None;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as _);
        Some(v)
    }
}

pub fn dpapi_unprotect(data: &[u8]) -> Option<Vec<u8>> {
    unsafe {
        let input = blob(data);
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        let ok = CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &mut out,
        );
        if ok == 0 {
            return None;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(out.pbData as _);
        Some(v)
    }
}

// ------------------------------------------------------- interface counters

use windows_sys::Win32::NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_TABLE2};

/// Returns (bytes received, bytes sent) of the VPN adapter, if it exists.
pub fn tun_counters() -> Option<(u64, u64)> {
    tun_row(|row| (row.InOctets, row.OutOctets))
}

pub fn tun_index() -> Option<u32> {
    tun_row(|row| row.InterfaceIndex)
}

fn tun_row<T>(get: impl FnOnce(&windows_sys::Win32::NetworkManagement::IpHelper::MIB_IF_ROW2) -> T) -> Option<T> {
    unsafe {
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        if GetIfTable2(&mut table) != 0 || table.is_null() {
            return None;
        }
        let n = (*table).NumEntries as usize;
        let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), n);
        let mut result = None;
        for row in rows {
            let len = row.Alias.iter().position(|&c| c == 0).unwrap_or(row.Alias.len());
            let alias = String::from_utf16_lossy(&row.Alias[..len]);
            if alias.eq_ignore_ascii_case(TUN_NAME) {
                result = Some(get(row));
                break;
            }
        }
        FreeMibTable(table as _);
        result
    }
}

// ------------------------------------------------------------ commands

pub fn run_hidden(program: &str, args: &[&str]) -> std::io::Result<Output> {
    Command::new(program)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
}

pub fn powershell(script: &str) -> std::io::Result<Output> {
    run_hidden(
        "powershell.exe",
        &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script],
    )
}

// ------------------------------------------------------------ autostart

/// The app needs administrator rights (it creates a network adapter), and
/// Windows does not start elevated programs from the "Run" registry key, so
/// autostart is a Task Scheduler task with the highest privileges.
pub fn set_autostart(enable: bool) -> Result<(), String> {
    if enable {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let tr = format!("\"{}\" --minimized", exe.display());
        let out = run_hidden(
            "schtasks.exe",
            &["/Create", "/TN", TASK_NAME, "/TR", &tr, "/SC", "ONLOGON", "/RL", "HIGHEST", "/F"],
        )
        .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        // Allow the task to run on battery power as well.
        let _ = powershell(&format!(
            "$s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0; \
             Set-ScheduledTask -TaskName '{TASK_NAME}' -Settings $s | Out-Null"
        ));
    } else {
        let _ = run_hidden("schtasks.exe", &["/Delete", "/TN", TASK_NAME, "/F"]);
    }
    Ok(())
}

pub fn autostart_enabled() -> bool {
    run_hidden("schtasks.exe", &["/Query", "/TN", TASK_NAME])
        .map(|o| o.status.success())
        .unwrap_or(false)
}

// ------------------------------------------------------------------ ping

pub fn resolve(host: &str, port: u16) -> Option<SocketAddr> {
    (host, port)
        .to_socket_addrs()
        .ok()?
        .find(|a| a.is_ipv4())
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
