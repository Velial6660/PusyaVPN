//! Kill switch built on Windows Defender Firewall.
//!
//! While engaged, the default outbound action of every firewall profile is
//! "Block", and only these are allowed:
//!   * the VPN core and the app itself (to reach / ping the VPN servers),
//!   * the VPN server addresses,
//!   * traffic leaving through the tunnel (source address 10.0.0.1 / fd00::1),
//!   * the local network and DHCP.
//! If the tunnel drops, everything else stays blocked until the user presses
//! "Disconnect" or the VPN comes back.

use crate::settings::data_dir;
use crate::sys::powershell;

const GROUP: &str = "PusyaVPN Kill Switch";
const CLEANUP_TASK: &str = "PusyaVPN Cleanup";
const READ_BACKUP: &str = r"
    $saved = @{};
    foreach ($line in (Get-Content -LiteralPath $bk)) {
        if ($line -notmatch '^(Domain|Private|Public)=(Allow|Block|NotConfigured)(,(True|False|NotConfigured))?$' -or $saved.ContainsKey($Matches[1])) {
            throw 'Invalid firewall backup'
        }
        $saved[$Matches[1]] = @{ Outbound = $Matches[2]; Enabled = $Matches[4] }
    }
    if ($saved.Count -ne 3) { throw 'Incomplete firewall backup' }
";
pub const TUN_IP4: &str = "10.0.0.1";
pub const TUN_IP6: &str = "fd00::1";

fn backup_path() -> std::path::PathBuf {
    data_dir().join("firewall-backup.txt")
}

