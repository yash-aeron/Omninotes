use std::net::{IpAddr, Ipv4Addr, ToSocketAddrs};

use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

pub const MAX_BACKUP_BYTES: usize = 512 * 1024 * 1024;
pub const MAX_PDF_BYTES: usize = 512 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: usize = 15 * 1024 * 1024;
pub const MAX_PDF_PAGES: usize = 5_000;
pub const MAX_WEB_FETCH_BYTES: usize = 256 * 1024;
pub const MAX_MCP_RESPONSE_BYTES: usize = 1024 * 1024;
pub const MAX_OLLAMA_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_RASTER_DIM: u32 = 4096;
pub const MAX_MATH_EXPR_LEN: usize = 1024;
pub const MAX_MATH_DEPTH: usize = 64;

const PBKDF_ITERATIONS: usize = 100_000;

fn is_forbidden_ipv4(ip: Ipv4Addr) -> bool {
    let oct = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_unspecified()
        || ip.is_documentation()
        // CGNAT 100.64.0.0/10
        || (oct[0] == 100 && (oct[1] & 0b1100_0000) == 64)
        // Benchmarking 198.18.0.0/15
        || (oct[0] == 198 && (oct[1] == 18 || oct[1] == 19))
        // 0.0.0.0/8 "this network"
        || oct[0] == 0
}

fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_ipv4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_forbidden_ipv4(mapped);
            }
            let seg = v6.segments();
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                // Unique local fc00::/7
                || (seg[0] & 0xfe00) == 0xfc00
                // Link-local fe80::/10
                || (seg[0] & 0xffc0) == 0xfe80
        }
    }
}

/// Validates that a URL targets a public HTTP(S) host (no SSRF into loopback, RFC1918, or IMDS).
pub fn validate_public_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid URL: {e}"))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => return Err(format!("Unsupported URL scheme '{other}' (only http/https allowed)")),
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| "URL must contain a host".to_string())?;
    let host_lower = host.trim_matches(['[', ']']).to_lowercase();
    if host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower.ends_with(".local")
        || host_lower.ends_with(".internal")
    {
        return Err(format!("Blocked internal/local host '{host}'"));
    }

    if let Ok(ip) = host_lower.parse::<IpAddr>() {
        if is_forbidden_ip(ip) {
            return Err(format!("Blocked non-public IP address '{ip}'"));
        }
        return Ok(parsed);
    }

    let port = parsed.port_or_known_default().unwrap_or(80);
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("DNS resolution failed for '{host}': {e}"))?;
    let mut count = 0usize;
    for addr in addrs {
        count += 1;
        if is_forbidden_ip(addr.ip()) {
            return Err(format!("Blocked resolved non-public IP '{}'", addr.ip()));
        }
    }
    if count == 0 {
        return Err(format!("No DNS records resolved for '{host}'"));
    }
    Ok(parsed)
}

pub fn is_loopback_host_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw.trim()) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    let Some(host) = parsed.host_str() else {
        return false;
    };
    let h = host.trim_matches(['[', ']']).to_lowercase();
    if h == "localhost" {
        return true;
    }
    h.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Validates Ollama host URL. Remote hosts are blocked unless explicitly opted in.
pub fn validate_ollama_host(raw: &str, allow_remote: bool) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid Ollama URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Ollama URL must use http:// or https://".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("Ollama URL is missing a host".to_string());
    }
    if !allow_remote && !is_loopback_host_url(trimmed) {
        return Err(
            "Remote Ollama hosts are blocked by default. Enable 'Allow remote Ollama' in AI Brain or use http://localhost:11434."
                .to_string(),
        );
    }
    Ok(trimmed.to_string())
}

pub fn validate_mcp_endpoint(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid MCP endpoint URL: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("MCP endpoint must use http:// or https://".to_string());
    }
    if parsed.host_str().is_none() {
        return Err("MCP endpoint is missing a host".to_string());
    }
    Ok(trimmed.to_string())
}

