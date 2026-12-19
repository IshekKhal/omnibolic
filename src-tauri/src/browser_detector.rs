use std::fs;
use std::path::{Path, PathBuf};
use serde_json::Value;

use crate::models::{BrowserProfile, BrowserType};

pub struct BrowserDetector;

impl BrowserDetector {
    /// Detects all installed browser profiles on the current operating system,
    /// plus any user-specified custom browser paths.
    pub fn detect_all_profiles(custom_paths: &[String]) -> Vec<BrowserProfile> {
        let mut profiles = Vec::new();

        // 1. Standard Chromium browsers
        let chromium_specs = Self::get_standard_chromium_specs();
        for (browser_type, browser_name, path) in chromium_specs {
            if path.exists() {
                let mut found = Self::scan_chromium_directory(&path, browser_type, &browser_name, false);
                profiles.append(&mut found);
            }
        }

        // 2. Firefox (standard + Microsoft Store/MSIX on Windows + Snap/Flatpak on Linux)
        let mut seen_cookie_dbs = std::collections::HashSet::new();
        for p in &profiles {
            seen_cookie_dbs.insert(p.cookies_db_path.clone());
        }
        for firefox_dir in Self::get_firefox_dirs() {
            if firefox_dir.exists() {
                for prof in Self::scan_firefox_directory(&firefox_dir, false) {
                    if seen_cookie_dbs.insert(prof.cookies_db_path.clone()) {
                        profiles.push(prof);
                    }
                }
            }
        }

        // 3. Custom user-specified paths
        for custom_path_str in custom_paths {
            let path = PathBuf::from(custom_path_str);
            if path.exists() {
                // Determine if it is Chromium or Firefox structure
                if path.join("profiles.ini").exists() {
                    let mut found = Self::scan_firefox_directory(&path, true);
                    profiles.append(&mut found);
                } else {
                    let mut found = Self::scan_chromium_directory(
                        &path,
                        BrowserType::Custom,
                        &format!("Custom ({})", path.file_name().and_then(|n| n.to_str()).unwrap_or("Browser")),
                        true,
                    );
                    profiles.append(&mut found);
                }
            }
        }

        profiles
    }

    /// Returns standard browser root directories for the current OS
    fn get_standard_chromium_specs() -> Vec<(BrowserType, String, PathBuf)> {
        #[allow(unused_variables)]
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let mut list = Vec::new();

        #[cfg(target_os = "macos")]
        {
            let app_support = home.join("Library").join("Application Support");
            list.push((BrowserType::Chrome, "Google Chrome".to_string(), app_support.join("Google").join("Chrome")));
            list.push((BrowserType::Brave, "Brave Browser".to_string(), app_support.join("BraveSoftware").join("Brave-Browser")));
            list.push((BrowserType::Edge, "Microsoft Edge".to_string(), app_support.join("Microsoft Edge")));
            list.push((BrowserType::Arc, "Arc".to_string(), app_support.join("Arc").join("User Data")));
            list.push((BrowserType::Vivaldi, "Vivaldi".to_string(), app_support.join("Vivaldi")));
            list.push((BrowserType::Opera, "Opera".to_string(), app_support.join("com.operasoftware.Opera")));
            list.push((BrowserType::OperaGX, "Opera GX".to_string(), app_support.join("com.operasoftware.OperaGX")));
            list.push((BrowserType::Chromium, "Chromium".to_string(), app_support.join("Chromium")));
        }

        #[cfg(target_os = "windows")]
        {
            if let Some(local_app_data) = dirs::data_local_dir() {
                list.push((BrowserType::Chrome, "Google Chrome".to_string(), local_app_data.join("Google").join("Chrome").join("User Data")));
                list.push((BrowserType::Brave, "Brave Browser".to_string(), local_app_data.join("BraveSoftware").join("Brave-Browser").join("User Data")));
                list.push((BrowserType::Edge, "Microsoft Edge".to_string(), local_app_data.join("Microsoft").join("Edge").join("User Data")));
                list.push((BrowserType::Arc, "Arc".to_string(), local_app_data.join("Arc").join("User Data")));
                list.push((BrowserType::Vivaldi, "Vivaldi".to_string(), local_app_data.join("Vivaldi").join("User Data")));
                list.push((BrowserType::Chromium, "Chromium".to_string(), local_app_data.join("Chromium").join("User Data")));
            }
            if let Some(roaming_app_data) = dirs::config_dir() {
                list.push((BrowserType::Opera, "Opera".to_string(), roaming_app_data.join("Opera Software").join("Opera Stable")));
                list.push((BrowserType::OperaGX, "Opera GX".to_string(), roaming_app_data.join("Opera Software").join("Opera GX Stable")));
            }
        }

        #[cfg(target_os = "linux")]
        {
            let config_dir = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
            list.push((BrowserType::Chrome, "Google Chrome".to_string(), config_dir.join("google-chrome")));
            list.push((BrowserType::Brave, "Brave Browser".to_string(), config_dir.join("BraveSoftware").join("Brave-Browser")));
            list.push((BrowserType::Edge, "Microsoft Edge".to_string(), config_dir.join("microsoft-edge")));
            list.push((BrowserType::Vivaldi, "Vivaldi".to_string(), config_dir.join("vivaldi")));
            list.push((BrowserType::Opera, "Opera".to_string(), config_dir.join("opera")));
            list.push((BrowserType::Chromium, "Chromium".to_string(), config_dir.join("chromium")));
        }

        list
    }