pub fn is_engaged() -> bool {
    backup_path().exists()
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

// NetSecurity expects a Win32 path, even when Tauri returns a verbatim path.
fn program_path(path: &str) -> String {
    if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{unc}");
    }
    path.strip_prefix(r"\\?\").unwrap_or(path).to_owned()
}

pub fn engage(core_exe: &str, server_ips: &[String]) -> Result<(), String> {
    let app_exe = std::env::current_exe()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    let backup = backup_path();
    let ips = if server_ips.is_empty() {
        String::new()
    } else {
        format!(
            "New-NetFirewallRule -DisplayName 'PusyaVPN servers' -Group $g -Direction Outbound -Action Allow -RemoteAddress @({}) | Out-Null;",
            server_ips.iter().map(|s| ps_quote(s)).collect::<Vec<_>>().join(",")
        )
    };
    let script = format!(
        "$ErrorActionPreference='Stop'; $g={group}; $phase='backup';
         try {{
         $bk={backup};
         if (-not (Test-Path $bk)) {{
           Get-NetFirewallProfile -PolicyStore PersistentStore | ForEach-Object {{ \"$($_.Name)=$($_.DefaultOutboundAction),$($_.Enabled)\" }} | Set-Content -Encoding ascii \"$bk.tmp\"
           Move-Item -LiteralPath \"$bk.tmp\" -Destination $bk
         }}
         {read_backup}
         $phase='core_rule';
         Remove-NetFirewallRule -Group $g -ErrorAction SilentlyContinue;
         New-NetFirewallRule -DisplayName 'PusyaVPN core' -Group $g -Direction Outbound -Action Allow -Program {core} | Out-Null;
         $phase='app_rule';
         New-NetFirewallRule -DisplayName 'PusyaVPN app' -Group $g -Direction Outbound -Action Allow -Program {app} | Out-Null;
         $phase='network_rules';
         New-NetFirewallRule -DisplayName 'PusyaVPN tunnel' -Group $g -Direction Outbound -Action Allow -LocalAddress @('{ip4}','{ip6}') | Out-Null;
         New-NetFirewallRule -DisplayName 'PusyaVPN LAN' -Group $g -Direction Outbound -Action Allow -RemoteAddress @('LocalSubnet','10.0.0.0/8','172.16.0.0/12','192.168.0.0/16','169.254.0.0/16','fe80::/10') | Out-Null;
         New-NetFirewallRule -DisplayName 'PusyaVPN DHCP' -Group $g -Direction Outbound -Action Allow -Protocol UDP -LocalPort 68 -RemotePort 67 | Out-Null;
         {ips}
         $phase='enable_profiles';
         Set-NetFirewallProfile -PolicyStore PersistentStore -All -Enabled True -DefaultOutboundAction Block;
         $phase='verify_policy';
         $active = @(Get-NetFirewallProfile -PolicyStore ActiveStore)
         if ($active.Count -ne 3 -or @($active | Where-Object {{ [string]$_.Enabled -ne 'True' -or [string]$_.DefaultOutboundAction -ne 'Block' }}).Count -gt 0) {{
           throw 'Windows policy prevented activation of Kill Switch'
         }}
         'ok'
         }} catch {{
           [Console]::Error.WriteLine(('{{0}} ({{1}})' -f $phase, $_.FullyQualifiedErrorId));
           exit 1
         }}",
        group = ps_quote(GROUP),
        backup = ps_quote(&backup.display().to_string()),
        core = ps_quote(&program_path(core_exe)),
        app = ps_quote(&program_path(&app_exe)),
        ip4 = TUN_IP4,
        ip6 = TUN_IP6,
        ips = ips,
        read_backup = READ_BACKUP,
    );
    let out = powershell(&script);
    if out.as_ref().is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "ok") {
        // If Windows shuts down while the kill switch is on, unblock the
        // internet at the next logon even if PusyaVPN is not started.
        let tr = format!("\"{app_exe}\" --cleanup");
        let _ = crate::sys::run_hidden(
            "schtasks.exe",
            &["/Create", "/TN", CLEANUP_TASK, "/TR", &tr, "/SC", "ONLOGON", "/RL", "HIGHEST", "/F"],
        );
        Ok(())
    } else {
        let phase = out.ok().and_then(|out| {
            let stderr = String::from_utf8_lossy(&out.stderr);
            stderr.split_whitespace().next().map(str::to_owned)
        }).filter(|phase| ["backup", "core_rule", "app_rule", "network_rules", "enable_profiles", "verify_policy"].contains(&phase.as_str()));
        let _ = release();
        Err(phase.unwrap_or_else(|| "firewall".into()))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn normalizes_paths_for_netsecurity() {
        assert_eq!(super::program_path(r"\\?\D:\PusyaVPN\core\client.exe"), r"D:\PusyaVPN\core\client.exe");
        assert_eq!(super::program_path(r"D:\PusyaVPN\PusyaVPN.exe"), r"D:\PusyaVPN\PusyaVPN.exe");
        assert_eq!(super::program_path(r"\\?\UNC\server\share\client.exe"), r"\\server\share\client.exe");
    }
}

pub fn release() -> Result<(), String> {
    let backup = backup_path();
    if !backup.exists() {
        return Ok(());
    }
    let script = format!(
        "$ErrorActionPreference='Stop'; $g={group}; $bk={backup};
         {read_backup}
         foreach ($name in $saved.Keys) {{
           $old = $saved[$name]
           $params = @{{ PolicyStore = 'PersistentStore'; Name = $name; DefaultOutboundAction = $old.Outbound }}
           if ($old.Enabled) {{ $params.Enabled = $old.Enabled }}
           Set-NetFirewallProfile @params
         }}
         $owned = @(Get-NetFirewallRule -PolicyStore PersistentStore | Where-Object {{ $_.Group -eq $g }})
         if ($owned.Count -gt 0) {{ $owned | Remove-NetFirewallRule }}
         foreach ($profile in (Get-NetFirewallProfile -PolicyStore PersistentStore)) {{
           $old = $saved[$profile.Name]
           if ($old.Outbound -ne [string]$profile.DefaultOutboundAction -or ($old.Enabled -and $old.Enabled -ne [string]$profile.Enabled)) {{
             throw 'Firewall profile was not restored'
           }}
         }}
         Remove-Item -LiteralPath $bk -Force;
         'ok'",
        group = ps_quote(GROUP),
        backup = ps_quote(&backup.display().to_string()),
        read_backup = READ_BACKUP,
    );
    let out = powershell(&script).map_err(|_| "firewall_restore".to_string())?;
    if !out.status.success() || String::from_utf8_lossy(&out.stdout).trim() != "ok" || backup.exists() {
        return Err("firewall_restore".into());
    }
    let _ = crate::sys::run_hidden("schtasks.exe", &["/Delete", "/TN", CLEANUP_TASK, "/F"]);
    Ok(())
}

/// Entry point for `pusyavpn.exe --cleanup` (scheduled at logon while the
/// kill switch is engaged). Does nothing if PusyaVPN itself is running.
pub fn cleanup_at_logon() {
    let others = crate::sys::run_hidden("tasklist.exe", &["/FI", "IMAGENAME eq pusyavpn.exe", "/NH"])
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().matches("pusyavpn.exe").count())
        .unwrap_or(0);
    if others > 1 {
        return;
    }
    let mut s = crate::settings::Settings::load();
    if release().is_ok() {
        s.kill_switch_engaged = false;
        s.save();
    }
}
