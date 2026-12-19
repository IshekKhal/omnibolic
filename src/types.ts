export interface BrowserProfile {
  id: string;
  browser_type: string;
  browser_name: string;
  profile_dir_name: string;
  display_name: string;
  user_name: string | null;
  data_dir: string;
  cookies_db_path: string;
  is_custom: boolean;
}

export interface SiteSession {
  site_id: string;
  site_name: string;
  has_session: boolean;
  account_id: string | null;
  account_handle: string | null;
  cookie_count: number;
  last_checked: string | null;
  app_bound_encrypted?: boolean;
  v20_cookie_count?: number;
  v20_session_detected?: boolean;
  db_locked_by_browser?: boolean;
}

export interface ProfileOption {
  profile_id: string;
  label: string;
  browser_name: string;
  account_id: string | null;
  account_handle: string | null;
}

export interface SiteMatrixRow {
  site_id: string;
  site_name: string;
  site_domain: string;
  icon: string;
  selected_profile_id: string | null;
  valid_profiles: ProfileOption[];
  active_session: SiteSession | null;
  app_bound_blocked?: boolean;
  imported_cookie_path?: string | null;
}

export interface DownloadOptions {
  url: string;
  file_type: string;           // "mp4", "webm", "mkv", "mp3", "opus", "flac", "wav", "m4a", "original", "jpg", "png", "webp"
  video_resolution: string;    // "best", "2160p", "1440p", "1080p", "720p", "480p", "360p"
  video_codec: string;         // "h264", "vp9", "av1", "any"
  audio_codec: string;         // "aac", "opus", "mp3", "flac", "any"
  download_subtitles: boolean;
  subtitle_language: string | null;
  embed_subtitles: boolean;
  subtitle_format: string;     // "srt", "vtt"
  download_thumbnail: boolean;
  embed_thumbnail: boolean;
  embed_metadata: boolean;
  split_chapters: boolean;
  sponsor_block: boolean;
  custom_filename: string | null;
  additional_arguments: string | null;
  custom_save_folder: string | null;
  selected_indices?: number[];
  gallery_format?: string;     // "original", "jpg", "png", "webp"
  expected_count?: number;
}

export interface GalleryItem {
  id: string;
  url: string;
  thumbnail?: string;
  width?: number;
  height?: number;
  title?: string;
}

export interface DownloadItem {
  id: string;
  url: string;
  title: string;
  platform: string;
  status: "queued" | "downloading" | "completed" | "error" | "cancelled";
  progress: number;
  speed: string;
  eta: string;
  total_size: string;
  downloaded_bytes: number;
  error_message: string | null;
  output_path: string | null;
  thumbnail_url: string | null;
  file_type: string;
  resolution: string;
  created_at: string;
  is_gallery?: boolean;
  gallery_count?: number;
  gallery_items?: GalleryItem[];
  selected_indices?: number[];
  batch_progress?: string;
}

export interface MediaPreviewInfo {
  url: string;
  title: string;
  uploader: string | null;
  duration: string | null;
  thumbnail: string | null;
  is_playlist: boolean;
  is_gallery?: boolean;
  gallery_count?: number;
  gallery_items?: GalleryItem[];
}

export interface CustomPreset {
  id: string;
  name: string;
  file_type: string;
  video_resolution: string;
  video_codec: string;
  audio_codec: string;
  embed_subtitles: boolean;
  subtitle_lang: string | null;
  subtitle_format: string;
  sponsor_block: boolean;
  embed_metadata: boolean;
  embed_thumbnail: boolean;
}

export interface AppSettings {
  output_directory: string;
  default_file_type: string;
  default_video_resolution: string;
  default_video_codec: string;
  default_audio_codec: string;
  download_thumbnails: boolean;
  embed_thumbnail: boolean;
  embed_metadata: boolean;
  embed_chapters: boolean;
  sponsor_block: boolean;
  download_subtitles: boolean;
  subtitle_language: string;
  embed_subtitles: boolean;
  subtitle_format: string;
  max_concurrent_downloads: number;
  show_menu_bar_icon: boolean;
  close_to_tray: boolean;
  launch_at_login: boolean;
  send_notifications: boolean;
  selected_profiles: Record<string, string>;
  custom_browser_paths: string[];
  selected_preset: string;
  custom_additional_arguments: string;
  custom_presets: CustomPreset[];
  speed_limit: string;
  socket_timeout: number;
  max_retries: number;
  webview_idle_timeout_minutes: number;
  toolchain_mode?: string;
  imported_cookie_files?: Record<string, string>;
  theme: string;
}

export interface DownloadProgressPayload {
  id: string;
  platform?: string;
  progress: number;
  speed: string;
  eta: string;
  total_size: string;
  status: string;
  title: string | null;
  error_message: string | null;
  output_path: string | null;
  thumbnail_url: string | null;
  is_gallery?: boolean;
  gallery_count?: number;
  batch_progress?: string | null;
}

export interface SystemEngineStatus {
  ytdlp_installed: boolean;
  ytdlp_path: string | null;
  ytdlp_version: string | null;
  ffmpeg_installed: boolean;
  ffmpeg_path: string | null;
  is_custom_fork: boolean;
  gallery_dl_installed?: boolean;
  gallery_dl_path?: string | null;
  gallery_dl_version?: string | null;
  deno_installed?: boolean;
  deno_path?: string | null;
  deno_version?: string | null;
  ffprobe_installed?: boolean;
  ffprobe_path?: string | null;
  managed_bin_dir?: string | null;
  portable_mode?: boolean;
  toolchain_mode?: string;
}

export interface EngineBootstrapProgress {
  tool: string;
  stage: string;
  percent: number;
  speed: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  message: string;
  completed_steps: number;
  total_steps: number;
}