    fn get_firefox_dirs() -> Vec<PathBuf> {
        let mut dirs_out = Vec::new();
        #[allow(unused_variables)]
        let home = match dirs::home_dir() {
            Some(h) => h,
            None => return dirs_out,
        };
        #[cfg(target_os = "macos")]
        {
            dirs_out.push(home.join("Library").join("Application Support").join("Firefox"));
        }
        #[cfg(target_os = "windows")]
        {
            if let Some(roaming) = dirs::config_dir() {
                dirs_out.push(roaming.join("Mozilla").join("Firefox"));
            }
            if let Some(local) = dirs::data_local_dir() {
                let packages_dir = local.join("Packages");
                if let Ok(entries) = fs::read_dir(&packages_dir) {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with("Mozilla.Firefox") {
                            let msix_ff = entry
                                .path()
                                .join("LocalCache")
                                .join("Roaming")
                                .join("Mozilla")
                                .join("Firefox");
                            dirs_out.push(msix_ff);
                        }
                    }
                }
            }
        }
        #[cfg(target_os = "linux")]
        {
            dirs_out.push(home.join(".mozilla").join("firefox"));
            dirs_out.push(home.join("snap").join("firefox").join("common").join(".mozilla").join("firefox"));
            dirs_out.push(home.join(".var").join("app").join("org.mozilla.firefox").join(".mozilla").join("firefox"));
        }
        dirs_out
    }

    /// Scans a Chromium browser data directory, parsing Local State for human profile names
    fn scan_chromium_directory(
        data_dir: &Path,
        browser_type: BrowserType,
        browser_name: &str,
        is_custom: bool,
    ) -> Vec<BrowserProfile> {
        let mut profiles = Vec::new();

        // Parse Local State if present to extract profile.info_cache metadata
        let local_state_path = data_dir.join("Local State");
        let profile_meta_map = Self::parse_chromium_local_state(&local_state_path);

        // Check if data_dir is itself a direct profile directory (e.g. Opera or custom directory)
        if let Some(cookies_file) = Self::find_cookies_db(data_dir) {
            let id = format!("{}_{}", Self::browser_type_to_str(&browser_type), "Default");
            profiles.push(BrowserProfile {
                id,
                browser_type: browser_type.clone(),
                browser_name: browser_name.to_string(),
                profile_dir_name: "Default".to_string(),
                display_name: "Default".to_string(),
                user_name: None,
                data_dir: data_dir.to_string_lossy().to_string(),
                cookies_db_path: cookies_file.to_string_lossy().to_string(),
                is_custom,
            });
            return profiles;
        }

        // Collect subdirectory names
        let mut dir_names: Vec<String> = Vec::new();
        if let Ok(entries) = fs::read_dir(data_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                        dir_names.push(name.to_string());
                    }
                }
            }
        }

        for dir_name in dir_names {
            // Profiles are usually named "Default" or "Profile *" or present in info_cache
            let is_profile = dir_name == "Default"
                || dir_name.starts_with("Profile ")
                || profile_meta_map.contains_key(&dir_name);

            if !is_profile {
                continue;
            }

            let profile_path = data_dir.join(&dir_name);
            let cookies_path = Self::find_cookies_db(&profile_path)
                .unwrap_or_else(|| profile_path.join("Cookies"));

            let meta = profile_meta_map.get(&dir_name);
            let display_name = meta
                .and_then(|(name, _)| if !name.is_empty() { Some(name.clone()) } else { None })
                .unwrap_or_else(|| dir_name.clone());

            let user_name = meta
                .and_then(|(_, email)| if !email.is_empty() { Some(email.clone()) } else { None });

            let id = format!("{}_{}", Self::browser_type_to_str(&browser_type), dir_name);

            profiles.push(BrowserProfile {
                id,
                browser_type: browser_type.clone(),
                browser_name: browser_name.to_string(),
                profile_dir_name: dir_name,
                display_name,
                user_name,
                data_dir: data_dir.to_string_lossy().to_string(),
                cookies_db_path: cookies_path.to_string_lossy().to_string(),
                is_custom,
            });
        }

        profiles
    }

    /// Finds SQLite Cookies database in a profile folder (`Cookies` or `Network/Cookies`)
    fn find_cookies_db(profile_dir: &Path) -> Option<PathBuf> {
        let direct = profile_dir.join("Cookies");
        if direct.exists() && direct.is_file() {
            return Some(direct);
        }
        let network = profile_dir.join("Network").join("Cookies");
        if network.exists() && network.is_file() {
            return Some(network);
        }
        None
    }

    /// Parses Chromium's `Local State` JSON file to extract mapping of:
    /// folder_name ("Default", "Profile 1") -> (Display Name, User Email / Account)
    fn parse_chromium_local_state(path: &Path) -> std::collections::HashMap<String, (String, String)> {
        let mut map = std::collections::HashMap::new();
        if !path.exists() {
            return map;
        }

        if let Ok(content) = fs::read_to_string(path) {
            if let Ok(json) = serde_json::from_str::<Value>(&content) {
                if let Some(info_cache) = json
                    .get("profile")
                    .and_then(|p| p.get("info_cache"))
                    .and_then(|i| i.as_object())
                {
                    for (folder_name, data) in info_cache {
                        let name = data.get("name").and_then(|n| n.as_str()).unwrap_or("").to_string();
                        let raw_email = data.get("user_name").and_then(|u| u.as_str()).unwrap_or("").trim().to_string();
                        let gaia_name = data.get("gaia_name").and_then(|g| g.as_str()).unwrap_or("").trim().to_string();

                        let user_name = if !raw_email.is_empty() && !gaia_name.is_empty() {
                            format!("{} ({})", raw_email, gaia_name)
                        } else if !raw_email.is_empty() {
                            raw_email
                        } else if !gaia_name.is_empty() {
                            gaia_name
                        } else {
                            String::new()
                        };

                        map.insert(folder_name.clone(), (name, user_name));
                    }
                }
            }
        }
        map
    }

    /// Scans a Firefox directory for profiles by parsing `profiles.ini`
    fn scan_firefox_directory(firefox_dir: &Path, is_custom: bool) -> Vec<BrowserProfile> {
        let mut profiles = Vec::new();
        let ini_path = firefox_dir.join("profiles.ini");
        if !ini_path.exists() {
            return profiles;
        }

        if let Ok(content) = fs::read_to_string(&ini_path) {
            let mut current_name: Option<String> = None;
            let mut current_path: Option<String> = None;
            let mut is_relative = true;

            for line in content.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with('[') && trimmed.ends_with(']') {
                    // Flush previous profile if complete
                    if let (Some(name), Some(p)) = (current_name.take(), current_path.take()) {
                        let full_path = if is_relative {
                            firefox_dir.join(&p)
                        } else {
                            PathBuf::from(&p)
                        };

                        let cookies_path = full_path.join("cookies.sqlite");
                        if cookies_path.exists() {
                            let id = format!("firefox_{}", name.replace(' ', "_"));
                            profiles.push(BrowserProfile {
                                id,
                                browser_type: BrowserType::Firefox,
                                browser_name: "Mozilla Firefox".to_string(),
                                profile_dir_name: p,
                                display_name: name,
                                user_name: None,
                                data_dir: firefox_dir.to_string_lossy().to_string(),
                                cookies_db_path: cookies_path.to_string_lossy().to_string(),
                                is_custom,
                            });
                        }
                    }
                    is_relative = true;
                    continue;
                }

                if let Some((k, v)) = trimmed.split_once('=') {
                    let k = k.trim();
                    let v = v.trim();
                    if k == "Name" {
                        current_name = Some(v.to_string());
                    } else if k == "Path" {
                        current_path = Some(v.to_string());
                    } else if k == "IsRelative" {
                        is_relative = v == "1";
                    }
                }
            }

            // Flush last profile if present
            if let (Some(name), Some(p)) = (current_name.take(), current_path.take()) {
                let full_path = if is_relative {
                    firefox_dir.join(&p)
                } else {
                    PathBuf::from(&p)
                };

                let cookies_path = full_path.join("cookies.sqlite");
                if cookies_path.exists() {
                    let id = format!("firefox_{}", name.replace(' ', "_"));
                    profiles.push(BrowserProfile {
                        id,
                        browser_type: BrowserType::Firefox,
                        browser_name: "Mozilla Firefox".to_string(),
                        profile_dir_name: p,
                        display_name: name,
                        user_name: None,
                        data_dir: firefox_dir.to_string_lossy().to_string(),
                        cookies_db_path: cookies_path.to_string_lossy().to_string(),
                        is_custom,
                    });
                }
            }
        }

        profiles
    }

    fn browser_type_to_str(b: &BrowserType) -> &'static str {
        match b {
            BrowserType::Chrome => "chrome",
            BrowserType::Brave => "brave",
            BrowserType::Edge => "edge",
            BrowserType::Arc => "arc",
            BrowserType::Vivaldi => "vivaldi",
            BrowserType::Opera => "opera",
            BrowserType::OperaGX => "operagx",
            BrowserType::Chromium => "chromium",
            BrowserType::Firefox => "firefox",
            BrowserType::Custom => "custom",
        }
    }
}
