use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum BrowserType {
    Chrome,
    Brave,
    Edge,
    Arc,
    Vivaldi,
    Opera,
    OperaGX,
    Chromium,
    Firefox,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserProfile {
    pub id: String,
    pub browser_type: BrowserType,
    pub browser_name: String,
    pub profile_dir_name: String,
    pub display_name: String,
    pub user_name: Option<String>,
    pub data_dir: String,
    pub cookies_db_path: String,
    pub is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteSession {
    pub site_id: String,
    pub site_name: String,
    pub has_session: bool,
    pub account_id: Option<String>,
    pub account_handle: Option<String>,
    pub cookie_count: usize,
    pub last_checked: Option<String>,
    #[serde(default)]
    pub app_bound_encrypted: bool,
    #[serde(default)]
    pub v20_cookie_count: usize,
    #[serde(default)]
    pub v20_session_detected: bool,
    #[serde(default)]
    pub db_locked_by_browser: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteMatrixRow {
    pub site_id: String,
    pub site_name: String,
    pub site_domain: String,
    pub icon: String,
    pub selected_profile_id: Option<String>,
    pub valid_profiles: Vec<ProfileOption>,
    pub active_session: Option<SiteSession>,
    #[serde(default)]
    pub app_bound_blocked: bool,
    #[serde(default)]
    pub imported_cookie_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileOption {
    pub profile_id: String,
    pub label: String,
    pub browser_name: String,
    pub account_id: Option<String>,
    pub account_handle: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GalleryItem {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadOptions {
    pub url: String,
    pub file_type: String,           // "mp4", "webm", "mkv", "mp3", "opus", "flac", "wav", "m4a", "original", "jpg", "png", "webp"
    pub video_resolution: String,    // "best", "2160p", "1440p", "1080p", "720p", "480p", "360p"
    pub video_codec: String,         // "h264", "vp9", "av1", "any"
    pub audio_codec: String,         // "aac", "opus", "mp3", "flac", "any"
    pub download_subtitles: bool,
    pub subtitle_language: Option<String>,
    pub embed_subtitles: bool,
    pub subtitle_format: String,     // "srt", "vtt"
    pub download_thumbnail: bool,
    pub embed_thumbnail: bool,
    pub embed_metadata: bool,
    pub split_chapters: bool,
    pub sponsor_block: bool,
    pub custom_filename: Option<String>,
    pub additional_arguments: Option<String>,
    pub custom_save_folder: Option<String>,
    #[serde(default)]
    pub selected_indices: Option<Vec<usize>>,
    #[serde(default)]
    pub gallery_format: Option<String>,
    #[serde(default)]
    pub expected_count: Option<usize>,
}

impl Default for DownloadOptions {
    fn default() -> Self {
        Self {
            url: String::new(),
            file_type: "mp4".to_string(),
            video_resolution: "1080p".to_string(),
            video_codec: "h264".to_string(),
            audio_codec: "aac".to_string(),
            download_subtitles: false,
            subtitle_language: Some("en".to_string()),
            embed_subtitles: true,
            subtitle_format: "srt".to_string(),
            download_thumbnail: false,
            embed_thumbnail: false,
            embed_metadata: true,
            split_chapters: false,
            sponsor_block: false,
            custom_filename: None,
            additional_arguments: None,
            custom_save_folder: None,
            selected_indices: None,
            gallery_format: None,
            expected_count: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadItem {
    pub id: String,
    pub url: String,
    pub title: String,
    pub platform: String,
    pub status: String, // "queued" | "downloading" | "completed" | "error" | "cancelled"
    pub progress: f32,
    pub speed: String,
    pub eta: String,
    pub total_size: String,
    pub downloaded_bytes: u64,
    pub error_message: Option<String>,
    pub output_path: Option<String>,
    pub thumbnail_url: Option<String>,
    pub file_type: String,
    pub resolution: String,
    pub created_at: String,
    #[serde(default)]
    pub is_gallery: Option<bool>,
    #[serde(default)]
    pub gallery_count: Option<usize>,
    #[serde(default)]
    pub gallery_items: Option<Vec<GalleryItem>>,
    #[serde(default)]
    pub selected_indices: Option<Vec<usize>>,
    #[serde(default)]
    pub batch_progress: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaPreviewInfo {
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub duration: Option<String>,
    pub thumbnail: Option<String>,
    pub is_playlist: bool,
    #[serde(default)]
    pub is_gallery: Option<bool>,
    #[serde(default)]
    pub gallery_count: Option<usize>,
    #[serde(default)]
    pub gallery_items: Option<Vec<GalleryItem>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomPreset {
    pub id: String,
    pub name: String,
    pub file_type: String,
    pub video_resolution: String,
    pub video_codec: String,
    pub audio_codec: String,
    pub embed_subtitles: bool,
    pub subtitle_lang: Option<String>,
    pub subtitle_format: String,
    pub sponsor_block: bool,
    pub embed_metadata: bool,
    pub embed_thumbnail: bool,
}

fn default_true() -> bool {
    true
}

fn default_en() -> String {
    "en".to_string()
}

fn default_srt() -> String {
    "srt".to_string()
}

fn default_timeout() -> u32 {
    30
}

fn default_retries() -> u32 {
    10
}

fn default_idle_timeout_minutes() -> u32 {
    5
}

fn default_toolchain_mode() -> String {
    "managed".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub output_directory: String,
    pub default_file_type: String,        // "mp4", "mkv", "webm", "mp3", "m4a", "flac"
    pub default_video_resolution: String, // "best", "2160p", "1440p", "1080p", "720p"
    pub default_video_codec: String,      // "h264", "vp9", "av1", "any"
    pub default_audio_codec: String,      // "aac", "opus", "mp3", "flac", "any"
    pub download_thumbnails: bool,        // Standalone image suppression (false = no junk jpgs)
    pub embed_thumbnail: bool,
    pub embed_metadata: bool,
    #[serde(default = "default_true")]
    pub embed_chapters: bool,
    pub sponsor_block: bool,
    #[serde(default)]
    pub download_subtitles: bool,
    #[serde(default = "default_en")]
    pub subtitle_language: String,
    #[serde(default = "default_true")]
    pub embed_subtitles: bool,
    #[serde(default = "default_srt")]
    pub subtitle_format: String,
    pub max_concurrent_downloads: usize,
    #[serde(default = "default_true")]
    pub show_menu_bar_icon: bool,
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    #[serde(default)]
    pub launch_at_login: bool,
    #[serde(default = "default_true")]
    pub send_notifications: bool,
    pub selected_profiles: HashMap<String, String>, // site_id -> profile_id
    pub custom_browser_paths: Vec<String>,
    pub selected_preset: String,          // "max_compatibility", "highest_quality", "audio_mp3", "custom"
    pub custom_additional_arguments: String,
    #[serde(default)]
    pub custom_presets: Vec<CustomPreset>,
    #[serde(default)]
    pub speed_limit: String,
    #[serde(default = "default_timeout")]
    pub socket_timeout: u32,
    #[serde(default = "default_retries")]
    pub max_retries: u32,
    #[serde(default = "default_idle_timeout_minutes")]
    pub webview_idle_timeout_minutes: u32,
    #[serde(default = "default_toolchain_mode")]
    pub toolchain_mode: String,          // "managed" | "system"
    #[serde(default)]
    pub imported_cookie_files: HashMap<String, String>, // site_id -> path to imported Netscape cookies.txt
    pub theme: String,                    // "system", "dark", "light"
}

impl Default for AppSettings {
    fn default() -> Self {
        let download_dir = dirs::download_dir()
            .map(|p| p.join("Omnibolic").to_string_lossy().to_string())
            .unwrap_or_else(|| "~/Downloads/Omnibolic".to_string());

        Self {
            output_directory: download_dir,
            default_file_type: "mp4".to_string(),
            default_video_resolution: "1080p".to_string(),
            default_video_codec: "h264".to_string(),
            default_audio_codec: "aac".to_string(),
            download_thumbnails: false, // Default to OFF to prevent clutter
            embed_thumbnail: false,
            embed_metadata: true,
            embed_chapters: true,
            sponsor_block: false,
            download_subtitles: false,
            subtitle_language: "en".to_string(),
            embed_subtitles: true,
            subtitle_format: "srt".to_string(),
            max_concurrent_downloads: 3,
            show_menu_bar_icon: true,
            close_to_tray: true,
            launch_at_login: false,
            send_notifications: true,
            selected_profiles: HashMap::new(),
            custom_browser_paths: Vec::new(),
            selected_preset: "max_compatibility".to_string(),
            custom_additional_arguments: String::new(),
            custom_presets: Vec::new(),
            speed_limit: String::new(),
            socket_timeout: 30,
            max_retries: 10,
            webview_idle_timeout_minutes: 5,
            toolchain_mode: "managed".to_string(),
            imported_cookie_files: HashMap::new(),
            theme: "dark".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgressPayload {
    pub id: String,
    #[serde(default)]
    pub platform: Option<String>,
    pub progress: f32,
    pub speed: String,
    pub eta: String,
    pub total_size: String,
    pub status: String,
    pub title: Option<String>,
    pub error_message: Option<String>,
    pub output_path: Option<String>,
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub is_gallery: Option<bool>,
    #[serde(default)]
    pub gallery_count: Option<usize>,
    #[serde(default)]
    pub batch_progress: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemEngineStatus {
    pub ytdlp_installed: bool,
    pub ytdlp_path: Option<String>,
    pub ytdlp_version: Option<String>,
    pub ffmpeg_installed: bool,
    pub ffmpeg_path: Option<String>,
    pub is_custom_fork: bool,
    #[serde(default)]
    pub gallery_dl_installed: bool,
    #[serde(default)]
    pub gallery_dl_path: Option<String>,
    #[serde(default)]
    pub gallery_dl_version: Option<String>,
    #[serde(default)]
    pub deno_installed: bool,
    #[serde(default)]
    pub deno_path: Option<String>,
    #[serde(default)]
    pub deno_version: Option<String>,
    #[serde(default)]
    pub ffprobe_installed: bool,
    #[serde(default)]
    pub ffprobe_path: Option<String>,
    #[serde(default)]
    pub managed_bin_dir: Option<String>,
    #[serde(default)]
    pub portable_mode: bool,
    #[serde(default)]
    pub toolchain_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineBootstrapProgress {
    pub tool: String,
    pub stage: String, // "checking" | "downloading" | "verifying" | "extracting" | "ready" | "error" | "complete"
    pub percent: f32,
    pub speed: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub message: String,
    pub completed_steps: usize,
    pub total_steps: usize,
}
