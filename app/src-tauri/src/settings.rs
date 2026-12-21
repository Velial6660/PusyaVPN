//! Persistent settings in %APPDATA%\PusyaVPN\settings.json.
//! The access key is encrypted with Windows DPAPI (bound to the user account).

use crate::sys;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedKey {
    pub id: u64,
    pub token_enc: String,
    pub key_page_enc: String,
    pub key_page_revision: u64,
    pub server: String,
    pub resolved: std::collections::BTreeMap<String, String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_key_and_link_survive_switching_profiles() {
        let mut settings: Settings = serde_json::from_str(
            r#"{"token_enc":"original","key_page_enc":"linked","key_page_revision":44,"server":"Netherlands","resolved":{"Netherlands":"192.0.2.1"}}"#,
        ).unwrap();
        assert_eq!(settings.active_key_id, 1);
        settings.add_key("second".into());
        assert!(settings.select_key(2));
        assert_eq!(settings.token_enc, "second");
        assert!(settings.key_page_enc.is_empty());
        assert_eq!(settings.server, "auto");
        assert!(settings.resolved.is_empty());
        assert!(settings.select_key(1));
        assert_eq!(settings.token_enc, "original");
        assert_eq!(settings.key_page_enc, "linked");
        assert_eq!(settings.key_page_revision, 44);
        assert_eq!(settings.server, "Netherlands");
        assert_eq!(settings.resolved.get("Netherlands").unwrap(), "192.0.2.1");
        assert!(!settings.select_key(99));
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// DPAPI-encrypted key, base64.
    pub token_enc: String,
    pub key_page_enc: String,
    pub key_page_revision: u64,
    pub active_key_id: u64,
    pub next_key_id: u64,
    pub saved_keys: Vec<SavedKey>,
    pub lang: String,
    pub theme: String,
    /// "auto" or a server name from the key.
    pub server: String,
    pub kill_switch: bool,
    pub ad_block: bool,
    pub split_enabled: bool,
    /// "exclude" | "include"
    pub split_mode: String,
    /// Comma/newline separated. Empty = built-in list of Russian sites.
    pub split_domains: String,
    pub bypass_method: String,
    pub sni: String,
    /// "rolling-tunnel" | "dual-rolling-tunnel" | "triple-rolling-tunnel"
    pub strategy: String,
    pub autostart: bool,
    pub connect_on_start: bool,
    /// Set while firewall kill-switch rules are installed (crash recovery).
    pub kill_switch_engaged: bool,
    /// Last resolved IPs per server name (used when DNS is blocked).
    pub resolved: std::collections::BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            token_enc: String::new(),
            key_page_enc: String::new(),
            key_page_revision: 0,
            active_key_id: 1,
            next_key_id: 2,
            saved_keys: Vec::new(),
            lang: "ru".into(),
            theme: "dark".into(),
            server: "auto".into(),
            kill_switch: false,
            ad_block: true,
            split_enabled: false,
            split_mode: "exclude".into(),
            split_domains: String::new(),
            bypass_method: "obfuscation".into(),
            sni: "github.com".into(),
            strategy: "rolling-tunnel".into(),
            autostart: false,
            connect_on_start: false,
            kill_switch_engaged: false,
            resolved: Default::default(),
        }
    }
}

pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "linux")]
    let base = sys::config_dir();
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("PusyaVPN");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn path() -> PathBuf {
    data_dir().join("settings.json")
}

impl Settings {
    pub fn add_key(&mut self, encrypted: String) {
        let id = self.next_key_id;
        self.next_key_id += 1;
        self.saved_keys.push(SavedKey {
            id,
            token_enc: encrypted,
            key_page_enc: String::new(),
            key_page_revision: 0,
            server: "auto".into(),
            resolved: Default::default(),
        });
    }

    pub fn select_key(&mut self, id: u64) -> bool {
        if self.active_key_id == id { return true; }
        let Some(index) = self.saved_keys.iter().position(|key| key.id == id) else { return false; };
        let next = &mut self.saved_keys[index];
        std::mem::swap(&mut self.active_key_id, &mut next.id);
        std::mem::swap(&mut self.token_enc, &mut next.token_enc);
        std::mem::swap(&mut self.key_page_enc, &mut next.key_page_enc);
        std::mem::swap(&mut self.key_page_revision, &mut next.key_page_revision);
        std::mem::swap(&mut self.server, &mut next.server);
        std::mem::swap(&mut self.resolved, &mut next.resolved);
        true
    }

    pub fn load() -> Self {
        std::fs::read(path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = self.save_checked();
    }

    pub fn save_checked(&self) -> std::io::Result<()> {
        let _guard = WRITE_LOCK
            .lock()
            .map_err(|_| std::io::Error::other("settings write lock poisoned"))?;
        self.write()
    }

    pub fn update<T>(change: impl FnOnce(&mut Self) -> T) -> std::io::Result<T> {
        let _guard = WRITE_LOCK
            .lock()
            .map_err(|_| std::io::Error::other("settings write lock poisoned"))?;
        let mut settings = Self::load();
        let previous = settings.clone();
        let result = change(&mut settings);
        if settings != previous {
            settings.write()?;
        }
        Ok(result)
    }

    fn write(&self) -> std::io::Result<()> {
        let json = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        let destination = path();
        let tmp = destination.with_extension("tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(tmp, destination)
    }

    pub fn token(&self) -> Option<String> {
        Self::unprotect(&self.token_enc)
    }

    pub fn unprotect(value: &str) -> Option<String> {
        if value.is_empty() {
            return None;
        }
        use base64::Engine;
        let enc = base64::engine::general_purpose::STANDARD
            .decode(value)
            .ok()?;
        let plain = sys::dpapi_unprotect(&enc)?;
        String::from_utf8(plain).ok()
    }

    pub fn protect(value: &str) -> Option<String> {
        use base64::Engine;
        sys::dpapi_protect(value.as_bytes())
            .map(|b| base64::engine::general_purpose::STANDARD.encode(b))
    }
}
