//! Parsing of FPTN access keys ("fptn:<base64 json>" and "fptnb:<base64 brotli json>").

use base64::Engine;
use serde::{Deserialize, Serialize};
use std::io::Read;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub host: String,
    pub port: u16,
    #[serde(default)]
    pub md5_fingerprint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Token {
    #[serde(default)]
    pub version: i64,
    #[serde(default)]
    pub service_name: String,
    pub username: String,
    pub password: String,
    pub servers: Vec<Server>,
    /// Any other fields are kept so the key can be re-encoded without losses.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn decode_b64(s: &str) -> Option<Vec<u8>> {
    use base64::engine::general_purpose::{STANDARD_NO_PAD, URL_SAFE_NO_PAD};
    STANDARD_NO_PAD
        .decode(s)
        .or_else(|_| URL_SAFE_NO_PAD.decode(s))
        .ok()
}

/// Normalises a key the same way the FPTN core does.
pub fn sanitize(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
}

pub fn parse(raw: &str) -> Result<Token, String> {
    let s = sanitize(raw);
    let lower = s.to_ascii_lowercase();
    let (compressed, body) = if let Some(rest) = strip(&s, &lower, &["fptnb://", "fptnb//", "fptnb:"]) {
        (true, rest)
    } else if let Some(rest) = strip(&s, &lower, &["fptn://", "fptn:"]) {
        (false, rest)
    } else {
        return Err("format".into());
    };
    let body = body.trim_end_matches('=');
    let mut bytes = decode_b64(body).ok_or("format")?;
    if compressed {
        let mut out = Vec::new();
        brotli::Decompressor::new(&bytes[..], 4096)
            .read_to_end(&mut out)
            .map_err(|_| "format")?;
        bytes = out;
    }
    let token: Token = serde_json::from_slice(&bytes).map_err(|_| "format")?;
    if token.servers.is_empty() {
        return Err("empty".into());
    }
    Ok(token)
}

fn strip<'a>(s: &'a str, lower: &str, prefixes: &[&str]) -> Option<&'a str> {
    prefixes
        .iter()
        .find(|p| lower.starts_with(*p))
        .map(|p| &s[p.len()..])
}

/// Re-encodes a token as "fptn:<base64 json>". Used to hand the core a key
/// whose host names were replaced with already resolved IP addresses
/// (needed while the kill switch blocks ordinary DNS).
pub fn encode(token: &Token) -> String {
    use base64::engine::general_purpose::STANDARD_NO_PAD;
    let json = serde_json::to_vec(token).unwrap_or_default();
    format!("fptn:{}", STANDARD_NO_PAD.encode(json))
}

pub fn mask(raw: &str) -> String {
    let s = sanitize(raw);
    let head: String = s.chars().take(14).collect();
    format!("{head}…••••")
}

#[cfg(test)]
mod tests {
    use super::*;
    const JSON: &str = r#"{"version":1,"service_name":"PusyaVPN","username":"u","password":"p","servers":[{"name":"NL-1","host":"nl.example.com","port":443,"md5_fingerprint":"abc"}]}"#;

    #[test]
    fn plain_key_round_trip() {
        use base64::Engine;
        let raw = format!("fptn:{}", base64::engine::general_purpose::STANDARD.encode(JSON));
        let t = parse(&format!("  {raw}\n")).unwrap();
        assert_eq!(t.servers[0].name, "NL-1");
        assert_eq!(t.servers[0].port, 443);
        let again = parse(&encode(&t)).unwrap();
        assert_eq!(again.username, "u");
    }

    #[test]
    fn brotli_key() {
        use base64::Engine;
        let mut out = Vec::new();
        {
            let mut w = brotli::CompressorWriter::new(&mut out, 4096, 9, 22);
            std::io::Write::write_all(&mut w, JSON.as_bytes()).unwrap();
        }
        let raw = format!("fptnb:{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(out));
        assert_eq!(parse(&raw).unwrap().servers.len(), 1);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse("hello").is_err());
        assert!(parse("fptn:!!!").is_err());
    }
}