/// Read at most `max_bytes` from an HTTP response body to prevent memory exhaustion.
pub fn read_bounded_bytes<R: std::io::Read>(mut reader: R, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut buf = Vec::with_capacity(max_bytes.min(64 * 1024));
    let mut chunk = [0_u8; 8192];
    loop {
        let n = reader
            .read(&mut chunk)
            .map_err(|e| format!("Network read error: {e}"))?;
        if n == 0 {
            break;
        }
        if buf.len().saturating_add(n) > max_bytes {
            return Err(format!(
                "Response exceeded maximum allowed size ({} bytes)",
                max_bytes
            ));
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Ok(buf)
}

/// Sanitize a filename to prevent directory traversal, reserved Windows device names, and invalid chars.
pub fn sanitize_filename(raw: &str) -> String {
    let base = raw
        .trim()
        .replace(['/', '\\'], "_")
        .replace("..", "_");
    let mut cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_control()
                || c.is_whitespace()
                || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    cleaned = cleaned.trim_matches(['.', '_']).to_string();
    if cleaned.is_empty() {
        return "untitled".to_string();
    }
    let upper = cleaned.to_uppercase();
    let stem = upper.split('.').next().unwrap_or(&upper);
    let is_reserved = matches!(
        stem,
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if is_reserved {
        format!("note_{cleaned}")
    } else {
        cleaned.chars().take(100).collect()
    }
}

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn from_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    let bytes = hex.as_bytes();
    for pair in bytes.chunks(2) {
        let s = std::str::from_utf8(pair).ok()?;
        let val = u8::from_str_radix(s, 16).ok()?;
        out.push(val);
    }
    Some(out)
}

fn derive_iterated_hash(password: &str, salt: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(password.as_bytes());
    let mut digest: [u8; 32] = hasher.finalize().into();
    for _ in 1..PBKDF_ITERATIONS {
        let mut h = Sha256::new();
        h.update(digest);
        h.update(salt);
        digest = h.finalize().into();
    }
    digest
}

pub fn hash_password(password: &str) -> String {
    let salt = *Uuid::new_v4().as_bytes();
    let hash = derive_iterated_hash(password, &salt);
    format!("v1${}${}", to_hex(&salt), to_hex(&hash))
}

pub fn verify_password(password: &str, stored: &str) -> bool {
    let mut parts = stored.split('$');
    let Some("v1") = parts.next() else {
        return false;
    };
    let Some(salt_hex) = parts.next() else {
        return false;
    };
    let Some(hash_hex) = parts.next() else {
        return false;
    };
    if parts.next().is_some() {
        return false;
    }
    let (Some(salt), Some(expected)) = (from_hex(salt_hex), from_hex(hash_hex)) else {
        return false;
    };
    if expected.len() != 32 {
        return false;
    }
    let actual = derive_iterated_hash(password, &salt);
    // Constant-time comparison
    let mut diff = 0_u8;
    for (a, b) in actual.iter().zip(expected.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_ssrf_private_and_imds_urls() {
        for bad in [
            "http://127.0.0.1:8080/",
            "http://localhost:11434/api/tags",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/",
            "http://192.168.1.10/",
            "http://172.16.0.5/",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "file:///etc/passwd",
            "ftp://example.com/file",
        ] {
            assert!(
                validate_public_url(bad).is_err(),
                "expected '{bad}' to be rejected"
            );
        }
    }

    #[test]
    fn ollama_host_requires_opt_in_for_remote() {
        assert!(validate_ollama_host("http://localhost:11434", false).is_ok());
        assert!(validate_ollama_host("http://127.0.0.1:11434", false).is_ok());
        assert!(validate_ollama_host("https://evil.example.com", false).is_err());
        assert!(validate_ollama_host("https://ollama.my-lan.example", true).is_ok());
    }

    #[test]
    fn sanitizes_filenames_and_reserved_names() {
        assert_eq!(sanitize_filename("../../evil<script>"), "evil_script");
        assert_eq!(sanitize_filename("CON"), "note_CON");
        assert_eq!(sanitize_filename("   "), "untitled");
        assert_eq!(sanitize_filename("Physics 101: Notes?"), "Physics_101__Notes");
    }

    #[test]
    fn password_hash_and_verify_round_trip() {
        let h1 = hash_password("correct-horse-battery");
        let h2 = hash_password("correct-horse-battery");
        assert_ne!(h1, h2, "salts must be unique");
        assert!(verify_password("correct-horse-battery", &h1));
        assert!(verify_password("correct-horse-battery", &h2));
        assert!(!verify_password("wrong-password", &h1));
        assert!(!verify_password("correct-horse-battery", "malformed"));
    }
}
