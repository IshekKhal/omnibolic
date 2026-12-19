use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::{Mutex, Notify};
use tauri::{AppHandle, Emitter};
use regex::Regex;

use crate::app_paths;
use crate::cookie_engine::CookieEngine;
use crate::engine_manager::EngineManager;
use crate::models::{
    BrowserProfile, DownloadItem, DownloadOptions, DownloadProgressPayload,
    MediaPreviewInfo, SystemEngineStatus,
};
use crate::settings::SettingsManager;

#[cfg(not(test))]
static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
static ALLOW_SYSTEM_PATH: AtomicBool = AtomicBool::new(false);
static ITEM_SEQ: AtomicU64 = AtomicU64::new(1);
#[cfg(target_os = "windows")]
static WINDOWS_HW_ENCODERS: OnceLock<(Option<&'static str>, Option<&'static str>)> = OnceLock::new();

#[derive(Debug, PartialEq)]
pub struct ParsedYtdlpProgress {
    pub percent: f32,
    pub total_size: String,
    pub speed: String,
    pub eta: String,
    pub downloaded_bytes: u64,
}

pub struct SlotGuard {
    active: Arc<AtomicUsize>,
    notify: Arc<Notify>,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::SeqCst);
        self.notify.notify_waiters();
    }
}

pub struct DownloaderState {
    pub items: Mutex<HashMap<String, DownloadItem>>,
    pub running_processes: Mutex<HashMap<String, u32>>, // id -> pid
    pub history_file: PathBuf,
    pub active_downloads: Arc<AtomicUsize>,
    pub slot_notify: Arc<Notify>,
    pub cancelled_ids: Mutex<HashSet<String>>,
}

impl DownloaderState {
    pub fn new() -> Self {
        let history_file = app_paths::config_dir().join("history.json");

        let initial_items = Self::load_history_from_disk(&history_file);

        Self {
            items: Mutex::new(initial_items),
            running_processes: Mutex::new(HashMap::new()),
            history_file,
            active_downloads: Arc::new(AtomicUsize::new(0)),
            slot_notify: Arc::new(Notify::new()),
            cancelled_ids: Mutex::new(HashSet::new()),
        }
    }

    fn load_history_from_disk(path: &Path) -> HashMap<String, DownloadItem> {
        if path.exists() {
            if let Ok(content) = std::fs::read_to_string(path) {
                if let Ok(items_vec) = serde_json::from_str::<Vec<DownloadItem>>(content.trim_start_matches('\u{FEFF}')) {
                    let mut map = HashMap::new();
                    for mut item in items_vec {
                        // Mark orphaned in-flight jobs from a previous session as interrupted
                        if item.status == "queued" || item.status == "downloading" {
                            item.status = "error".to_string();
                            item.speed = "0B/s".to_string();
                            item.eta = "-".to_string();
                            if item.error_message.is_none() {
                                item.error_message = Some("Interrupted when Omnibolic closed".to_string());
                            }
                        }
                        if item.status != "queued" && item.status != "downloading" {
                            if let Some(ref mut g) = item.gallery_items {
                                if g.len() > 8 {
                                    g.truncate(8);
                                }
                            }
                        }
                        map.insert(item.id.clone(), item);
                    }
                    return map;
                }
            }
        }
        HashMap::new()
    }

    pub async fn persist_history(&self) {
        let mut items_map = self.items.lock().await;
        for item in items_map.values_mut() {
            if item.status != "queued" && item.status != "downloading" {
                if let Some(ref mut g) = item.gallery_items {
                    if g.len() > 8 {
                        g.truncate(8);
                    }
                }
            }
        }
        let mut list: Vec<DownloadItem> = items_map.values().cloned().collect();
        // Sort descending by created_at
        list.sort_by(|a, b| b.created_at.cmp(&a.created_at));

        // Limit to 500 recent items
        if list.len() > 500 {
            list.truncate(500);
        }

        if let Some(parent) = self.history_file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }

        if let Ok(json) = serde_json::to_string_pretty(&list) {
            let _ = std::fs::write(&self.history_file, json);
        }
    }
}

pub struct Downloader;

impl Downloader {
    /// Builds a configured HTTP client with native TLS.
    pub fn build_http_client() -> reqwest::Client {
        reqwest::Client::builder()
            .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36")
            .timeout(std::time::Duration::from_secs(120))
            .connect_timeout(std::time::Duration::from_secs(15))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    }

