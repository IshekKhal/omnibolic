// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Ensure standard UNIX and Homebrew tool paths are present in PATH for GUI apps on macOS
    #[cfg(target_os = "macos")]
    {
        let current_path = std::env::var("PATH").unwrap_or_default();
        let extended_path = format!(
            "/opt/homebrew/bin:/opt/homebrew/sbin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin:{}",
            current_path
        );
        unsafe {
            std::env::set_var("PATH", extended_path);
        }
    }

    omnibolic_lib::run()
}
