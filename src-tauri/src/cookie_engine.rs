use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use rusqlite::Connection;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use base64::prelude::*;
use sha2::{Digest, Sha256};

use crate::app_paths;
use crate::downloader::Downloader;
use crate::models::{BrowserProfile, BrowserType, SiteSession};

type Aes128CbcDec = cbc::Decryptor<aes::Aes128>;

#[derive(Debug, Default)]
pub struct CookieExtractionOutput {
    pub cookies: Vec<DecryptedCookie>,
    pub v20_hosts: Vec<String>,
    pub v20_cookie_names: Vec<(String, String)>,
    pub db_locked_by_browser: bool,
}

enum ChromiumKey {
    #[allow(dead_code)]
    Aes128Cbc([u8; 16]),
    #[cfg(target_os = "windows")]
    Aes256Gcm([u8; 32]),
}

static INSTAGRAM_CACHE: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

pub struct CookieEngine;

#[derive(Debug, Clone)]
pub struct DecryptedCookie {
    pub host: String,
    pub name: String,
    pub value: String,
    pub path: String,
    pub expires_utc: i64,
    pub is_secure: bool,
    #[allow(dead_code)]
    pub is_httponly: bool,
}

impl CookieEngine {
    /// Inspects a browser profile for sessions on supported platforms
    pub fn inspect_profile_sessions(profile: &BrowserProfile) -> HashMap<String, SiteSession> {
        let mut results = HashMap::new();

        let sites = vec![
            ("instagram", "Instagram", vec![".instagram.com", "instagram.com"]),
            ("twitter", "X / Twitter", vec![".twitter.com", ".x.com", "twitter.com", "x.com"]),
            ("reddit", "Reddit", vec![".reddit.com", "reddit.com"]),
            ("youtube", "YouTube", vec![".youtube.com", ".google.com", "youtube.com"]),
            ("tiktok", "TikTok", vec![".tiktok.com", "tiktok.com"]),
        ];

        // Target only supported social domains in SQL query to ensure instantaneous (<10ms) scanning
        let extraction = Self::extract_cookies_with_meta(profile, Some("TARGETED_SOCIAL")).unwrap_or_default();
        let cookies = extraction.cookies;
        let v20_hosts = extraction.v20_hosts;
        let v20_cookie_names = extraction.v20_cookie_names;
        let db_locked = extraction.db_locked_by_browser;

        let profile_dir = Path::new(&profile.data_dir).join(&profile.profile_dir_name);

        for (site_id, site_name, domains) in sites {
            let matching_cookies: Vec<&DecryptedCookie> = cookies
                .iter()
                .filter(|c| domains.iter().any(|d| c.host.ends_with(d)))
                .collect();

            let cookie_count = matching_cookies.len();
            let mut has_session = false;
            let mut account_id = None;
            let mut account_handle = None;

            match site_id {
                "instagram" => {
                    let has_sessionid = matching_cookies.iter().any(|c| c.name == "sessionid" && !c.value.is_empty());
                    if let Some(ds_user) = matching_cookies.iter().find(|c| c.name == "ds_user_id") {
                        let uid = ds_user.value.clone();
                        account_id = Some(uid.clone());
                        if has_sessionid {
                            account_handle = Self::extract_instagram_username(&matching_cookies, &uid);
                        }
                    }
                    has_session = has_sessionid;
                }
                "twitter" => {
                    let has_auth = matching_cookies.iter().any(|c| c.name == "auth_token" && !c.value.is_empty());
                    if let Some(twid) = matching_cookies.iter().find(|c| c.name == "twid") {
                        let clean = twid.value.replace("u%3D", "").replace("u=", "");
                        account_id = Some(clean.clone());
                        account_handle = Self::extract_twitter_screen_name(&profile_dir, &clean);
                    }
                    has_session = has_auth;
                }
                "reddit" => {
                    let has_reddit_session = matching_cookies.iter().any(|c| (c.name == "reddit_session" || c.name == "token" || c.name == "token_v2") && !c.value.is_empty());
                    has_session = has_reddit_session;
                    if has_session {
                        let mut user_id: Option<String> = None;
                        for c in &matching_cookies {
                            if c.name == "token_v2" || c.name == "reddit_session" {
                                if let Some(uid) = Self::extract_jwt_field(&c.value, "lid")
                                    .or_else(|| Self::extract_jwt_field(&c.value, "sub"))
                                    .or_else(|| Self::extract_jwt_field(&c.value, "aid"))
                                {
                                    if uid.starts_with("t2_") {
                                        user_id = Some(uid);
                                        break;
                                    }
                                }
                            }
                        }
                        account_handle = Self::extract_reddit_username(&profile_dir, user_id.as_deref());
                        account_id = user_id;
                    }
                }
                "youtube" => {
                    let has_google_session = matching_cookies.iter().any(|c| (c.name == "SID" || c.name == "SSID" || c.name == "__Secure-3PSID" || c.name == "LOGIN_INFO") && !c.value.is_empty());
                    has_session = has_google_session;
                    if has_session {
                        account_handle = profile.user_name.clone().or_else(|| Some(profile.display_name.clone()));
                    }
                }
                "tiktok" => {
                    let has_tiktok = matching_cookies.iter().any(|c| (c.name == "sessionid" || c.name == "sessionid_ss") && !c.value.is_empty());
                    has_session = has_tiktok;
                }
                _ => {}
            }

            let v20_for_site: Vec<&(String, String)> = v20_cookie_names
                .iter()
                .filter(|(h, _)| domains.iter().any(|d| h.ends_with(d)))
                .collect();
            let v20_cookie_count = v20_for_site.len();
            let _has_v20_for_site = v20_hosts.iter().any(|h| domains.iter().any(|d| h.ends_with(d)));

            let v20_session_detected = match site_id {
                "instagram" => v20_for_site.iter().any(|(_, n)| n == "sessionid"),
                "twitter" => v20_for_site.iter().any(|(_, n)| n == "auth_token"),
                "reddit" => v20_for_site.iter().any(|(_, n)| n == "reddit_session" || n == "token" || n == "token_v2"),
                "youtube" => v20_for_site.iter().any(|(_, n)| n == "SID" || n == "SSID" || n == "__Secure-3PSID"),
                "tiktok" => v20_for_site.iter().any(|(_, n)| n == "sessionid" || n == "sessionid_ss"),
                _ => false,
            };

            if !has_session && v20_session_detected && account_handle.is_none() {
                account_handle = profile.user_name.clone();
            }

            results.insert(
                site_id.to_string(),
                SiteSession {
                    site_id: site_id.to_string(),
                    site_name: site_name.to_string(),
                    has_session,
                    account_id,
                    account_handle,
                    cookie_count,
                    last_checked: Some(chrono::Utc::now().to_rfc3339()),
                    app_bound_encrypted: v20_session_detected && !has_session,
                    v20_cookie_count,
                    v20_session_detected,
                    db_locked_by_browser: db_locked,
                },
            );
        }

        results
    }