    /// Returns the shared HTTP client with connection pooling and native TLS.
    #[cfg(not(test))]
    pub fn http_client() -> &'static reqwest::Client {
        HTTP_CLIENT.get_or_init(Self::build_http_client)
    }

    /// In unit tests each `#[tokio::test]` creates an ephemeral runtime, so return a fresh client bound to the active runtime.
    #[cfg(test)]
    pub fn http_client() -> reqwest::Client {
        Self::build_http_client()
    }

    /// Prevents child console windows from flashing on Windows (tokio Command).
    pub fn apply_no_window(cmd: &mut Command) {
        #[cfg(target_os = "windows")]
        {
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = cmd;
    }

    /// Prevents child console windows from flashing on Windows (std Command).
    pub fn apply_no_window_std(cmd: &mut std::process::Command) {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        #[cfg(not(target_os = "windows"))]
        let _ = cmd;
    }

    /// Controls whether Windows falls back to system PATH when a binary is absent from `Omnibolic\bin`.
    pub fn set_allow_system_path(allow: bool) {
        ALLOW_SYSTEM_PATH.store(allow, Ordering::SeqCst);
    }

    pub fn allow_system_path() -> bool {
        ALLOW_SYSTEM_PATH.load(Ordering::SeqCst)
    }

    /// Sends a native OS completion notification cleanly without console flash.
    pub fn send_completion_notification(
        app_handle: &AppHandle,
        enabled: bool,
        subtitle: &str,
        body: &str,
    ) {
        if !enabled {
            return;
        }

        #[cfg(target_os = "macos")]
        {
            let clean_body = body.replace('"', "\\\"");
            let clean_sub = subtitle.replace('"', "\\\"");
            let script = format!(
                "display notification \"{}\" with title \"Omnibolic\" subtitle \"{}\"",
                clean_body, clean_sub
            );
            let _ = std::process::Command::new("osascript")
                .args(["-e", &script])
                .spawn();
        }

        #[cfg(target_os = "windows")]
        {
            use tauri_plugin_notification::NotificationExt;
            let text = if subtitle.is_empty() {
                body.to_string()
            } else {
                format!("{}: {}", subtitle, body)
            };
            let _ = app_handle
                .notification()
                .builder()
                .title("Omnibolic")
                .body(&text)
                .show();
        }

        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        let _ = (app_handle, subtitle, body);
    }

    /// Formats a byte count into a compact human-readable size string.
    pub fn format_bytes(bytes: u64) -> String {
        const KB: f64 = 1024.0;
        const MB: f64 = KB * 1024.0;
        const GB: f64 = MB * 1024.0;
        let b = bytes as f64;
        if b >= GB {
            format!("{:.2}GiB", b / GB)
        } else if b >= MB {
            format!("{:.2}MiB", b / MB)
        } else if b >= KB {
            format!("{:.1}KiB", b / KB)
        } else {
            format!("{}B", bytes)
        }
    }

    /// Formats a speed in bytes/sec into a compact human-readable string.
    pub fn format_speed(bytes_per_sec: f64) -> String {
        if bytes_per_sec <= 0.0 || !bytes_per_sec.is_finite() {
            return "-".to_string();
        }
        format!("{}/s", Self::format_bytes(bytes_per_sec as u64))
    }

    /// Formats seconds into MM:SS or HH:MM:SS.
    pub fn format_eta(secs: u64) -> String {
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        if h > 0 {
            format!("{:02}:{:02}:{:02}", h, m, s)
        } else {
            format!("{:02}:{:02}", m, s)
        }
    }

    /// Streams an HTTP GET response to a local file, invoking `on_progress(downloaded, total_opt, speed_bps)` periodically.
    pub async fn stream_download_to_file<F>(
        url: &str,
        dest: &Path,
        mut on_progress: F,
    ) -> Result<u64, String>
    where
        F: FnMut(u64, Option<u64>, f64),
    {
        let mut resp = Self::http_client()
            .get(url)
            .send()
            .await
            .map_err(|e| format!("HTTP request failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("HTTP error status {}", resp.status()));
        }

        let total = resp.content_length();
        let mut file = tokio::fs::File::create(dest)
            .await
            .map_err(|e| format!("Failed to create destination file: {}", e))?;

        let started_at = std::time::Instant::now();
        let mut last_emit = started_at;
        let mut downloaded: u64 = 0;

        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("Stream read error: {}", e))?
        {
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("File write error: {}", e))?;
            downloaded += chunk.len() as u64;

            let now = std::time::Instant::now();
            if now.duration_since(last_emit).as_millis() >= 150 {
                let elapsed = now.duration_since(started_at).as_secs_f64().max(0.05);
                on_progress(downloaded, total, downloaded as f64 / elapsed);
                last_emit = now;
            }
        }

        file.flush()
            .await
            .map_err(|e| format!("File flush error: {}", e))?;
        let elapsed = started_at.elapsed().as_secs_f64().max(0.05);
        on_progress(downloaded, total.or(Some(downloaded)), downloaded as f64 / elapsed);
        Ok(downloaded)
    }

    /// Streams an HTTP GET response to a local file, aborting promptly and deleting partial output if `item_id` is cancelled.
    pub async fn stream_download_to_file_cancellable<F>(
        state: &Arc<DownloaderState>,
        item_id: &str,
        url: &str,
        dest: &Path,
        mut on_progress: F,
    ) -> Result<u64, String>
    where
        F: FnMut(u64, Option<u64>, f64),
    {
        if Self::is_cancelled(state, item_id).await {
            return Err("cancelled".to_string());
        }

        let mut resp = Self::http_client()
            .get(url)
            .send()
            .await
            .map_err(|e| format!("HTTP request failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("HTTP error status {}", resp.status()));
        }

        let total = resp.content_length();
        let mut file = tokio::fs::File::create(dest)
            .await
            .map_err(|e| format!("Failed to create destination file: {}", e))?;

        let started_at = std::time::Instant::now();
        let mut last_emit = started_at;
        let mut downloaded: u64 = 0;

        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|e| format!("Stream read error: {}", e))?
        {
            if Self::is_cancelled(state, item_id).await {
                drop(file);
                let _ = tokio::fs::remove_file(dest).await;
                return Err("cancelled".to_string());
            }

            file.write_all(&chunk)
                .await
                .map_err(|e| format!("File write error: {}", e))?;
            downloaded += chunk.len() as u64;

            let now = std::time::Instant::now();
            if now.duration_since(last_emit).as_millis() >= 150 {
                if Self::is_cancelled(state, item_id).await {
                    drop(file);
                    let _ = tokio::fs::remove_file(dest).await;
                    return Err("cancelled".to_string());
                }
                let elapsed = now.duration_since(started_at).as_secs_f64().max(0.05);
                on_progress(downloaded, total, downloaded as f64 / elapsed);
                last_emit = now;
            }
        }

        file.flush()
            .await
            .map_err(|e| format!("File flush error: {}", e))?;
        if Self::is_cancelled(state, item_id).await {
            drop(file);
            let _ = tokio::fs::remove_file(dest).await;
            return Err("cancelled".to_string());
        }
        let elapsed = started_at.elapsed().as_secs_f64().max(0.05);
        on_progress(downloaded, total.or(Some(downloaded)), downloaded as f64 / elapsed);
        Ok(downloaded)
    }

    /// Acquires a concurrency slot respecting `max_concurrent_downloads` and cancellation while queued.
    pub async fn acquire_download_slot(
        state: &Arc<DownloaderState>,
        settings_mgr: &Arc<SettingsManager>,
        app_handle: &AppHandle,
        item_id: &str,
        platform: &str,
        is_gallery: bool,
        gallery_count: Option<usize>,
    ) -> Option<SlotGuard> {
        loop {
            let notified = state.slot_notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();

            {
                let cancelled = state.cancelled_ids.lock().await;
                if cancelled.contains(item_id) {
                    return None;
                }
            }

            let limit = settings_mgr.get().max_concurrent_downloads.max(1);
            let current = state.active_downloads.load(Ordering::SeqCst);
            if current < limit {
                if state
                    .active_downloads
                    .compare_exchange(current, current + 1, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    let title = {
                        let mut items = state.items.lock().await;
                        if let Some(item) = items.get_mut(item_id) {
                            if item.status == "cancelled" {
                                state.active_downloads.fetch_sub(1, Ordering::SeqCst);
                                state.slot_notify.notify_waiters();
                                return None;
                            }
                            item.status = "downloading".to_string();
                            item.eta = "Starting...".to_string();
                            Some(item.title.clone())
                        } else {
                            state.active_downloads.fetch_sub(1, Ordering::SeqCst);
                            state.slot_notify.notify_waiters();
                            return None;
                        }
                    };
                    let payload = DownloadProgressPayload {
                        id: item_id.to_string(),
                        platform: Some(platform.to_string()),
                        progress: 0.0,
                        speed: "0B/s".to_string(),
                        eta: "Starting...".to_string(),
                        total_size: "-".to_string(),
                        status: "downloading".to_string(),
                        title,
                        error_message: None,
                        output_path: None,
                        thumbnail_url: None,
                        is_gallery: Some(is_gallery),
                        gallery_count,
                        batch_progress: None,
                    };
                    let _ = app_handle.emit("download:progress", &payload);

                    return Some(SlotGuard {
                        active: Arc::clone(&state.active_downloads),
                        notify: Arc::clone(&state.slot_notify),
                    });
                }
                continue;
            }

            notified.await;
        }
    }

    /// Returns Omnibolic's isolated managed binary directory (`%LOCALAPPDATA%\Omnibolic\bin` or `.\data\bin` in portable mode).
    pub fn managed_bin_dir() -> Option<PathBuf> {
        app_paths::managed_bin_dir()
    }

    /// Resolves an executable binary searching Omnibolic's isolated bin dir first, then system PATH (if enabled / on Unix).
    pub fn resolve_binary(name: &str) -> Option<PathBuf> {
        let exe_name = if cfg!(target_os = "windows") && !name.ends_with(".exe") {
            format!("{}.exe", name)
        } else {
            name.to_string()
        };

        // 1. Check Omnibolic's isolated managed binary directory first
        if let Some(managed) = Self::managed_bin_dir() {
            let p = managed.join(&exe_name);
            if p.exists() && p.is_file() {
                return Some(p);
            }
        }

        // On Windows in managed mode (default), ignore random global PATH clutter unless user opted into System PATH mode
        #[cfg(target_os = "windows")]
        {
            if !Self::allow_system_path() {
                return None;
            }
        }

        // 2. Try standard which lookup
        if let Ok(p) = which::which(&exe_name) {
            return Some(p);
        }

        // 3. Common paths on macOS & Linux
        #[cfg(not(target_os = "windows"))]
        {
            let candidates = vec![
                PathBuf::from("/opt/homebrew/bin").join(&exe_name),
                PathBuf::from("/opt/homebrew/sbin").join(&exe_name),
                PathBuf::from("/usr/local/bin").join(&exe_name),
                PathBuf::from("/usr/bin").join(&exe_name),
                PathBuf::from("/bin").join(&exe_name),
            ];

            for c in candidates {
                if c.exists() && c.is_file() {
                    return Some(c);
                }
            }

            if let Some(home) = dirs::home_dir() {
                let extra_bins = [
                    home.join(".local").join("bin").join(&exe_name),
                    home.join(".deno").join("bin").join(&exe_name),
                    home.join(".cargo").join("bin").join(&exe_name),
                ];
                for bin in extra_bins {
                    if bin.exists() && bin.is_file() {
                        return Some(bin);
                    }
                }
            }
        }

        None
    }

    /// Detects system installation of yt-dlp, deno, ffmpeg, ffprobe, and gallery-dl
    pub fn check_system_engines() -> SystemEngineStatus {
        let ytdlp_path_buf = Self::resolve_binary("yt-dlp");
        let ytdlp_path = ytdlp_path_buf.as_ref().map(|p| p.to_string_lossy().to_string());

        let ffmpeg_path_buf = Self::resolve_binary("ffmpeg");
        let ffmpeg_path = ffmpeg_path_buf.as_ref().map(|p| p.to_string_lossy().to_string());

        let ffprobe_path_buf = Self::resolve_binary("ffprobe");
        let ffprobe_path = ffprobe_path_buf.as_ref().map(|p| p.to_string_lossy().to_string());

        let deno_path_buf = Self::resolve_binary("deno");
        let deno_path = deno_path_buf.as_ref().map(|p| p.to_string_lossy().to_string());

        let (gallery_dl_installed, gallery_dl_path, gallery_dl_version) =
            crate::gallery::GalleryEngine::check_system();

        let ytdlp_version = ytdlp_path_buf
            .as_deref()
            .and_then(EngineManager::read_tool_version);

        let deno_version = deno_path_buf
            .as_deref()
            .and_then(EngineManager::read_tool_version);

        let managed_dir_str = Self::managed_bin_dir().map(|p| p.to_string_lossy().to_string());
        let toolchain_mode = if Self::allow_system_path() {
            "system".to_string()
        } else {
            "managed".to_string()
        };

        SystemEngineStatus {
            ytdlp_installed: ytdlp_path.is_some(),
            ytdlp_path,
            ytdlp_version,
            ffmpeg_installed: ffmpeg_path.is_some(),
            ffmpeg_path,
            is_custom_fork: true,
            gallery_dl_installed,
            gallery_dl_path,
            gallery_dl_version,
            deno_installed: deno_path.is_some(),
            deno_path,
            deno_version,
            ffprobe_installed: ffprobe_path.is_some(),
            ffprobe_path,
            managed_bin_dir: managed_dir_str,
            portable_mode: app_paths::is_portable_mode(),
            toolchain_mode,
        }
    }

    /// Determines site ID from URL
    pub fn detect_site_from_url(url: &str) -> &'static str {
        let lower = url.to_lowercase();
        if lower.contains("instagram.com") {
            "instagram"
        } else if lower.contains("twitter.com") || lower.contains("x.com") {
            "twitter"
        } else if lower.contains("reddit.com") || lower.contains("redd.it") {
            "reddit"
        } else if lower.contains("youtube.com") || lower.contains("youtu.be") {
            "youtube"
        } else if lower.contains("tiktok.com") {
            "tiktok"
        } else {
            "generic"
        }
    }

    /// Quick-fetches metadata for a URL without downloading media
    pub async fn fetch_media_preview(
        url: &str,
        cookie_file: Option<&Path>,
    ) -> Result<MediaPreviewInfo, String> {
        let clean_url = if crate::twitter::TwitterEngine::is_twitter_url(url) {
            crate::twitter::TwitterEngine::clean_url(url)
        } else {
            url.trim().to_string()
        };

        // 1. Resilient native handler for Twitter / X posts (videos, photos, carousels)
        if crate::twitter::TwitterEngine::is_twitter_url(&clean_url) {
            if let Ok(preview) = crate::twitter::TwitterEngine::fetch_twitter_preview(&clean_url).await {
                return Ok(preview);
            }
        }

        // 2. If URL matches known gallery / multi-image patterns, try gallery engine first
        if crate::gallery::GalleryEngine::is_gallery_candidate(&clean_url) {
            if let Ok(gallery_preview) = crate::gallery::GalleryEngine::fetch_gallery_preview(&clean_url, cookie_file).await {
                // Return gallery preview if post has gallery items or count >= 1
                if gallery_preview.is_gallery == Some(true) && gallery_preview.gallery_count.unwrap_or(0) >= 1 {
                    return Ok(gallery_preview);
                }
            }
        }

        // 3. Otherwise try yt-dlp
        let mut ytdlp_error = None;
        if let Some(ytdlp_bin) = Self::resolve_binary("yt-dlp") {
            let mut cmd = Command::new(&ytdlp_bin);
            Self::configure_ytdlp_command(&mut cmd, &clean_url);
            cmd.args(["--dump-json", "--no-playlist"]);

            if let Some(c) = cookie_file {
                cmd.arg("--cookies").arg(c);
            }

            cmd.arg(&clean_url);

            match cmd.output().await {
                Ok(output) if output.status.success() => {
                    let stdout = String::from_utf8_lossy(&output.stdout);
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&stdout) {
                        let title = v["title"].as_str().unwrap_or("Untitled Media").to_string();
                        let uploader = v["uploader"].as_str().map(|s| s.to_string());
                        let thumbnail = v["thumbnail"].as_str().map(|s| s.to_string());
                        let duration_secs = v["duration"].as_f64();
                        let duration = duration_secs.map(|d| {
                            let total_s = d as u64;
                            let m = total_s / 60;
                            let s = total_s % 60;
                            format!("{:02}:{:02}", m, s)
                        });

                        return Ok(MediaPreviewInfo {
                            url: clean_url,
                            title,
                            uploader,
                            duration,
                            thumbnail,
                            is_playlist: false,
                            is_gallery: Some(false),
                            gallery_count: None,
                            gallery_items: None,
                        });
                    }
                }
                Ok(output) => {
                    let raw_err = String::from_utf8_lossy(&output.stderr);
                    ytdlp_error = Some(Self::sanitize_ytdlp_error(&raw_err));
                }
                Err(e) => {
                    ytdlp_error = Some(format!("Failed to spawn yt-dlp: {}", e));
                }
            }
        }

        // 4. Fallback to gallery-dl if yt-dlp failed (e.g. photo tweets, Reddit multi-images, carousels)
        if let Ok(gallery_preview) = crate::gallery::GalleryEngine::fetch_gallery_preview(&clean_url, cookie_file).await {
            return Ok(gallery_preview);
        }

        Err(ytdlp_error.unwrap_or_else(|| "Could not retrieve media info from URL".to_string()))
    }

    /// Spawns a download task asynchronously with complete format and option controls
    pub async fn start_download(
        app_handle: AppHandle,
        state: Arc<DownloaderState>,
        settings_mgr: Arc<SettingsManager>,
        options: DownloadOptions,
        all_profiles: Vec<BrowserProfile>,
    ) -> Result<String, String> {
        let seq = ITEM_SEQ.fetch_add(1, Ordering::Relaxed);
        let item_id = format!("dl_{}_{}", chrono::Utc::now().timestamp_millis(), seq);
        let site_id = Self::detect_site_from_url(&options.url);
        let settings = settings_mgr.get();

        // 1. Ensure output directory exists
        let output_dir_str = options.custom_save_folder.clone()
            .unwrap_or_else(|| settings.output_directory.clone());
        let output_dir = PathBuf::from(&output_dir_str);
        if let Err(e) = tokio::fs::create_dir_all(&output_dir).await {
            return Err(format!("Could not create output directory: {}", e));
        }

        // 2. Resolve cookies from selected browser profile or imported cookies.txt
        let cookie_file_path = CookieEngine::resolve_cookie_file_for_site(&settings, &all_profiles, site_id);

        // Check if this download should be routed to gallery-dl engine
        let is_gallery_target = options.gallery_format.is_some()
            || options.selected_indices.is_some()
            || matches!(options.file_type.as_str(), "original" | "jpg" | "png" | "webp")
            || (crate::gallery::GalleryEngine::is_gallery_candidate(&options.url)
                && !matches!(options.file_type.as_str(), "mp4" | "mkv" | "webm" | "mp3" | "opus" | "flac" | "wav" | "m4a"));

        if is_gallery_target {
            return crate::gallery::GalleryEngine::start_gallery_download(
                app_handle,
                state,
                settings_mgr,
                options,
                item_id,
                cookie_file_path,
                output_dir,
                all_profiles,
            ).await;
        }

        // 3. Register download item
        let mut target_download_url = options.url.clone();
        let mut initial_title = options.custom_filename.clone().unwrap_or_else(|| "Fetching info...".to_string());
        let mut resolved_tw_title: Option<String> = None;

        if site_id == "twitter" {
            if let Some((stream_url, clean_tw_title)) = crate::twitter::TwitterEngine::resolve_best_video_stream(&options.url).await {
                target_download_url = stream_url;
                if options.custom_filename.is_none() {
                    initial_title = clean_tw_title.clone();
                }
                resolved_tw_title = Some(clean_tw_title);
            }
        }

        let new_item = DownloadItem {
            id: item_id.clone(),
            url: options.url.clone(),
            title: initial_title,
            platform: site_id.to_string(),
            status: "queued".to_string(),
            progress: 0.0,
            speed: "0B/s".to_string(),
            eta: "Starting...".to_string(),
            total_size: "-".to_string(),
            downloaded_bytes: 0,
            error_message: None,
            output_path: None,
            thumbnail_url: None,
            file_type: options.file_type.clone(),
            resolution: options.video_resolution.clone(),
            created_at: chrono::Utc::now().to_rfc3339(),
            is_gallery: Some(false),
            gallery_count: None,
            gallery_items: None,
            selected_indices: None,
            batch_progress: None,
        };

        {
            let mut items = state.items.lock().await;
            items.insert(item_id.clone(), new_item);
        }
        state.persist_history().await;

        // 4. Build command arguments
        let ytdlp_bin = Self::resolve_binary("yt-dlp")
            .ok_or_else(|| "yt-dlp executable not found. Make sure yt-dlp is installed.".to_string())?;

        // Isolated per-item temporary directory for .part, .ytdl, and intermediate streams
        let temp_download_dir = app_paths::cache_temp_dir().join(&item_id);
        let _ = tokio::fs::create_dir_all(&temp_download_dir).await;

        let mut args: Vec<String> = vec![
            "--progress".to_string(),
            "--newline".to_string(),
            "--progress-delta".to_string(),
            "0.25".to_string(),
            "--progress-template".to_string(),
            "download:omnibolic_prog:%(progress._percent_str)s|%(progress._total_bytes_str)s|%(progress._total_bytes_estimate_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s".to_string(),
            "--progress-template".to_string(),
            "postprocess:omnibolic_pp:%(progress.status)s".to_string(),
            "--no-playlist".to_string(),
            "--paths".to_string(),
            format!("temp:{}", temp_download_dir.display()),
            "--paths".to_string(),
            format!("home:{}", output_dir.display()),
            "--print".to_string(),
            "before_dl:omnibolic_title:%(title)s".to_string(),
            "--print".to_string(),
            "after_move:omnibolic_path:%(filepath)s".to_string(),
        ];

        // Ensure ffmpeg location is attached if resolved
        if let Some(ffmpeg_bin) = Self::resolve_binary("ffmpeg") {
            if let Some(parent) = ffmpeg_bin.parent() {
                args.push("--ffmpeg-location".to_string());
                args.push(parent.to_string_lossy().to_string());
            }
        }

        // Clean Output filename template without bracketed ID
        if let Some(ref custom_name) = options.custom_filename {
            if !custom_name.trim().is_empty() {
                args.push("-o".to_string());
                args.push(format!("{}.%(ext)s", custom_name.trim()));
            } else {
                args.push("-o".to_string());
                args.push("%(title)s.%(ext)s".to_string());
            }
        } else if let Some(ref tw_title) = resolved_tw_title {
            args.push("-o".to_string());
            args.push(format!("{}.%(ext)s", tw_title));
        } else {
            args.push("-o".to_string());
            args.push("%(title)s.%(ext)s".to_string());
        }

        // Build Format & Codec Arguments
        let file_type = options.file_type.to_lowercase();
        let is_audio_only = matches!(file_type.as_str(), "mp3" | "opus" | "flac" | "wav" | "m4a");

        if is_audio_only {
            args.push("-x".to_string());
            args.push("--audio-format".to_string());
            args.push(file_type.clone());
            args.push("--audio-quality".to_string());
            args.push("0".to_string()); // Best audio quality
        } else {
            // Video format
            args.push("--merge-output-format".to_string());
            args.push(file_type.clone());
            args.push("--remux-video".to_string());
            args.push(file_type.clone());

            let height = match options.video_resolution.as_str() {
                "2160p" => 2160,
                "1440p" => 1440,
                "1080p" => 1080,
                "720p" => 720,
                "480p" => 480,
                "360p" => 360,
                _ => 0, // Best
            };

            let format_str = Self::build_video_format_selector(height, &options.video_codec);
            args.push("-f".to_string());
            args.push(format_str);

            // When targeting MP4/MOV with "any" codec, prefer H.264/AAC on same-resolution ties
            if matches!(file_type.as_str(), "mp4" | "mov") && options.video_codec == "any" {
                args.push("-S".to_string());
                args.push("res,vcodec:h264,acodec:aac".to_string());
            }
        }

        // Subtitles
        if options.download_subtitles {
            args.push("--write-subs".to_string());
            args.push("--write-auto-subs".to_string());
            args.push("--sub-format".to_string());
            args.push(format!("{}/best", options.subtitle_format));
            if let Some(ref langs) = options.subtitle_language {
                if !langs.trim().is_empty() {
                    args.push("--sub-langs".to_string());
                    args.push(langs.trim().to_string());
                }
            }
            if options.embed_subtitles && !is_audio_only {
                args.push("--embed-subs".to_string());
            }
        }

        // Thumbnail toggle: strictly adhere to user configuration
        if options.download_thumbnail || settings.download_thumbnails {
            args.push("--write-thumbnail".to_string());
        } else {
            args.push("--no-write-thumbnail".to_string());
        }

        if options.embed_thumbnail || settings.embed_thumbnail {
            args.push("--embed-thumbnail".to_string());
        } else {
            args.push("--no-embed-thumbnail".to_string());
        }

        // Metadata toggle
        if options.embed_metadata && settings.embed_metadata {
            args.push("--embed-metadata".to_string());
            args.push("--embed-chapters".to_string());
        } else {
            args.push("--no-embed-metadata".to_string());
            args.push("--no-embed-chapters".to_string());
        }

        // SponsorBlock
        if options.sponsor_block || settings.sponsor_block {
            args.push("--sponsorblock-remove".to_string());
            args.push("all".to_string());
        }

        // Split chapters
        if options.split_chapters {
            args.push("--split-chapters".to_string());
        }

        // Custom additional arguments
        if let Some(ref extra) = options.additional_arguments {
            for arg in extra.split_whitespace() {
                if !arg.is_empty() {
                    args.push(arg.to_string());
                }
            }
        }
        if !settings.custom_additional_arguments.is_empty() {
            for arg in settings.custom_additional_arguments.split_whitespace() {
                if !arg.is_empty() {
                    args.push(arg.to_string());
                }
            }
        }

        if !settings.speed_limit.trim().is_empty() {
            args.push("--limit-rate".to_string());
            args.push(settings.speed_limit.trim().to_string());
        }
        if settings.socket_timeout > 0 {
            args.push("--socket-timeout".to_string());
            args.push(settings.socket_timeout.to_string());
        }
        if settings.max_retries > 0 {
            args.push("--retries".to_string());
            args.push(settings.max_retries.to_string());
        }

        // Attach cookies if present
        if let Some(ref c_file) = cookie_file_path {
            args.push("--cookies".to_string());
            args.push(c_file.to_string_lossy().to_string());
        }

        args.push(target_download_url.clone());

        // 5. Spawn background task for concurrency-gated streaming stdout/stderr
        let task_item_id = item_id.clone();
        let task_state = Arc::clone(&state);
        let task_settings_mgr = Arc::clone(&settings_mgr);
        let task_app_handle = app_handle.clone();
        let task_site_id = site_id.to_string();
        let task_temp_dir = temp_download_dir;

        tokio::spawn(async move {
            let Some(_slot_guard) = Self::acquire_download_slot(
                &task_state,
                &task_settings_mgr,
                &task_app_handle,
                &task_item_id,
                &task_site_id,
                false,
                None,
            )
            .await
            else {
                if let Some(ref c_file) = cookie_file_path {
                    let _ = tokio::fs::remove_file(c_file).await;
                }
                let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                return;
            };

            let mut cmd = Command::new(&ytdlp_bin);
            Self::configure_ytdlp_command(&mut cmd, &target_download_url);
            #[cfg(unix)]
            {
                cmd.process_group(0);
            }
            cmd.args(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    if let Some(ref c_file) = cookie_file_path {
                        let _ = tokio::fs::remove_file(c_file).await;
                    }
                    let err_msg = format!("Failed to start yt-dlp: {}", e);
                    Self::update_item_error(&task_state, &task_app_handle, &task_item_id, err_msg).await;
                    return;
                }
            };

            if let Some(pid) = child.id() {
                if Self::is_cancelled(&task_state, &task_item_id).await {
                    Self::kill_process_tree(pid);
                    let _ = child.wait().await;
                    if let Some(ref c_file) = cookie_file_path {
                        let _ = tokio::fs::remove_file(c_file).await;
                    }
                    return;
                }
                let mut procs = task_state.running_processes.lock().await;
                procs.insert(task_item_id.clone(), pid);
            }

            let stdout = child.stdout.take().expect("Child stdout piped");
            let stderr = child.stderr.take().expect("Child stderr piped");

            let mut stdout_reader = BufReader::new(stdout).lines();
            let mut stderr_reader = BufReader::new(stderr).lines();

            let destination_regex = Regex::new(r"\[(?:download|Merger|ExtractAudio)\] Destination:\s*(.+)").unwrap();
            let merger_regex = Regex::new(r#"\[Merger\] Merging formats into ["']?(.+?)["']?$"#).unwrap();
            let already_downloaded_regex = Regex::new(r#"\[download\]\s+(.+?)\s+has already been downloaded"#).unwrap();

            let mut final_output_path: Option<String> = None;
            let mut detected_title: Option<String> = None;
            let mut last_error_line = String::new();
            let mut stream_index: usize = 0;
            let mut last_raw_percent: f32 = 0.0;
            let mut last_downloaded_bytes: u64 = 0;
            let mut max_effective_percent: f32 = 0.0;
            let mut total_bytes_accum: u64 = 0;
            let mut last_total_size = "-".to_string();

            let mut stdout_done = false;
            let mut stderr_done = false;

            while !stdout_done || !stderr_done {
                if Self::is_cancelled(&task_state, &task_item_id).await {
                    if let Some(pid) = child.id() {
                        Self::kill_process_tree(pid);
                    }
                    break;
                }
                tokio::select! {
                    line_res = stdout_reader.next_line(), if !stdout_done => {
                        match line_res {
                            Ok(Some(line)) => {
                                if Self::is_cancelled(&task_state, &task_item_id).await {
                                    break;
                                }
                                if let Some(clean_title) = line.strip_prefix("omnibolic_title:") {
                                    let t = clean_title.trim().to_string();
                                    if !t.is_empty() {
                                        detected_title = Some(t.clone());
                                        {
                                            let mut items = task_state.items.lock().await;
                                            if let Some(item) = items.get_mut(&task_item_id) {
                                                if item.status == "cancelled" {
                                                    break;
                                                }
                                                item.status = "downloading".to_string();
                                                item.title = t.clone();
                                            }
                                        }
                                        let payload = DownloadProgressPayload {
                                            id: task_item_id.clone(),
                                            platform: Some(task_site_id.clone()),
                                            progress: max_effective_percent,
                                            speed: "0B/s".to_string(),
                                            eta: "Starting...".to_string(),
                                            total_size: last_total_size.clone(),
                                            status: "downloading".to_string(),
                                            title: Some(t),
                                            error_message: None,
                                            output_path: final_output_path.clone(),
                                            thumbnail_url: None,
                                            is_gallery: Some(false),
                                            gallery_count: None,
                                            batch_progress: None,
                                        };
                                        let _ = task_app_handle.emit("download:progress", &payload);
                                    }
                                } else if let Some(after_path) = line.strip_prefix("omnibolic_path:") {
                                    let p = after_path.trim().to_string();
                                    if !p.is_empty() {
                                        final_output_path = Some(p.clone());
                                        if detected_title.is_none() {
                                            if let Some(fname) = Path::new(&p).file_stem().and_then(|n| n.to_str()) {
                                                detected_title = Some(fname.to_string());
                                            }
                                        }
                                    }
                                } else if let Some(prog_raw) = line.strip_prefix("omnibolic_prog:") {
                                    if let Some(parsed) = Self::parse_ytdlp_progress_line(prog_raw) {
                                        // Detect transition from video stream -> audio stream in multi-stream downloads
                                        if !is_audio_only
                                            && ((last_raw_percent >= 98.0 && parsed.percent < 50.0)
                                                || (last_downloaded_bytes > 4096 && parsed.downloaded_bytes < last_downloaded_bytes / 2))
                                        {
                                            stream_index += 1;
                                        }
                                        last_raw_percent = parsed.percent;
                                        last_downloaded_bytes = parsed.downloaded_bytes;
                                        total_bytes_accum = total_bytes_accum.max(parsed.downloaded_bytes);
                                        if parsed.total_size != "-" {
                                            last_total_size = parsed.total_size.clone();
                                        }

                                        let scaled = if is_audio_only {
                                            (parsed.percent * 0.96).min(96.0)
                                        } else if stream_index == 0 {
                                            (parsed.percent * 0.92).min(92.0)
                                        } else {
                                            (92.0 + parsed.percent * 0.05).min(97.0)
                                        };
                                        let effective = scaled.max(max_effective_percent);
                                        max_effective_percent = effective;

                                        let still_active = {
                                            let mut items = task_state.items.lock().await;
                                            if let Some(item) = items.get_mut(&task_item_id) {
                                                if item.status == "cancelled" {
                                                    false
                                                } else {
                                                    item.status = "downloading".to_string();
                                                    item.progress = effective;
                                                    item.speed = parsed.speed.clone();
                                                    item.eta = parsed.eta.clone();
                                                    item.total_size = last_total_size.clone();
                                                    item.downloaded_bytes = parsed.downloaded_bytes;
                                                    true
                                                }
                                            } else {
                                                false
                                            }
                                        };
                                        if !still_active {
                                            break;
                                        }

                                        let payload = DownloadProgressPayload {
                                            id: task_item_id.clone(),
                                            platform: Some(task_site_id.clone()),
                                            progress: effective,
                                            speed: parsed.speed,
                                            eta: parsed.eta,
                                            total_size: last_total_size.clone(),
                                            status: "downloading".to_string(),
                                            title: detected_title.clone(),
                                            error_message: None,
                                            output_path: final_output_path.clone(),
                                            thumbnail_url: None,
                                            is_gallery: Some(false),
                                            gallery_count: None,
                                            batch_progress: None,
                                        };
                                        let _ = task_app_handle.emit("download:progress", &payload);
                                    }
                                } else if let Some(pp_status) = line.strip_prefix("omnibolic_pp:") {
                                    if pp_status.trim() == "started" || pp_status.trim() == "processing" {
                                        let pp_percent = max_effective_percent.max(97.5);
                                        max_effective_percent = pp_percent;
                                        let eta_label = if is_audio_only { "Converting..." } else { "Merging..." };
                                        let payload = DownloadProgressPayload {
                                            id: task_item_id.clone(),
                                            platform: Some(task_site_id.clone()),
                                            progress: pp_percent,
                                            speed: "Processing".to_string(),
                                            eta: eta_label.to_string(),
                                            total_size: last_total_size.clone(),
                                            status: "downloading".to_string(),
                                            title: detected_title.clone(),
                                            error_message: None,
                                            output_path: final_output_path.clone(),
                                            thumbnail_url: None,
                                            is_gallery: Some(false),
                                            gallery_count: None,
                                            batch_progress: None,
                                        };
                                        let _ = task_app_handle.emit("download:progress", &payload);
                                    }
                                } else if let Some(caps) = merger_regex.captures(&line) {
                                    if let Some(path_match) = caps.get(1) {
                                        let p = path_match.as_str().trim().to_string();
                                        final_output_path = Some(p.clone());
                                        if detected_title.is_none() {
                                            if let Some(fname) = Path::new(&p).file_stem().and_then(|n| n.to_str()) {
                                                detected_title = Some(fname.to_string());
                                            }
                                        }
                                    }
                                } else if let Some(caps) = already_downloaded_regex.captures(&line) {
                                    if let Some(path_match) = caps.get(1) {
                                        let p = path_match.as_str().trim().to_string();
                                        final_output_path = Some(p.clone());
                                        if detected_title.is_none() {
                                            if let Some(fname) = Path::new(&p).file_stem().and_then(|n| n.to_str()) {
                                                detected_title = Some(fname.to_string());
                                            }
                                        }
                                    }
                                } else if let Some(caps) = destination_regex.captures(&line) {
                                    if let Some(path_match) = caps.get(1) {
                                        let p = path_match.as_str().trim().to_string();
                                        if !p.contains(".fdash-") && !p.contains(".fhls-") && !p.ends_with(".part") && !p.ends_with(".ytdl") {
                                            final_output_path = Some(p.clone());
                                            if detected_title.is_none() {
                                                if let Some(fname) = Path::new(&p).file_stem().and_then(|n| n.to_str()) {
                                                    detected_title = Some(fname.to_string());
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            _ => { stdout_done = true; }
                        }
                    }
                    err_res = stderr_reader.next_line(), if !stderr_done => {
                        match err_res {
                            Ok(Some(err_line)) => {
                                if err_line.contains("ERROR:") {
                                    last_error_line = Self::sanitize_ytdlp_error(&err_line);
                                }
                            }
                            _ => { stderr_done = true; }
                        }
                    }
                }
            }

            let exit_status = child.wait().await;

            // Remove running PID
            {
                let mut procs = task_state.running_processes.lock().await;
                procs.remove(&task_item_id);
            }

            // Cleanup temp cookies file if created
            if let Some(ref c_file) = cookie_file_path {
                let _ = tokio::fs::remove_file(c_file).await;
            }

            if Self::is_cancelled(&task_state, &task_item_id).await {
                let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                return;
            }

            match exit_status {
                Ok(s) if s.success() => {
                    // Fallback to resolve output path if yt-dlp did not output after_move line
                    if final_output_path.is_none() {
                        if let Some(ref t) = detected_title {
                            let expected = output_dir.join(format!("{}.{}", t, options.file_type));
                            if expected.exists() {
                                final_output_path = Some(expected.to_string_lossy().to_string());
                            }
                        }
                    }

                    // Ensure MP4/MOV outputs use QuickTime-compatible codecs (H.264/HEVC + AAC)
                    if !is_audio_only && matches!(file_type.as_str(), "mp4" | "mov") {
                        if let Some(ref out_str) = final_output_path {
                            let out_path = Path::new(out_str);
                            if out_path.exists() {
                                Self::ensure_compatible_mp4_mov(
                                    out_path,
                                    &file_type,
                                    &options.video_codec,
                                    &task_app_handle,
                                    &task_item_id,
                                    detected_title.as_deref(),
                                )
                                .await;
                            }
                        }
                    }

                    let was_cancelled = {
                        let mut items = task_state.items.lock().await;
                        if let Some(item) = items.get_mut(&task_item_id) {
                            if item.status == "cancelled" {
                                true
                            } else {
                                item.status = "completed".to_string();
                                item.progress = 100.0;
                                item.speed = "0B/s".to_string();
                                item.eta = "Done".to_string();
                                if let Some(ref p) = final_output_path {
                                    item.output_path = Some(p.clone());
                                }
                                if let Some(ref t) = detected_title {
                                    item.title = t.clone();
                                } else if let Some(ref p) = final_output_path {
                                    if let Some(fname) = Path::new(p).file_stem().and_then(|n| n.to_str()) {
                                        item.title = fname.to_string();
                                    }
                                }
                                false
                            }
                        } else {
                            false
                        }
                    };
                    let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                    if was_cancelled || Self::is_cancelled(&task_state, &task_item_id).await {
                        return;
                    }
                    task_state.persist_history().await;

                    // Send native desktop notification if enabled
                    let notif_body = detected_title.as_deref().unwrap_or("Media File Ready");
                    Self::send_completion_notification(
                        &task_app_handle,
                        settings.send_notifications,
                        "Download Complete",
                        notif_body,
                    );

                    let payload = DownloadProgressPayload {
                        id: task_item_id.clone(),
                        platform: Some(task_site_id.clone()),
                        progress: 100.0,
                        speed: "0B/s".to_string(),
                        eta: "Done".to_string(),
                        total_size: last_total_size,
                        status: "completed".to_string(),
                        title: detected_title,
                        error_message: None,
                        output_path: final_output_path,
                        thumbnail_url: None,
                        is_gallery: Some(false),
                        gallery_count: None,
                        batch_progress: None,
                    };
                    let _ = task_app_handle.emit("download:progress", &payload);
                }
                Ok(s) => {
                    let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                    let err_msg = if !last_error_line.is_empty() {
                        last_error_line
                    } else {
                        format!("Download process exited with code {:?}", s.code())
                    };
                    Self::update_item_error(&task_state, &task_app_handle, &task_item_id, err_msg).await;
                }
                Err(e) => {
                    let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                    Self::update_item_error(&task_state, &task_app_handle, &task_item_id, format!("Process error: {}", e)).await;
                }
            }
        });

        Ok(item_id)
    }

    /// Returns true if the download item has been cancelled by the user.
    pub async fn is_cancelled(state: &Arc<DownloaderState>, id: &str) -> bool {
        state.cancelled_ids.lock().await.contains(id)
    }

    /// Terminates a spawned downloader process and its entire child tree (e.g. PyInstaller worker, ffmpeg, deno).
    pub fn kill_process_tree(pid: u32) {
        #[cfg(unix)]
        {
            let _ = std::process::Command::new("kill")
                .args(["-9", &format!("-{}", pid)])
                .output();
            let _ = std::process::Command::new("kill")
                .args(["-9", &pid.to_string()])
                .output();
        }
        #[cfg(windows)]
        {
            let mut tk = std::process::Command::new("taskkill");
            Self::apply_no_window_std(&mut tk);
            let _ = tk.args(["/F", "/T", "/PID", &pid.to_string()]).output();
        }
    }

    /// Cancels a running or queued download
    pub async fn cancel_download(
        state: Arc<DownloaderState>,
        app_handle: &AppHandle,
        id: &str,
    ) -> Result<(), String> {
        {
            let mut cancelled = state.cancelled_ids.lock().await;
            cancelled.insert(id.to_string());
        }
        state.slot_notify.notify_waiters();

        let pid_opt = {
            let mut procs = state.running_processes.lock().await;
            procs.remove(id)
        };

        if let Some(pid) = pid_opt {
            let _ = tokio::task::spawn_blocking(move || {
                Self::kill_process_tree(pid);
            })
            .await;
        }
        let _ = tokio::fs::remove_dir_all(app_paths::cache_temp_dir().join(id)).await;

        let platform_opt = {
            let mut items = state.items.lock().await;
            if let Some(item) = items.get_mut(id) {
                if item.status == "cancelled" {
                    return Ok(());
                }
                if item.status == "downloading" || item.status == "queued" {
                    item.status = "cancelled".to_string();
                    item.speed = "0B/s".to_string();
                    item.eta = "-".to_string();
                    item.error_message = Some("Download cancelled by user".to_string());
                    Some(item.platform.clone())
                } else {
                    return Err(format!("Download {} is not active", id));
                }
            } else {
                return Err(format!("Download {} is not active", id));
            }
        };
        state.persist_history().await;

        let payload = DownloadProgressPayload {
            id: id.to_string(),
            platform: platform_opt,
            progress: 0.0,
            speed: "0B/s".to_string(),
            eta: "-".to_string(),
            total_size: "-".to_string(),
            status: "cancelled".to_string(),
            title: None,
            error_message: Some("Download cancelled by user".to_string()),
            output_path: None,
            thumbnail_url: None,
            is_gallery: Some(false),
            gallery_count: None,
            batch_progress: None,
        };
        let _ = app_handle.emit("download:progress", &payload);
        Ok(())
    }

    async fn update_item_error(
        state: &Arc<DownloaderState>,
        app_handle: &AppHandle,
        id: &str,
        err_msg: String,
    ) {
        let was_cancelled = {
            let cancelled = state.cancelled_ids.lock().await;
            cancelled.contains(id)
        };
        if was_cancelled {
            return;
        }

        let platform_opt = {
            let mut items = state.items.lock().await;
            if let Some(item) = items.get_mut(id) {
                item.status = "error".to_string();
                item.error_message = Some(err_msg.clone());
                Some(item.platform.clone())
            } else {
                None
            }
        };
        state.persist_history().await;

        let payload = DownloadProgressPayload {
            id: id.to_string(),
            platform: platform_opt,
            progress: 0.0,
            speed: "0B/s".to_string(),
            eta: "-".to_string(),
            total_size: "-".to_string(),
            status: "error".to_string(),
            title: None,
            error_message: Some(err_msg),
            output_path: None,
            thumbnail_url: None,
            is_gallery: Some(false),
            gallery_count: None,
            batch_progress: None,
        };
        let _ = app_handle.emit("download:progress", &payload);
    }

    /// Parses a pipe-delimited `yt-dlp` progress line (`omnibolic_prog:...` suffix).
    pub fn parse_ytdlp_progress_line(raw: &str) -> Option<ParsedYtdlpProgress> {
        let parts: Vec<&str> = raw.split('|').collect();
        if parts.len() < 6 {
            return None;
        }

        let downloaded_bytes: u64 = parts[5].trim().parse().unwrap_or(0);
        let total_bytes: u64 = parts.get(6).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        let total_est: u64 = parts.get(7).and_then(|s| s.trim().parse().ok()).unwrap_or(0);

        let pct_str = parts[0].trim().trim_end_matches('%').trim();
        let mut percent = pct_str.parse::<f32>().ok().filter(|v| v.is_finite());
        if percent.is_none() {
            let denom = if total_bytes > 0 { total_bytes } else { total_est };
            if denom > 0 {
                percent = Some(((downloaded_bytes as f64 / denom as f64) * 100.0) as f32);
            }
        }
        let percent = percent.unwrap_or(0.0).clamp(0.0, 100.0);

        let is_na = |s: &str| {
            let t = s.trim();
            t.is_empty() || t.eq_ignore_ascii_case("NA") || t.eq_ignore_ascii_case("N/A") || t.eq_ignore_ascii_case("Unknown") || t.eq_ignore_ascii_case("Unknown B/s")
        };

        let total_size = if !is_na(parts[1]) {
            parts[1].trim().to_string()
        } else if !is_na(parts[2]) {
            parts[2].trim().to_string()
        } else if total_bytes > 0 {
            Self::format_bytes(total_bytes)
        } else if total_est > 0 {
            format!("~{}", Self::format_bytes(total_est))
        } else {
            "-".to_string()
        };

        let speed = if !is_na(parts[3]) {
            parts[3].trim().to_string()
        } else {
            "-".to_string()
        };

        let eta = if !is_na(parts[4]) {
            parts[4].trim().to_string()
        } else {
            "-".to_string()
        };

        Some(ParsedYtdlpProgress {
            percent,
            total_size,
            speed,
            eta,
            downloaded_bytes,
        })
    }

    /// Builds a PATH string containing Omnibolic's managed bin dir, Homebrew/local tool paths, and system PATH.
    pub fn build_enriched_path() -> String {
        let mut dirs_list: Vec<PathBuf> = Vec::new();
        if let Some(managed) = Self::managed_bin_dir() {
            dirs_list.push(managed);
        }

        #[cfg(not(target_os = "windows"))]
        {
            dirs_list.push(PathBuf::from("/opt/homebrew/bin"));
            dirs_list.push(PathBuf::from("/opt/homebrew/sbin"));
            dirs_list.push(PathBuf::from("/usr/local/bin"));
            if let Some(home) = dirs::home_dir() {
                dirs_list.push(home.join(".deno").join("bin"));
                dirs_list.push(home.join(".local").join("bin"));
                dirs_list.push(home.join(".cargo").join("bin"));
            }
        }

        #[cfg(target_os = "windows")]
        {
            if Self::allow_system_path() {
                if let Some(existing) = std::env::var_os("PATH") {
                    for p in std::env::split_paths(&existing) {
                        if !p.as_os_str().is_empty() && !dirs_list.iter().any(|d| d == &p) {
                            dirs_list.push(p);
                        }
                    }
                }
            }
        }

        #[cfg(not(target_os = "windows"))]
        if let Some(existing) = std::env::var_os("PATH") {
            for p in std::env::split_paths(&existing) {
                if !p.as_os_str().is_empty() && !dirs_list.iter().any(|d| d == &p) {
                    dirs_list.push(p);
                }
            }
        }

        std::env::join_paths(dirs_list)
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    }

    /// Configures a yt-dlp child Command with enriched PATH, plain-text logs, JS runtime, and appropriate User-Agent.
    fn configure_ytdlp_command(cmd: &mut Command, url: &str) {
        Self::apply_no_window(cmd);
        cmd.env("PATH", Self::build_enriched_path());
        cmd.arg("--no-color");

        if let Some(deno_bin) = Self::resolve_binary("deno") {
            cmd.args(["--js-runtimes", &format!("deno:{}", deno_bin.display())]);
        } else if let Some(node_bin) = Self::resolve_binary("node") {
            cmd.args(["--js-runtimes", &format!("node:{}", node_bin.display())]);
        }

        // Preserve yt-dlp's matched per-client User-Agent on YouTube; use desktop Chrome UA elsewhere
        if Self::detect_site_from_url(url) != "youtube" {
            cmd.args([
                "--user-agent",
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36",
            ]);
        }
    }

    /// Strips ANSI escape sequences and surfaces concise ERROR details from yt-dlp stderr.
    pub fn sanitize_ytdlp_error(raw: &str) -> String {
        let ansi_re = Regex::new(r"\x1b\[[0-9;]*[A-Za-z]").unwrap();
        let stripped = ansi_re.replace_all(raw, "");
        let error_lines: Vec<&str> = stripped
            .lines()
            .map(|l| l.trim())
            .filter(|l| l.starts_with("ERROR:") || l.contains(" ERROR:"))
            .collect();

        if !error_lines.is_empty() {
            return error_lines.join("\n");
        }

        let clean_lines: Vec<&str> = stripped
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && !l.starts_with("requests = [JsChallengeRequest"))
            .take(6)
            .collect();

        if clean_lines.is_empty() {
            "Could not retrieve media info from URL".to_string()
        } else {
            clean_lines.join("\n")
        }
    }

    /// Builds a yt-dlp `-f` format selector prioritizing the requested codec and height cap.
    pub fn build_video_format_selector(height: u32, video_codec: &str) -> String {
        let h_cap = if height > 0 {
            format!("[height<={}]", height)
        } else {
            String::new()
        };

        match video_codec {
            "h264" => format!(
                "bv*[vcodec~='^(avc1|h264)']{h_cap}+ba[acodec^=mp4a]/bv*[vcodec~='^(avc1|h264)']{h_cap}+ba/bv*{h_cap}+ba/bv*+ba/best"
            ),
            "hevc" => format!(
                "bv*[vcodec~='^(hvc1|hev1|hevc)']{h_cap}+ba[acodec^=mp4a]/bv*[vcodec~='^(hvc1|hev1|hevc)']{h_cap}+ba/bv*{h_cap}+ba/bv*+ba/best"
            ),
            "vp9" => format!("bv*[vcodec^=vp9]{h_cap}+ba/bv*{h_cap}+ba/bv*+ba/best"),
            "av1" => format!("bv*[vcodec^=av01]{h_cap}+ba/bv*{h_cap}+ba/bv*+ba/best"),
            _ => {
                if height > 0 {
                    format!("bv*{h_cap}+ba/bv*+ba/best")
                } else {
                    "bv*+ba/best".to_string()
                }
            }
        }
    }

    /// Inspects MP4/MOV stream metadata and transcodes incompatible streams (like VP9/AV1/Opus)
    /// to QuickTime/macOS-native H.264/HEVC + AAC using hardware acceleration when available.
    async fn ensure_compatible_mp4_mov(
        file_path: &Path,
        file_type: &str,
        requested_vcodec: &str,
        app_handle: &AppHandle,
        item_id: &str,
        title: Option<&str>,
    ) {
        let Some(ffprobe_bin) = Self::resolve_binary("ffprobe") else { return; };
        let Some(ffmpeg_bin) = Self::resolve_binary("ffmpeg") else { return; };

        let mut probe_cmd = Command::new(&ffprobe_bin);
        Self::apply_no_window(&mut probe_cmd);
        let probe_out = probe_cmd
            .args([
                "-v",
                "quiet",
                "-print_format",
                "json",
                "-show_streams",
            ])
            .arg(file_path)
            .output()
            .await;

        let Ok(out) = probe_out else { return; };
        if !out.status.success() {
            return;
        }

        let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
            return;
        };
        let Some(streams) = json["streams"].as_array() else {
            return;
        };

        let Some(plan) = plan_mp4_mov_compatibility(streams, file_type, requested_vcodec) else {
            return;
        };

        let payload = DownloadProgressPayload {
            id: item_id.to_string(),
            platform: None,
            progress: 99.0,
            speed: "Optimizing".to_string(),
            eta: "QuickTime Sync...".to_string(),
            total_size: "-".to_string(),
            status: "downloading".to_string(),
            title: title.map(|s| s.to_string()),
            error_message: None,
            output_path: Some(file_path.to_string_lossy().to_string()),
            thumbnail_url: None,
            is_gallery: Some(false),
            gallery_count: None,
            batch_progress: None,
        };
        let _ = app_handle.emit("download:progress", &payload);

        let ext = file_path.extension().and_then(|s| s.to_str()).unwrap_or(file_type);
        let stem = file_path.file_stem().and_then(|s| s.to_str()).unwrap_or("video");
        let tmp_path = file_path.with_file_name(format!(".{}.omnibolic_qt_tmp.{}", stem, ext));

        let succeeded = Self::run_ffmpeg_compat_pass(&ffmpeg_bin, file_path, &tmp_path, &plan, true).await
            || Self::run_ffmpeg_compat_pass(&ffmpeg_bin, file_path, &tmp_path, &plan, false).await;

        if succeeded {
            if let Ok(meta) = tokio::fs::metadata(&tmp_path).await {
                if meta.len() > 0 {
                    if tokio::fs::rename(&tmp_path, file_path).await.is_ok() {
                        return;
                    }
                }
            }
        }
        let _ = tokio::fs::remove_file(&tmp_path).await;
    }

    #[cfg(target_os = "windows")]
    fn probe_windows_hw_encoders(ffmpeg_bin: &Path) -> (Option<&'static str>, Option<&'static str>) {
        *WINDOWS_HW_ENCODERS.get_or_init(|| {
            let mut cmd = std::process::Command::new(ffmpeg_bin);
            Self::apply_no_window_std(&mut cmd);
            let Ok(out) = cmd.args(["-hide_banner", "-encoders"]).output() else {
                return (None, None);
            };
            let list = String::from_utf8_lossy(&out.stdout);
            let h264 = if list.contains("h264_nvenc") {
                Some("h264_nvenc")
            } else if list.contains("h264_qsv") {
                Some("h264_qsv")
            } else if list.contains("h264_amf") {
                Some("h264_amf")
            } else {
                None
            };
            let hevc = if list.contains("hevc_nvenc") {
                Some("hevc_nvenc")
            } else if list.contains("hevc_qsv") {
                Some("hevc_qsv")
            } else if list.contains("hevc_amf") {
                Some("hevc_amf")
            } else {
                None
            };
            (h264, hevc)
        })
    }

    async fn run_ffmpeg_compat_pass(
        ffmpeg_bin: &Path,
        src: &Path,
        dst: &Path,
        plan: &TranscodePlan,
        prefer_hardware: bool,
    ) -> bool {
        // Software fallback only differs when transcoding video
        if !prefer_hardware && !matches!(plan.video_action, VideoAction::TranscodeH264 | VideoAction::TranscodeHevc) {
            return false;
        }

        let mut args: Vec<String> = vec![
            "-y".to_string(),
            "-i".to_string(),
            src.to_string_lossy().to_string(),
            "-map".to_string(),
            "0".to_string(),
            "-c".to_string(),
            "copy".to_string(),
        ];

        let v_sel = format!("v:{}", plan.video_ordinal);
        match plan.video_action {
            VideoAction::Copy => {}
            VideoAction::Retag(tag) => {
                args.push(format!("-tag:{}", v_sel));
                args.push(tag.to_string());
            }
            VideoAction::TranscodeH264 => {
                let encoder = if prefer_hardware && cfg!(target_os = "macos") {
                    "h264_videotoolbox"
                } else {
                    #[cfg(target_os = "windows")]
                    {
                        if prefer_hardware {
                            Self::probe_windows_hw_encoders(ffmpeg_bin)
                                .0
                                .unwrap_or("libx264")
                        } else {
                            "libx264"
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        "libx264"
                    }
                };
                args.push(format!("-c:{}", v_sel));
                args.push(encoder.to_string());
                match encoder {
                    "h264_videotoolbox" => {
                        args.push("-q:v".to_string());
                        args.push("50".to_string());
                    }
                    "h264_nvenc" => {
                        args.push("-preset".to_string());
                        args.push("p4".to_string());
                        args.push("-cq".to_string());
                        args.push("20".to_string());
                    }
                    "h264_qsv" => {
                        args.push("-global_quality".to_string());
                        args.push("20".to_string());
                    }
                    "h264_amf" => {
                        args.push("-rc".to_string());
                        args.push("cqp".to_string());
                        args.push("-qp_i".to_string());
                        args.push("20".to_string());
                        args.push("-qp_p".to_string());
                        args.push("20".to_string());
                    }
                    _ => {
                        args.push("-crf".to_string());
                        args.push("20".to_string());
                        args.push("-preset".to_string());
                        args.push("veryfast".to_string());
                    }
                }
                args.push(format!("-pix_fmt:{}", v_sel));
                args.push("yuv420p".to_string());
                args.push(format!("-tag:{}", v_sel));
                args.push("avc1".to_string());
            }
            VideoAction::TranscodeHevc => {
                let encoder = if prefer_hardware && cfg!(target_os = "macos") {
                    "hevc_videotoolbox"
                } else {
                    #[cfg(target_os = "windows")]
                    {
                        if prefer_hardware {
                            Self::probe_windows_hw_encoders(ffmpeg_bin)
                                .1
                                .unwrap_or("libx265")
                        } else {
                            "libx265"
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        "libx265"
                    }
                };
                args.push(format!("-c:{}", v_sel));
                args.push(encoder.to_string());
                match encoder {
                    "hevc_videotoolbox" => {
                        args.push("-q:v".to_string());
                        args.push("55".to_string());
                    }
                    "hevc_nvenc" => {
                        args.push("-preset".to_string());
                        args.push("p4".to_string());
                        args.push("-cq".to_string());
                        args.push("22".to_string());
                    }
                    "hevc_qsv" => {
                        args.push("-global_quality".to_string());
                        args.push("22".to_string());
                    }
                    "hevc_amf" => {
                        args.push("-rc".to_string());
                        args.push("cqp".to_string());
                        args.push("-qp_i".to_string());
                        args.push("22".to_string());
                        args.push("-qp_p".to_string());
                        args.push("22".to_string());
                    }
                    _ => {
                        args.push("-crf".to_string());
                        args.push("22".to_string());
                        args.push("-preset".to_string());
                        args.push("veryfast".to_string());
                    }
                }
                args.push(format!("-tag:{}", v_sel));
                args.push("hvc1".to_string());
            }
        }

        if plan.transcode_audio_to_aac {
            args.push("-c:a".to_string());
            args.push("aac".to_string());
            args.push("-b:a".to_string());
            args.push("192k".to_string());
        }

        args.push("-movflags".to_string());
        args.push("+faststart".to_string());
        args.push(dst.to_string_lossy().to_string());

        let mut ff_cmd = Command::new(ffmpeg_bin);
        Self::apply_no_window(&mut ff_cmd);
        ff_cmd
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum VideoAction {
    Copy,
    Retag(&'static str),
    TranscodeH264,
    TranscodeHevc,
}

#[derive(Debug, PartialEq, Eq)]
struct TranscodePlan {
    video_ordinal: usize,
    video_action: VideoAction,
    transcode_audio_to_aac: bool,
}

/// Determines whether an MP4/MOV file needs codec normalization for native macOS/QuickTime playback.
fn plan_mp4_mov_compatibility(
    streams: &[serde_json::Value],
    file_type: &str,
    requested_vcodec: &str,
) -> Option<TranscodePlan> {
    if !matches!(file_type, "mp4" | "mov") {
        return None;
    }
    if file_type == "mp4" && matches!(requested_vcodec, "vp9" | "av1") {
        return None;
    }

    let mut primary_video: Option<(usize, &str, &str, &str)> = None;
    for (v_ord, stream) in streams
        .iter()
        .filter(|s| s["codec_type"].as_str() == Some("video"))
        .enumerate()
    {
        if stream["disposition"]["attached_pic"].as_i64().unwrap_or(0) == 0 {
            let codec = stream["codec_name"].as_str().unwrap_or("");
            let tag = stream["codec_tag_string"].as_str().unwrap_or("");
            let pix_fmt = stream["pix_fmt"].as_str().unwrap_or("");
            primary_video = Some((v_ord, codec, tag, pix_fmt));
            break;
        }
    }

    let (video_ordinal, video_action) = match primary_video {
        Some((ord, codec, tag, pix_fmt)) => {
            let is_8bit_420 = pix_fmt.is_empty() || matches!(pix_fmt, "yuv420p" | "yuvj420p");
            let is_hevc_pix = is_8bit_420 || pix_fmt == "yuv420p10le";

            let action = if requested_vcodec == "hevc" {
                if codec == "hevc" && is_hevc_pix {
                    if tag == "hvc1" { VideoAction::Copy } else { VideoAction::Retag("hvc1") }
                } else {
                    VideoAction::TranscodeHevc
                }
            } else if requested_vcodec == "any" && codec == "hevc" && is_hevc_pix {
                if tag == "hvc1" { VideoAction::Copy } else { VideoAction::Retag("hvc1") }
            } else if codec == "h264" && is_8bit_420 {
                if tag == "avc1" { VideoAction::Copy } else { VideoAction::Retag("avc1") }
            } else {
                VideoAction::TranscodeH264
            };
            (ord, action)
        }
        None => (0, VideoAction::Copy),
    };

    let audio_codec = streams
        .iter()
        .find(|s| s["codec_type"].as_str() == Some("audio"))
        .and_then(|s| s["codec_name"].as_str());

    let transcode_audio_to_aac = match audio_codec {
        Some(ac) => !matches!(
            ac,
            "aac" | "mp3" | "alac" | "ac3" | "eac3" | "pcm_s16le" | "pcm_s24le" | "pcm_s16be" | "pcm_s24be"
        ),
        None => false,
    };

    if video_action == VideoAction::Copy && !transcode_audio_to_aac {
        return None;
    }

    Some(TranscodePlan {
        video_ordinal,
        video_action,
        transcode_audio_to_aac,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_video_format_selector() {
        let h264_1080 = Downloader::build_video_format_selector(1080, "h264");
        assert!(h264_1080.contains("avc1|h264"));
        assert!(h264_1080.contains("[height<=1080]"));

        let hevc_best = Downloader::build_video_format_selector(0, "hevc");
        assert!(hevc_best.contains("hvc1|hev1|hevc"));
        assert!(!hevc_best.contains("height<="));
    }

    #[test]
    fn test_plan_mp4_mov_compatibility_vp9_instagram() {
        let streams = vec![
            serde_json::json!({
                "codec_type": "video",
                "codec_name": "vp9",
                "codec_tag_string": "vp09",
                "pix_fmt": "yuv420p",
                "disposition": { "attached_pic": 0 }
            }),
            serde_json::json!({
                "codec_type": "audio",
                "codec_name": "aac",
                "codec_tag_string": "mp4a"
            }),
            serde_json::json!({
                "codec_type": "video",
                "codec_name": "mjpeg",
                "pix_fmt": "yuvj420p",
                "disposition": { "attached_pic": 1 }
            }),
        ];

        assert_eq!(
            plan_mp4_mov_compatibility(&streams, "mp4", "h264"),
            Some(TranscodePlan {
                video_ordinal: 0,
                video_action: VideoAction::TranscodeH264,
                transcode_audio_to_aac: false,
            })
        );
        assert_eq!(
            plan_mp4_mov_compatibility(&streams, "mp4", "any"),
            Some(TranscodePlan {
                video_ordinal: 0,
                video_action: VideoAction::TranscodeH264,
                transcode_audio_to_aac: false,
            })
        );
        assert_eq!(plan_mp4_mov_compatibility(&streams, "mp4", "vp9"), None);
        assert_eq!(plan_mp4_mov_compatibility(&streams, "mkv", "h264"), None);
    }

    #[test]
    fn test_plan_mp4_already_compatible() {
        let streams = vec![
            serde_json::json!({
                "codec_type": "video",
                "codec_name": "h264",
                "codec_tag_string": "avc1",
                "pix_fmt": "yuv420p",
                "disposition": { "attached_pic": 0 }
            }),
            serde_json::json!({
                "codec_type": "audio",
                "codec_name": "aac",
                "codec_tag_string": "mp4a"
            }),
        ];
        assert_eq!(plan_mp4_mov_compatibility(&streams, "mp4", "h264"), None);
    }

    #[test]
    fn test_plan_mp4_opus_audio_needs_aac() {
        let streams = vec![
            serde_json::json!({
                "codec_type": "video",
                "codec_name": "h264",
                "codec_tag_string": "avc1",
                "pix_fmt": "yuv420p",
                "disposition": { "attached_pic": 0 }
            }),
            serde_json::json!({
                "codec_type": "audio",
                "codec_name": "opus"
            }),
        ];
        assert_eq!(
            plan_mp4_mov_compatibility(&streams, "mp4", "h264"),
            Some(TranscodePlan {
                video_ordinal: 0,
                video_action: VideoAction::Copy,
                transcode_audio_to_aac: true,
            })
        );
    }

    #[test]
    fn test_sanitize_ytdlp_error_strips_ansi_and_prioritizes_error() {
        let raw = "WARNING: \x1b[0m\x1b[1m\x1b[31merror\x1b[0m: something\nrequests = [JsChallengeRequest(...)]\nERROR: [youtube] 65UdALp5q7Q: Video unavailable";
        assert_eq!(
            Downloader::sanitize_ytdlp_error(raw),
            "ERROR: [youtube] 65UdALp5q7Q: Video unavailable"
        );
    }

    #[test]
    fn test_build_enriched_path_contains_platform_bins() {
        let enriched = Downloader::build_enriched_path();
        #[cfg(not(target_os = "windows"))]
        assert!(enriched.contains("/opt/homebrew/bin"));
        #[cfg(target_os = "windows")]
        assert!(enriched.contains("Omnibolic") || enriched.contains("data"));
    }

    #[test]
    fn test_parse_ytdlp_progress_line_variants() {
        let line1 = "  0.5%| 218.53KiB|       N/A| Unknown B/s|Unknown|1024|223779|NA";
        let p1 = Downloader::parse_ytdlp_progress_line(line1).unwrap();
        assert!((p1.percent - 0.5).abs() < 0.01);
        assert_eq!(p1.total_size, "218.53KiB");
        assert_eq!(p1.speed, "-");
        assert_eq!(p1.eta, "-");
        assert_eq!(p1.downloaded_bytes, 1024);

        let line2 = " 42.7%|NA|~124.50MiB|  13.28MiB/s|00:08|55000000|NA|130547712";
        let p2 = Downloader::parse_ytdlp_progress_line(line2).unwrap();
        assert!((p2.percent - 42.7).abs() < 0.01);
        assert_eq!(p2.total_size, "~124.50MiB");
        assert_eq!(p2.speed, "13.28MiB/s");
        assert_eq!(p2.eta, "00:08");
        assert_eq!(p2.downloaded_bytes, 55000000);

        let line3 = "N/A|NA|NA|   4.10MiB/s|00:15|500|1000|NA";
        let p3 = Downloader::parse_ytdlp_progress_line(line3).unwrap();
        assert!((p3.percent - 50.0).abs() < 0.1);
        assert_eq!(p3.total_size, "1000B");
        assert_eq!(p3.speed, "4.10MiB/s");
        assert_eq!(p3.eta, "00:15");
    }
}
