use crate::sys;
use std::process::Command;

pub const TUN_IP4: &str = "10.0.0.1";
pub const TUN_IP6: &str = "fd00::1";

pub fn is_engaged() -> bool {
    std::path::Path::new("/run/pusyavpn/blocked").exists()
}

fn execute(action: &str, ips: &[String]) -> Result<(), String> {
    if Command::new("/usr/bin/pkexec")
        .args([sys::HELPER, action])
        .args(ips)
        .status()
        .is_ok_and(|s| s.success())
    {
        Ok(())
    } else {
        Err(if action == "release" {
            "firewall_restore"
        } else {
            "firewall"
        }
        .into())
    }
}

pub fn engage(_: &str, ips: &[String]) -> Result<(), String> {
    execute("engage", ips)
}
pub fn release() -> Result<(), String> {
    execute("release", &[])
}
pub fn cleanup_at_logon() {
    if is_engaged() {
        let _ = release();
    }
}
