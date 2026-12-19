use std::path::PathBuf;

/// Returns true when `portable.txt` sits next to the running executable.
pub fn is_portable_mode() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("portable.txt").exists()))
        .unwrap_or(false)
}

/// Returns the portable `.\data` directory next to the executable if portable mode is enabled.
fn portable_data_dir() -> Option<PathBuf> {
    if !is_portable_mode() {
        return None;
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|dir| dir.join("data")))
}

/// Returns the configuration directory storing `settings.json`, `history.json`, and imported cookies.
pub fn config_dir() -> PathBuf {
    if let Some(data_dir) = portable_data_dir() {
        return data_dir;
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("omnibolic")
}

/// Returns the isolated temporary cache directory used for intermediate downloads.
pub fn cache_temp_dir() -> PathBuf {
    if let Some(data_dir) = portable_data_dir() {
        return data_dir.join("temp");
    }
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("omnibolic")
        .join("temp")
}

/// Returns Omnibolic's isolated managed binary directory:
/// - Portable mode: `<exe_dir>\data\bin`
/// - Standard mode: `%LOCALAPPDATA%\Omnibolic\bin` on Windows (or Application Support on macOS)
pub fn managed_bin_dir() -> Option<PathBuf> {
    if let Some(data_dir) = portable_data_dir() {
        return Some(data_dir.join("bin"));
    }
    dirs::data_local_dir().map(|p| p.join("Omnibolic").join("bin"))
}

/// Returns the directory storing user-imported Netscape `cookies.txt` files.
pub fn imported_cookies_dir() -> PathBuf {
    config_dir().join("imported_cookies")
}