    /// Returns true on Windows when a running Chromium browser holds an exclusive lock on a profile's Cookies DB (`os error 32`).
    pub fn is_profile_db_locked(profile: &BrowserProfile) -> bool {
        #[cfg(target_os = "windows")]
        {
            if profile.browser_type == BrowserType::Firefox {
                return false;
            }
            let db_path = Path::new(&profile.cookies_db_path);
            if !db_path.exists() {
                return false;
            }
            use std::os::windows::fs::OpenOptionsExt;
            const SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
            match fs::OpenOptions::new().read(true).share_mode(SHARE_ALL).open(db_path) {
                Ok(_) => false,
                Err(e) => e.raw_os_error() == Some(32),
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = profile;
            false
        }
    }

    /// Copies a SQLite database (plus optional -wal/-shm companions) cleanly even while the browser holds open handles.
    fn copy_db_locked_safe(src: &Path, dst: &Path) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::fs::OpenOptionsExt;
            const SHARE_ALL: u32 = 0x1 | 0x2 | 0x4; // FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE
            let mut reader = fs::OpenOptions::new()
                .read(true)
                .share_mode(SHARE_ALL)
                .open(src)
                .map_err(|e| format!("Failed to open cookies database {}: {}", src.display(), e))?;
            let mut writer = fs::File::create(dst)
                .map_err(|e| format!("Failed to create temp cookies database {}: {}", dst.display(), e))?;
            std::io::copy(&mut reader, &mut writer)
                .map_err(|e| format!("Failed to copy cookies database: {}", e))?;
            return Ok(());
        }
        #[cfg(not(target_os = "windows"))]
        {
            fs::copy(src, dst)
                .map(|_| ())
                .map_err(|e| format!("Failed to copy cookies database for reading: {}", e))
        }
    }

    /// Extracts and decrypts cookies from a profile's SQLite database
    pub fn extract_cookies(profile: &BrowserProfile, domain_filter: Option<&str>) -> Result<Vec<DecryptedCookie>, String> {
        Self::extract_cookies_with_meta(profile, domain_filter).map(|out| out.cookies)
    }

    /// Extracts cookies along with metadata about any Chrome v20 App-Bound Encrypted entries encountered.
    pub fn extract_cookies_with_meta(
        profile: &BrowserProfile,
        domain_filter: Option<&str>,
    ) -> Result<CookieExtractionOutput, String> {
        let db_path = PathBuf::from(&profile.cookies_db_path);
        if !db_path.exists() {
            return Err(format!("Cookies database not found at {}", db_path.display()));
        }

        // Copy database to a temporary file to avoid locking issues while browser is open
        let temp_dir = std::env::temp_dir();
        let pid = std::process::id();
        let safe_id = profile.id.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
        let temp_db_path = temp_dir.join(format!("omnibolic_ck_{}_{}.db", pid, safe_id));
        if let Err(err_msg) = Self::copy_db_locked_safe(&db_path, &temp_db_path) {
            #[cfg(target_os = "windows")]
            {
                let is_sharing_violation = err_msg.contains("os error 32") || err_msg.contains("being used by another process");
                if is_sharing_violation && profile.browser_type != BrowserType::Firefox {
                    return Ok(CookieExtractionOutput {
                        cookies: Vec::new(),
                        v20_hosts: Vec::new(),
                        v20_cookie_names: Vec::new(),
                        db_locked_by_browser: true,
                    });
                }
            }
            return Err(err_msg);
        }

        // Copy optional WAL/SHM journals if present so recent logins are visible
        let wal_src = PathBuf::from(format!("{}-wal", db_path.display()));
        let shm_src = PathBuf::from(format!("{}-shm", db_path.display()));
        let wal_dst = PathBuf::from(format!("{}-wal", temp_db_path.display()));
        let shm_dst = PathBuf::from(format!("{}-shm", temp_db_path.display()));
        if wal_src.exists() {
            let _ = Self::copy_db_locked_safe(&wal_src, &wal_dst);
        }
        if shm_src.exists() {
            let _ = Self::copy_db_locked_safe(&shm_src, &shm_dst);
        }

        let res = match profile.browser_type {
            BrowserType::Firefox => Self::extract_firefox_cookies(&temp_db_path, domain_filter)
                .map(|cookies| CookieExtractionOutput {
                    cookies,
                    v20_hosts: Vec::new(),
                    v20_cookie_names: Vec::new(),
                    db_locked_by_browser: false,
                }),
            _ => {
                let key = Self::get_chromium_encryption_key(profile)?;
                Self::extract_chromium_cookies(&temp_db_path, &key, domain_filter)
            }
        };

        // Clean up temp database and journals
        let _ = fs::remove_file(&temp_db_path);
        let _ = fs::remove_file(&wal_dst);
        let _ = fs::remove_file(&shm_dst);

        res
    }

    /// Validates a user-selected Netscape `cookies.txt` file and copies it into Omnibolic's imported cookies folder.
    pub fn validate_and_save_netscape_file(src_path: &Path, site_id: &str) -> Result<PathBuf, String> {
        let raw = fs::read_to_string(src_path)
            .map_err(|e| format!("Failed to read cookies.txt: {}", e))?;

        let mut valid_lines = Vec::new();
        valid_lines.push("# Netscape HTTP Cookie File".to_string());
        valid_lines.push("# Imported by Omnibolic".to_string());
        valid_lines.push(String::new());

        let mut cookie_count = 0usize;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let cols: Vec<&str> = trimmed.split('\t').collect();
            if cols.len() >= 7 {
                valid_lines.push(trimmed.to_string());
                cookie_count += 1;

                // Mirror x.com <-> twitter.com for Twitter/X
                if cols[0].contains("x.com") {
                    let mut mirrored = cols.clone();
                    let new_host = cols[0].replace("x.com", "twitter.com");
                    mirrored[0] = &new_host;
                    valid_lines.push(mirrored.join("\t"));
                } else if cols[0].contains("twitter.com") {
                    let mut mirrored = cols.clone();
                    let new_host = cols[0].replace("twitter.com", "x.com");
                    mirrored[0] = &new_host;
                    valid_lines.push(mirrored.join("\t"));
                }
            }
        }

        if cookie_count == 0 {
            return Err("No valid Netscape tab-separated cookie entries found in file.".to_string());
        }

        let dest_dir = app_paths::imported_cookies_dir();
        fs::create_dir_all(&dest_dir)
            .map_err(|e| format!("Failed to create imported cookies directory: {}", e))?;
        let dest_path = dest_dir.join(format!("{}.txt", site_id));
        fs::write(&dest_path, valid_lines.join("\n"))
            .map_err(|e| format!("Failed to save imported cookies.txt: {}", e))?;

        Ok(dest_path)
    }

    /// Resolves a temporary Netscape cookie file for a site from either the selected browser profile or an imported `cookies.txt`.
    pub fn resolve_cookie_file_for_site(
        settings: &crate::models::AppSettings,
        all_profiles: &[BrowserProfile],
        site_id: &str,
    ) -> Option<PathBuf> {
        let copy_imported = |imported_path: &str| -> Option<PathBuf> {
            let src = Path::new(imported_path);
            if !src.is_file() {
                return None;
            }
            let temp_file = tempfile::Builder::new()
                .prefix("omnibolic_imp_ck_")
                .suffix(".txt")
                .tempfile()
                .ok()?;
            let path_buf = temp_file.into_temp_path().keep().ok()?;
            fs::copy(src, &path_buf).ok()?;
            Some(path_buf)
        };

        let domain_filter = match site_id {
            "instagram" => Some("instagram.com"),
            "twitter" => Some("x.com"),
            "reddit" => Some("reddit.com"),
            "youtube" => Some("youtube.com"),
            "tiktok" => Some("tiktok.com"),
            _ => None,
        };

        let imported_marker = format!("imported_{}", site_id);
        if let Some(profile_id) = settings.selected_profiles.get(site_id) {
            if profile_id == &imported_marker {
                if let Some(imp) = settings.imported_cookie_files.get(site_id) {
                    if let Some(path) = copy_imported(imp) {
                        return Some(path);
                    }
                }
            } else if let Some(profile) = all_profiles.iter().find(|p| &p.id == profile_id) {
                if let Ok(c_path) = Self::export_netscape_cookie_file(profile, domain_filter) {
                    return Some(c_path);
                }
            }
        }

        // Fall back to imported cookies.txt if present
        if let Some(imp) = settings.imported_cookie_files.get(site_id) {
            if let Some(path) = copy_imported(imp) {
                return Some(path);
            }
        }

        // Auto-select the best unlocked browser profile with a live session (matches Cookie Matrix display)
        // when the user has not explicitly clicked the profile dropdown yet or the saved profile is locked/v20.
        if site_id != "generic" {
            for profile in all_profiles {
                if Self::is_profile_db_locked(profile) {
                    continue;
                }
                let sessions = Self::inspect_profile_sessions(profile);
                if let Some(session) = sessions.get(site_id) {
                    if session.has_session {
                        if let Ok(c_path) = Self::export_netscape_cookie_file(profile, domain_filter) {
                            return Some(c_path);
                        }
                    }
                }
            }
        }

        None
    }

    /// Counts non-comment cookie rows in an imported Netscape `cookies.txt` file.
    pub fn count_netscape_cookies(path: &Path) -> usize {
        let Ok(raw) = fs::read_to_string(path) else {
            return 0;
        };
        raw.lines()
            .filter(|l| {
                let t = l.trim();
                !t.is_empty() && !t.starts_with('#') && t.split('\t').count() >= 7
            })
            .count()
    }

    /// Exports cookies for a profile to standard Netscape cookie file format,
    /// returning the path to the temporary cookie file.
    pub fn export_netscape_cookie_file(profile: &BrowserProfile, domain_filter: Option<&str>) -> Result<PathBuf, String> {
        let cookies = Self::extract_cookies(profile, domain_filter)?;
        if cookies.is_empty() {
            return Err(format!("No cookies found for profile {}", profile.display_name));
        }

        let temp_file = tempfile::Builder::new()
            .prefix("omnibolic_netscape_")
            .suffix(".txt")
            .tempfile()
            .map_err(|e| format!("Failed to create temp cookie file: {}", e))?;

        let temp_path = temp_file.into_temp_path();
        let path_buf = temp_path.keep().map_err(|e| format!("Failed to persist temp file: {}", e))?;

        let mut lines = Vec::new();
        lines.push("# Netscape HTTP Cookie File".to_string());
        lines.push("# Created by Omnibolic".to_string());
        lines.push("".to_string());

        for c in cookies {
            // Netscape format: domain, flag (TRUE/FALSE if domain begins with dot), path, secure, expiry, name, value
            let domain_flag = if c.host.starts_with('.') { "TRUE" } else { "FALSE" };
            let secure_flag = if c.is_secure { "TRUE" } else { "FALSE" };
            let expiry = if c.expires_utc > 0 { c.expires_utc } else { 2147483647 };

            lines.push(format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                c.host, domain_flag, c.path, secure_flag, expiry, c.name, c.value
            ));

            // Cross-mirror x.com <-> twitter.com so scrapers querying either host recognize the authenticated session
            if c.host.contains("x.com") {
                let mirrored_host = c.host.replace("x.com", "twitter.com");
                let m_flag = if mirrored_host.starts_with('.') { "TRUE" } else { "FALSE" };
                lines.push(format!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    mirrored_host, m_flag, c.path, secure_flag, expiry, c.name, c.value
                ));
            } else if c.host.contains("twitter.com") {
                let mirrored_host = c.host.replace("twitter.com", "x.com");
                let m_flag = if mirrored_host.starts_with('.') { "TRUE" } else { "FALSE" };
                lines.push(format!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    mirrored_host, m_flag, c.path, secure_flag, expiry, c.name, c.value
                ));
            }
        }

        fs::write(&path_buf, lines.join("\n"))
            .map_err(|e| format!("Failed to write Netscape cookies: {}", e))?;

        Ok(path_buf)
    }

    /// Decrypts Chromium SQLite cookies database
    fn extract_chromium_cookies(
        db_path: &Path,
        key: &ChromiumKey,
        domain_filter: Option<&str>,
    ) -> Result<CookieExtractionOutput, String> {
        let conn = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| format!("Failed to open SQLite database: {}", e))?;

        let query = if let Some(domain) = domain_filter {
            if domain == "TARGETED_SOCIAL" {
                "SELECT host_key, name, path, encrypted_value, expires_utc, is_secure, is_httponly FROM cookies WHERE host_key LIKE '%instagram%' OR host_key LIKE '%twitter%' OR host_key LIKE '%x.com%' OR host_key LIKE '%reddit%' OR host_key LIKE '%youtube%' OR host_key LIKE '%google.com%' OR host_key LIKE '%tiktok%'".to_string()
            } else if domain.contains("twitter") || domain.contains("x.com") {
                "SELECT host_key, name, path, encrypted_value, expires_utc, is_secure, is_httponly FROM cookies WHERE host_key LIKE '%twitter%' OR host_key LIKE '%x.com%'".to_string()
            } else if domain.contains("youtube") {
                "SELECT host_key, name, path, encrypted_value, expires_utc, is_secure, is_httponly FROM cookies WHERE host_key LIKE '%youtube%' OR host_key LIKE '%google.com%'".to_string()
            } else {
                format!(
                    "SELECT host_key, name, path, encrypted_value, expires_utc, is_secure, is_httponly FROM cookies WHERE host_key LIKE '%{}%'",
                    domain
                )
            }
        } else {
            "SELECT host_key, name, path, encrypted_value, expires_utc, is_secure, is_httponly FROM cookies".to_string()
        };

        let mut stmt = conn.prepare(&query).map_err(|e| format!("SQLite prepare error: {}", e))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Vec<u8>>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i32>(5)? != 0,
                    row.get::<_, i32>(6)? != 0,
                ))
            })
            .map_err(|e| format!("Query error: {}", e))?;

        let mut decrypted_cookies = Vec::new();
        let mut v20_hosts = Vec::new();
        let mut v20_cookie_names = Vec::new();
        let iv = [0x20u8; 16]; // 16 spaces for macOS/Linux CBC
        let now_unix = chrono::Utc::now().timestamp();

        for item in rows.flatten() {
            let (host, name, path, enc_value, expires_micro, is_secure, is_httponly) = item;

            if enc_value.is_empty() {
                continue;
            }

            // Chromium stores Unix timestamp in microseconds since Jan 1 1601 (Windows epoch) or standard Unix microseconds
            // Convert to Unix seconds (0 means session cookie valid until browser closes)
            let expires_utc = if expires_micro > 11644473600000000 {
                (expires_micro - 11644473600000000) / 1_000_000
            } else if expires_micro > 0 {
                expires_micro / 1_000_000
            } else {
                0
            };

            // Skip expired persistent cookies so stale logins (e.g. old Instagram/YouTube tokens) are not reported
            if expires_utc > 0 && expires_utc <= now_unix {
                continue;
            }

            if enc_value.starts_with(b"v20") {
                if !v20_hosts.contains(&host) {
                    v20_hosts.push(host.clone());
                }
                v20_cookie_names.push((host, name));
                continue;
            }

            let decrypted_opt = match key {
                ChromiumKey::Aes128Cbc(aes_key) => {
                    Self::decrypt_chromium_value(&enc_value, aes_key, &iv)
                }
                #[cfg(target_os = "windows")]
                ChromiumKey::Aes256Gcm(gcm_key) => {
                    Self::decrypt_chromium_v10_gcm(&enc_value, gcm_key, &host)
                }
            };

            if let Some(decrypted_str) = decrypted_opt {
                decrypted_cookies.push(DecryptedCookie {
                    host,
                    name,
                    value: decrypted_str,
                    path,
                    expires_utc,
                    is_secure,
                    is_httponly,
                });
            }
        }

        Ok(CookieExtractionOutput {
            cookies: decrypted_cookies,
            v20_hosts,
            v20_cookie_names,
            db_locked_by_browser: false,
        })
    }

    /// Strips Chromium M124+ 32-byte SHA-256(host_key) binding prefix if present, returning valid UTF-8.
    pub fn strip_chromium_host_prefix(plaintext: &[u8], host: &str) -> Option<String> {
        if plaintext.len() >= 32 {
            let expected_hash = Sha256::digest(host.as_bytes());
            if plaintext[..32] == expected_hash[..] {
                return std::str::from_utf8(&plaintext[32..]).ok().map(|s| s.to_string());
            }
            if let Ok(full) = std::str::from_utf8(plaintext) {
                return Some(full.to_string());
            }
            if let Ok(suffix) = std::str::from_utf8(&plaintext[32..]) {
                return Some(suffix.to_string());
            }
            return None;
        }
        std::str::from_utf8(plaintext).ok().map(|s| s.to_string())
    }

    /// Decrypts a single Windows Chromium `v10`/`v11` AES-256-GCM encrypted cookie value.
    #[cfg(any(target_os = "windows", test))]
    pub fn decrypt_chromium_v10_gcm(enc_value: &[u8], key: &[u8; 32], host: &str) -> Option<String> {
        use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit};

        if enc_value.len() < 3 {
            return std::str::from_utf8(enc_value).ok().map(|s| s.to_string());
        }
        let prefix = &enc_value[0..3];
        if prefix != b"v10" && prefix != b"v11" {
            if prefix == b"v20" {
                return None;
            }
            return std::str::from_utf8(enc_value).ok().map(|s| s.to_string());
        }

        // 3-byte prefix + 12-byte nonce + >=16-byte ciphertext/tag
        if enc_value.len() < 3 + 12 + 16 {
            return None;
        }

        let nonce_bytes: [u8; 12] = enc_value[3..15].try_into().ok()?;
        let ciphertext = &enc_value[15..];

        let cipher = Aes256Gcm::new(key.into());
        let plaintext = cipher.decrypt((&nonce_bytes).into(), ciphertext).ok()?;
        Self::strip_chromium_host_prefix(&plaintext, host)
    }

    /// Decrypts a single Chromium AES-128-CBC encrypted cookie value
    fn decrypt_chromium_value(enc_value: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> Option<String> {
        // Must start with "v10" or "v11"
        if enc_value.len() < 3 || &enc_value[0..3] != b"v10" {
            // Could be plaintext in older or unencrypted databases
            if let Ok(s) = std::str::from_utf8(enc_value) {
                return Some(s.to_string());
            }
            return None;
        }

        let ciphertext = &enc_value[3..];
        if ciphertext.len() % 16 != 0 || ciphertext.is_empty() {
            return None;
        }

        let mut buffer = ciphertext.to_vec();
        let mut decryptor = Aes128CbcDec::new(key.into(), iv.into());

        // Decrypt blocks in place
        for chunk in buffer.chunks_exact_mut(16) {
            if let Ok(block) = <&mut [u8; 16]>::try_from(chunk) {
                decryptor.decrypt_block(block.into());
            }
        }

        // Apply PKCS7 unpadding
        if let Some(&pad) = buffer.last() {
            let pad = pad as usize;
            if pad >= 1 && pad <= 16 && buffer.len() >= pad {
                buffer.truncate(buffer.len() - pad);
            }
        }

        // Modern Chromium (M124+) prepends a 32-byte header/SHA256 signature
        if buffer.len() >= 32 {
            if let Ok(valid_utf8) = std::str::from_utf8(&buffer[32..]) {
                // If the substring after 32 bytes is clean ASCII/UTF-8 text, return it
                return Some(valid_utf8.to_string());
            }
        }

        // Fallback to full buffer decode
        std::str::from_utf8(&buffer).ok().map(|s| s.to_string())
    }

    /// Reads cookies from Firefox unencrypted `cookies.sqlite`
    fn extract_firefox_cookies(db_path: &Path, domain_filter: Option<&str>) -> Result<Vec<DecryptedCookie>, String> {
        let conn = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| format!("Failed to open Firefox SQLite database: {}", e))?;

        let query = if let Some(domain) = domain_filter {
            if domain == "TARGETED_SOCIAL" {
                "SELECT host, name, path, value, expiry, isSecure, isHttpOnly FROM moz_cookies WHERE host LIKE '%instagram%' OR host LIKE '%twitter%' OR host LIKE '%x.com%' OR host LIKE '%reddit%' OR host LIKE '%youtube%' OR host LIKE '%google.com%' OR host LIKE '%tiktok%'".to_string()
            } else if domain.contains("twitter") || domain.contains("x.com") {
                "SELECT host, name, path, value, expiry, isSecure, isHttpOnly FROM moz_cookies WHERE host LIKE '%twitter%' OR host LIKE '%x.com%'".to_string()
            } else if domain.contains("youtube") {
                "SELECT host, name, path, value, expiry, isSecure, isHttpOnly FROM moz_cookies WHERE host LIKE '%youtube%' OR host LIKE '%google.com%'".to_string()
            } else {
                format!(
                    "SELECT host, name, path, value, expiry, isSecure, isHttpOnly FROM moz_cookies WHERE host LIKE '%{}%'",
                    domain
                )
            }
        } else {
            "SELECT host, name, path, value, expiry, isSecure, isHttpOnly FROM moz_cookies".to_string()
        };

        let mut stmt = conn.prepare(&query).map_err(|e| format!("SQLite prepare error: {}", e))?;
        let rows = stmt
            .query_map([], |row| {
                let raw_expiry: i64 = row.get(4)?;
                // Modern Firefox stores expiry in milliseconds since Unix epoch (Netscape cookies.txt expects seconds)
                let expires_utc = if raw_expiry > 10_000_000_000 {
                    raw_expiry / 1000
                } else {
                    raw_expiry
                };
                Ok(DecryptedCookie {
                    host: row.get(0)?,
                    name: row.get(1)?,
                    path: row.get(2)?,
                    value: row.get(3)?,
                    expires_utc,
                    is_secure: row.get::<_, i32>(5)? != 0,
                    is_httponly: row.get::<_, i32>(6)? != 0,
                })
            })
            .map_err(|e| format!("Query error: {}", e))?;

        let mut list = Vec::new();
        let now_unix = chrono::Utc::now().timestamp();
        for item in rows.flatten() {
            if item.expires_utc > 0 && item.expires_utc <= now_unix {
                continue;
            }
            list.push(item);
        }

        Ok(list)
    }

    /// Retrieves the Chromium encryption key for the current OS.
    fn get_chromium_encryption_key(profile: &BrowserProfile) -> Result<ChromiumKey, String> {
        #[cfg(target_os = "macos")]
        {
            let (service, account) = match profile.browser_type {
                BrowserType::Chrome => ("Chrome Safe Storage", "Chrome"),
                BrowserType::Brave => ("Brave Safe Storage", "Brave"),
                BrowserType::Edge => ("Microsoft Edge Safe Storage", "Microsoft Edge"),
                BrowserType::Arc => ("Arc Safe Storage", "Arc"),
                BrowserType::Vivaldi => ("Vivaldi Safe Storage", "Vivaldi"),
                BrowserType::Opera => ("Opera Safe Storage", "Opera"),
                BrowserType::OperaGX => ("Opera Safe Storage", "Opera"),
                BrowserType::Chromium | BrowserType::Custom => ("Chromium Safe Storage", "Chromium"),
                BrowserType::Firefox => return Err("Firefox does not use Chromium encryption".to_string()),
            };

            // Query macOS Keychain via /usr/bin/security
            let output = Command::new("/usr/bin/security")
                .args(["find-generic-password", "-w", "-s", service, "-a", account])
                .output()
                .map_err(|e| format!("Failed to query macOS Keychain: {}", e))?;

            if !output.status.success() {
                let err_stderr = String::from_utf8_lossy(&output.stderr);
                // If specific browser safe storage failed, try fallback to Chrome or Chromium
                let fallback = Command::new("/usr/bin/security")
                    .args(["find-generic-password", "-w", "-s", "Chrome Safe Storage", "-a", "Chrome"])
                    .output();
                if let Ok(fallback_out) = fallback {
                    if fallback_out.status.success() {
                        let password = String::from_utf8_lossy(&fallback_out.stdout).trim().to_string();
                        return Self::derive_pbkdf2_key(password.as_bytes()).map(ChromiumKey::Aes128Cbc);
                    }
                }
                return Err(format!("Could not read keychain password for {} (code: {:?}, stderr: {})", service, output.status.code(), err_stderr));
            }

            let password = String::from_utf8_lossy(&output.stdout).trim().to_string();
            Self::derive_pbkdf2_key(password.as_bytes()).map(ChromiumKey::Aes128Cbc)
        }

        #[cfg(target_os = "windows")]
        {
            Self::get_windows_dpapi_chromium_key(Path::new(&profile.data_dir)).map(ChromiumKey::Aes256Gcm)
        }

        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        {
            let _ = profile;
            // On Linux, standard Chromium uses password 'peanuts'
            Self::derive_pbkdf2_key(b"peanuts").map(ChromiumKey::Aes128Cbc)
        }
    }

    #[cfg(target_os = "windows")]
    fn get_windows_dpapi_chromium_key(data_dir: &Path) -> Result<[u8; 32], String> {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{
            CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        };

        let local_state_path = data_dir.join("Local State");
        let content = fs::read_to_string(&local_state_path)
            .map_err(|e| format!("Failed to read Local State at {}: {}", local_state_path.display(), e))?;
        let json: serde_json::Value = serde_json::from_str(&content)
            .map_err(|e| format!("Failed to parse Local State JSON: {}", e))?;

        let b64_key = json["os_crypt"]["encrypted_key"]
            .as_str()
            .ok_or_else(|| "Missing os_crypt.encrypted_key in Local State".to_string())?;

        let raw_key = BASE64_STANDARD
            .decode(b64_key.trim())
            .map_err(|e| format!("Failed to decode Local State encrypted_key: {}", e))?;

        if raw_key.len() <= 5 || &raw_key[..5] != b"DPAPI" {
            return Err("Chromium encrypted_key does not have expected DPAPI prefix".to_string());
        }

        let mut encrypted_slice = raw_key[5..].to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: encrypted_slice.len() as u32,
            pbData: encrypted_slice.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };

        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };

        if ok == 0 || out_blob.pbData.is_null() {
            return Err("Windows DPAPI CryptUnprotectData failed for Chromium master key".to_string());
        }

        let decrypted = unsafe {
            let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec();
            LocalFree(out_blob.pbData as _);
            slice
        };

        if decrypted.len() != 32 {
            return Err(format!(
                "Expected 32-byte AES-256-GCM key from DPAPI, got {} bytes",
                decrypted.len()
            ));
        }

        let mut key = [0u8; 32];
        key.copy_from_slice(&decrypted);
        Ok(key)
    }

    #[cfg(target_os = "windows")]
    pub fn profile_has_app_bound_key(data_dir: &Path) -> bool {
        let Ok(content) = fs::read_to_string(data_dir.join("Local State")) else {
            return false;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) else {
            return false;
        };
        json["os_crypt"]["app_bound_encrypted_key"].as_str().is_some()
    }

    #[cfg(not(target_os = "windows"))]
    fn derive_pbkdf2_key(password: &[u8]) -> Result<[u8; 16], String> {
        let salt = b"saltysalt";
        let rounds = 1003;
        let mut key = [0u8; 16];

        pbkdf2::pbkdf2_hmac::<sha1::Sha1>(password, salt, rounds, &mut key);
        Ok(key)
    }

    fn get_ig_cache() -> &'static Mutex<HashMap<String, String>> {
        INSTAGRAM_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
    }

    fn extract_instagram_username(
        cookies: &[&DecryptedCookie],
        ds_user_id: &str,
    ) -> Option<String> {
        if let Ok(cache) = Self::get_ig_cache().lock() {
            if let Some(cached) = cache.get(ds_user_id) {
                return Some(cached.clone());
            }
        }

        let cookie_header = cookies
            .iter()
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<String>>()
            .join("; ");

        let csrf = cookies
            .iter()
            .find(|c| c.name == "csrftoken")
            .map(|c| c.value.as_str())
            .unwrap_or("");

        let mut cmd = Command::new("curl");
        Downloader::apply_no_window_std(&mut cmd);
        let output = cmd
            .args([
                "-s",
                "-m", "3",
                "https://www.instagram.com/api/v1/accounts/edit/web_form_data/",
                "-H", &format!("Cookie: {}", cookie_header),
                "-H", "X-IG-App-ID: 936619743392459",
                "-H", &format!("X-CSRFToken: {}", csrf),
                "-H", "User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36",
            ])
            .output()
            .ok()?;

        if output.status.success() {
            if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&output.stdout) {
                if let Some(username) = val
                    .get("form_data")
                    .and_then(|f| f.get("username"))
                    .and_then(|u| u.as_str())
                {
                    let u_str = username.to_string();
                    if let Ok(mut cache) = Self::get_ig_cache().lock() {
                        cache.insert(ds_user_id.to_string(), u_str.clone());
                    }
                    return Some(u_str);
                }
            }
        }

        None
    }

    fn extract_twitter_screen_name(profile_dir: &Path, twid_clean: &str) -> Option<String> {
        let fs_dir = profile_dir.join("File System");
        if fs_dir.exists() {
            if let Ok(uid_int) = twid_clean.parse::<i64>() {
                if let Some(name) = Self::search_twitter_sqlite_db(&fs_dir, uid_int) {
                    return Some(name);
                }
            }
        }

        // Fallback: search Local Storage leveldb
        let ls_dir = profile_dir.join("Local Storage").join("leveldb");
        if ls_dir.exists() {
            if let Ok(entries) = fs::read_dir(&ls_dir) {
                if let Ok(re) = regex::bytes::Regex::new(r#""screen_name"\s*:\s*"([a-zA-Z0-9_]{1,25})""#) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
                        if ext == "ldb" || ext == "log" {
                            if let Ok(data) = fs::read(&p) {
                                if let Some(caps) = re.captures(&data) {
                                    if let Some(m) = caps.get(1) {
                                        return Some(String::from_utf8_lossy(m.as_bytes()).to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        None
    }

    fn search_twitter_sqlite_db(dir: &Path, uid: i64) -> Option<String> {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if let Some(found) = Self::search_twitter_sqlite_db(&path, uid) {
                        return Some(found);
                    }
                } else if path.is_file() {
                    if let Ok(metadata) = path.metadata() {
                        if metadata.len() > 1024 {
                            if let Ok(conn) = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) {
                                if let Ok(mut stmt) = conn.prepare("SELECT screen_name FROM dm_user WHERE id = ?") {
                                    if let Ok(mut rows) = stmt.query([uid]) {
                                        if let Ok(Some(row)) = rows.next() {
                                            if let Ok(name) = row.get::<_, String>(0) {
                                                if !name.is_empty() {
                                                    return Some(name);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }

    fn extract_reddit_username(profile_dir: &Path, user_id: Option<&str>) -> Option<String> {
        let idb_dir = profile_dir.join("IndexedDB").join("https_www.reddit.com_0.indexeddb.leveldb");
        if !idb_dir.exists() {
            return None;
        }

        let entries = fs::read_dir(&idb_dir).ok()?;
        let re = regex::bytes::Regex::new(r#"displayname\"[^\"]*?([a-zA-Z0-9_\-]{3,30})\""#).ok()?;

        for entry in entries.flatten() {
            let p = entry.path();
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext == "ldb" || ext == "log" {
                if let Ok(data) = fs::read(&p) {
                    if let Some(uid) = user_id {
                        let uid_bytes = uid.as_bytes();
                        if let Some(pos) = data.windows(uid_bytes.len()).position(|w| w == uid_bytes) {
                            let end = (pos + 250).min(data.len());
                            if let Some(caps) = re.captures(&data[pos..end]) {
                                if let Some(m) = caps.get(1) {
                                    return Some(String::from_utf8_lossy(m.as_bytes()).to_string());
                                }
                            }
                        }
                    }

                    if let Some(caps) = re.captures(&data) {
                        if let Some(m) = caps.get(1) {
                            return Some(String::from_utf8_lossy(m.as_bytes()).to_string());
                        }
                    }
                }
            }
        }

        None
    }

    fn extract_jwt_field(jwt: &str, field: &str) -> Option<String> {
        let parts: Vec<&str> = jwt.split('.').collect();
        if parts.len() < 2 {
            return None;
        }
        let mut padded = parts[1].to_string();
        while padded.len() % 4 != 0 {
            padded.push('=');
        }
        let decoded_bytes = BASE64_STANDARD.decode(&padded)
            .or_else(|_| BASE64_URL_SAFE.decode(&padded))
            .or_else(|_| BASE64_URL_SAFE_NO_PAD.decode(parts[1]))
            .ok()?;
        let json_val = serde_json::from_slice::<serde_json::Value>(&decoded_bytes).ok()?;
        json_val.get(field).and_then(|v| v.as_str()).map(|s| s.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit};

    #[test]
    fn test_windows_v10_aes_gcm_decryption_with_host_hash() {
        let key: [u8; 32] = [0x42u8; 32];
        let nonce: [u8; 12] = [0x11u8; 12];
        let host = ".youtube.com";
        let cookie_val = "SID_VALUE_12345";

        let mut payload = Sha256::digest(host.as_bytes()).to_vec();
        payload.extend_from_slice(cookie_val.as_bytes());

        let cipher = Aes256Gcm::new((&key).into());
        let ciphertext = cipher.decrypt((&nonce).into(), &*Vec::<u8>::new());
        assert!(ciphertext.is_err());

        let encrypted = cipher.encrypt((&nonce).into(), payload.as_slice()).unwrap();
        let mut raw = Vec::new();
        raw.extend_from_slice(b"v10");
        raw.extend_from_slice(&nonce);
        raw.extend_from_slice(&encrypted);

        let dec = CookieEngine::decrypt_chromium_v10_gcm(&raw, &key, host);
        assert_eq!(dec.as_deref(), Some(cookie_val));
    }

    #[test]
    fn test_v20_app_bound_returns_none_without_injection() {
        let key: [u8; 32] = [0x42u8; 32];
        let mut raw = b"v20".to_vec();
        raw.extend_from_slice(&[0u8; 40]);
        assert_eq!(CookieEngine::decrypt_chromium_v10_gcm(&raw, &key, ".google.com"), None);
    }
}
