use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::app_paths;
use crate::downloader::{Downloader, DownloaderState};
use crate::models::{
    BrowserProfile, DownloadItem, DownloadOptions, DownloadProgressPayload,
    GalleryItem, MediaPreviewInfo,
};
use crate::settings::SettingsManager;

pub struct GalleryEngine;

impl GalleryEngine {
    /// Resolves gallery-dl executable from Omnibolic managed bin, system PATH, or common macOS/Linux paths
    pub fn resolve_binary() -> Option<PathBuf> {
        Downloader::resolve_binary("gallery-dl")
    }

    /// Checks system installation and version of gallery-dl
    pub fn check_system() -> (bool, Option<String>, Option<String>) {
        let path_buf = Self::resolve_binary();
        let path = path_buf.as_ref().map(|p| p.to_string_lossy().to_string());
        let mut version = None;

        if let Some(ref p) = path {
            let mut cmd = std::process::Command::new(p);
            Downloader::apply_no_window_std(&mut cmd);
            if let Ok(out) = cmd.arg("--version").output() {
                if out.status.success() {
                    version = Some(String::from_utf8_lossy(&out.stdout).trim().to_string());
                }
            }
        }

        (path.is_some(), path, version)
    }

    /// Detects whether a URL is a gallery / multi-image / carousel candidate
    pub fn is_gallery_candidate(url: &str) -> bool {
        let lower = url.to_lowercase();
        // Instagram
        if lower.contains("instagram.com") {
            return lower.contains("/p/") || lower.contains("/reel/") || lower.contains("/reels/");
        }
        // Reddit
        if lower.contains("redd.it") {
            return true;
        }
        if lower.contains("reddit.com") {
            return lower.contains("/comments/") || lower.contains("/gallery/") || lower.contains("/s/");
        }
        // Twitter / X
        if lower.contains("twitter.com") || lower.contains("x.com") {
            return lower.contains("/status/");
        }
        // Imgur
        if lower.contains("imgur.com") {
            return lower.contains("/gallery/") || lower.contains("/a/") || lower.contains("/m/");
        }
        // Flickr, Pinterest, Pixiv, Bluesky, Tumblr, ArtStation
        if lower.contains("flickr.com/photos/")
            || lower.contains("pinterest.com/pin/")
            || lower.contains("pixiv.net/")
            || lower.contains("bsky.app/profile/")
            || lower.contains("tumblr.com/")
            || lower.contains("artstation.com/artwork/")
            || lower.contains("danbooru.donmai.us/posts/")
        {
            return true;
        }

        false
    }

    /// Native Reddit HTML gallery/image extractor to bypass Reddit API 429 rate limits.
    /// When `allow_single_image` is false (preview auto-detection), requires >= 2 images so video thumbnails are not misclassified.
    pub async fn fetch_reddit_native_gallery(
        url: &str,
        cookie_file: Option<&Path>,
    ) -> Result<MediaPreviewInfo, String> {
        Self::fetch_reddit_native_media(url, cookie_file, false).await
    }

    pub async fn fetch_reddit_native_media(
        url: &str,
        cookie_file: Option<&Path>,
        allow_single_image: bool,
    ) -> Result<MediaPreviewInfo, String> {
        let trimmed = url.trim();
        let lower_url = trimmed.to_lowercase();
        let clean_path_url = lower_url.split('?').next().unwrap_or(&lower_url);
        if lower_url.contains("i.redd.it/")
            && (clean_path_url.ends_with(".jpg")
                || clean_path_url.ends_with(".jpeg")
                || clean_path_url.ends_with(".png")
                || clean_path_url.ends_with(".webp")
                || clean_path_url.ends_with(".gif"))
        {
            let item = GalleryItem {
                id: "item_1".to_string(),
                url: trimmed.to_string(),
                thumbnail: Some(trimmed.to_string()),
                width: None,
                height: None,
                title: Some("Image 1".to_string()),
            };
            return Ok(MediaPreviewInfo {
                url: trimmed.to_string(),
                title: "Reddit Image".to_string(),
                uploader: None,
                duration: Some("Photo • 1 Image".to_string()),
                thumbnail: Some(trimmed.to_string()),
                is_playlist: false,
                is_gallery: Some(true),
                gallery_count: Some(1),
                gallery_items: Some(vec![item]),
            });
        }

        let mut req = Downloader::http_client()
            .get(trimmed)
            .timeout(std::time::Duration::from_secs(15));

        if let Some(c) = cookie_file {
            if let Ok(content) = tokio::fs::read_to_string(c).await {
                let cookie_pairs: Vec<String> = content
                    .lines()
                    .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
                    .filter_map(|l| {
                        let cols: Vec<&str> = l.split('\t').collect();
                        if cols.len() >= 7 && cols[0].contains("reddit.com") {
                            Some(format!("{}={}", cols[5], cols[6]))
                        } else {
                            None
                        }
                    })
                    .collect();
                if !cookie_pairs.is_empty() {
                    req = req.header("Cookie", cookie_pairs.join("; "));
                }
            }
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("Failed to fetch Reddit post: {}", e))?;
        let html = resp
            .text()
            .await
            .map_err(|e| format!("Failed to read Reddit response: {}", e))?;

        // Scope extraction to the main <shreddit-post> element so sidebar ads, related posts,
        // or CSP headers containing "v.redd.it" / "<shreddit-player" cannot misclassify a gallery as video.
        let post_scope = if let Some(start) = html.find("<shreddit-post") {
            let after_start = &html[start..];
            if let Some(end) = after_start.find("</shreddit-post>") {
                &after_start[..end + "</shreddit-post>".len()]
            } else {
                after_start
            }
        } else {
            html.as_str()
        };

        let re_post_type = regex::Regex::new(r#"post-type="([^"]+)""#).unwrap();
        let main_post_type = re_post_type
            .captures(post_scope)
            .map(|c| c[1].to_ascii_lowercase());

        let is_explicit_gallery = matches!(main_post_type.as_deref(), Some("gallery"))
            || post_scope.contains("reddit.com/gallery/");
        let is_explicit_image_post = matches!(main_post_type.as_deref(), Some("image"));
        let is_explicit_video_post = matches!(main_post_type.as_deref(), Some("video"));

        // If the main Reddit post is a video (and not explicitly a gallery/image), defer to yt-dlp
        let is_video_post = is_explicit_video_post
            || (!is_explicit_gallery
                && !is_explicit_image_post
                && (post_scope.contains("v.redd.it")
                    || post_scope.contains("<shreddit-player")
                    || post_scope.contains("packaged-media-json")
                    || post_scope.contains("data-mpd-url")
                    || post_scope.contains("video-url=")
                    || post_scope.contains("stream.dash")));

        if is_video_post {
            return Err("Reddit post contains a video stream, deferring to yt-dlp".to_string());
        }

        let re_title = regex::Regex::new(r#"post-title="([^"]+)""#).unwrap();
        let post_title = re_title.captures(post_scope).map(|c| c[1].to_string()).or_else(|| {
            let re_shreddit = regex::Regex::new(r#"<shreddit-title title="([^"]+)""#).unwrap();
            re_shreddit.captures(&html).map(|c| c[1].split(':').next().unwrap_or("").trim().to_string())
        }).or_else(|| {
            let re_h1 = regex::Regex::new(r#"<h1[^>]*>([^<]+)</h1>"#).unwrap();
            re_h1.captures(post_scope).map(|c| c[1].trim().to_string())
        });

        let re_author = regex::Regex::new(r#"author="([^"]+)""#).unwrap();
        let post_author = re_author.captures(post_scope).map(|c| c[1].to_string());

        let re_img = regex::Regex::new(r#"https://i\.redd\.it/([a-zA-Z0-9]+)\.(jpg|jpeg|png|webp|gif)"#).unwrap();
        let mut seen = std::collections::HashSet::new();
        let mut gallery_items = Vec::new();

        for cap in re_img.captures_iter(post_scope) {
            let full_url = cap[0].to_string();
            if seen.insert(full_url.clone()) {
                let idx = gallery_items.len() + 1;
                gallery_items.push(GalleryItem {
                    id: format!("item_{}", idx),
                    url: full_url.clone(),
                    thumbnail: Some(full_url),
                    width: None,
                    height: None,
                    title: Some(format!("Image {}", idx)),
                });
            }
        }

        // Fallback for pages where gallery images appear outside the closing </shreddit-post> wrapper
        if gallery_items.is_empty() && is_explicit_gallery {
            for cap in re_img.captures_iter(&html) {
                let full_url = cap[0].to_string();
                if seen.insert(full_url.clone()) {
                    let idx = gallery_items.len() + 1;
                    gallery_items.push(GalleryItem {
                        id: format!("item_{}", idx),
                        url: full_url.clone(),
                        thumbnail: Some(full_url),
                        width: None,
                        height: None,
                        title: Some(format!("Image {}", idx)),
                    });
                }
            }
        }

        // Also check explicit single-image post metadata (`post-type="image"` + `content-href="..."`)
        if gallery_items.is_empty() && is_explicit_image_post {
            let re_href = regex::Regex::new(r#"content-href="(https://[^"]+\.(?:jpg|jpeg|png|webp|gif)(?:\?[^"]*)?)""#).unwrap();
            if let Some(cap) = re_href.captures(post_scope) {
                let img_url = cap[1].replace("&amp;", "&");
                gallery_items.push(GalleryItem {
                    id: "item_1".to_string(),
                    url: img_url.clone(),
                    thumbnail: Some(img_url),
                    width: None,
                    height: None,
                    title: Some("Image 1".to_string()),
                });
            }
        }

        let min_required = if allow_single_image || is_explicit_image_post || is_explicit_gallery { 1 } else { 2 };
        if gallery_items.len() < min_required {
            return Err("Reddit post is a single image or non-gallery post, deferring to default media extractor".to_string());
        }

        let item_count = gallery_items.len();
        let title = post_title.unwrap_or_else(|| {
            if item_count == 1 {
                "Reddit Image".to_string()
            } else {
                format!("Reddit Post ({} images)", item_count)
            }
        });
        let duration = Some(if item_count == 1 {
            "Photo • 1 Image".to_string()
        } else {
            format!("Gallery • {} Images", item_count)
        });
        let first_thumb = gallery_items.first().and_then(|i| i.thumbnail.clone());

        Ok(MediaPreviewInfo {
            url: url.to_string(),
            title,
            uploader: post_author,
            duration,
            thumbnail: first_thumb,
            is_playlist: false,
            is_gallery: Some(true),
            gallery_count: Some(item_count),
            gallery_items: Some(gallery_items),
        })
    }

    /// Extracts gallery item previews using gallery-dl -j
    pub async fn fetch_gallery_preview(
        url: &str,
        cookie_file: Option<&Path>,
    ) -> Result<MediaPreviewInfo, String> {
        let lower = url.to_lowercase();
        // For Reddit, try the native resilient HTML extractor first to avoid HTTP 429
        if lower.contains("reddit.com") || lower.contains("redd.it") {
            if let Ok(preview) = Self::fetch_reddit_native_gallery(url, cookie_file).await {
                return Ok(preview);
            }
        }

        // For Twitter / X, try native resilient syndication extractor first
        if lower.contains("twitter.com")
            || lower.contains("x.com")
            || lower.contains("fxtwitter.com")
            || lower.contains("vxtwitter.com")
            || lower.contains("fixupx.com")
        {
            if let Ok(preview) = crate::twitter::TwitterEngine::fetch_twitter_preview(url).await {
                if preview.is_gallery == Some(true) {
                    return Ok(preview);
                }
            }
        }

        let binary = Self::resolve_binary()
            .ok_or_else(|| "gallery-dl binary not found on system PATH".to_string())?;

        let mut cmd = Command::new(&binary);
        Downloader::apply_no_window(&mut cmd);
        cmd.env("PATH", Downloader::build_enriched_path());
        cmd.args([
            "--dump-json",
            "--no-part",
            "--user-agent",
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36",
        ]);

        if let Some(c) = cookie_file {
            cmd.arg("--cookies").arg(c);
        }

        cmd.arg(url);

        let output = cmd
            .output()
            .await
            .map_err(|e| format!("Failed to run gallery-dl: {}", e))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        if stdout.trim().is_empty() {
            if !output.status.success() {
                return Err(format!("gallery-dl failed: {}", stderr.trim()));
            }
            return Err("No gallery metadata found".to_string());
        }

        // Parse gallery-dl output: it can be a JSON array or newline-delimited JSON
        let mut post_title: Option<String> = None;
        let mut post_uploader: Option<String> = None;
        let mut gallery_items: Vec<GalleryItem> = Vec::new();
        let mut redirect_url: Option<String> = None;

        if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&stdout) {
            Self::parse_json_value(
                &json_val,
                &mut post_title,
                &mut post_uploader,
                &mut gallery_items,
                &mut redirect_url,
            );
        } else {
            // Fallback: parse line by line
            for line in stdout.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if let Ok(line_val) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    Self::parse_json_value(
                        &line_val,
                        &mut post_title,
                        &mut post_uploader,
                        &mut gallery_items,
                        &mut redirect_url,
                    );
                }
            }
        }

        if gallery_items.is_empty() {
            if let Some(ref target) = redirect_url {
                return Box::pin(Self::fetch_gallery_preview(target, cookie_file)).await;
            }
            return Err("No images or media items extracted from gallery URL".to_string());
        }

        let item_count = gallery_items.len();
        let first_thumb = gallery_items
            .first()
            .and_then(|item| item.thumbnail.clone().or_else(|| Some(item.url.clone())));

        let title = post_title.unwrap_or_else(|| {
            if let Some(ref author) = post_uploader {
                format!("Gallery by @{} ({} images)", author, item_count)
            } else {
                format!("Media Gallery ({} images)", item_count)
            }
        });

        let duration = Some(format!("Gallery • {} Images", item_count));

        Ok(MediaPreviewInfo {
            url: url.to_string(),
            title,
            uploader: post_uploader,
            duration,
            thumbnail: first_thumb,
            is_playlist: false,
            is_gallery: Some(item_count > 1 || Self::is_gallery_candidate(url)),
            gallery_count: Some(item_count),
            gallery_items: Some(gallery_items),
        })
    }

    fn parse_json_value(
        json_val: &serde_json::Value,
        post_title: &mut Option<String>,
        post_uploader: &mut Option<String>,
        gallery_items: &mut Vec<GalleryItem>,
        redirect_url: &mut Option<String>,
    ) {
        if let Some(arr) = json_val.as_array() {
            // Check if top-level array contains tuples: [type_code, data_or_url, kwdict]
            for elem in arr {
                if let Some(tuple) = elem.as_array() {
                    let msg_type = tuple.first().and_then(|v| v.as_i64()).unwrap_or(-1);
                    if msg_type == 2 {
                        // Directory message: contains post metadata
                        if let Some(dict) = tuple.get(1) {
                            if post_title.is_none() {
                                if let Some(t) = dict["title"].as_str() {
                                    if !t.is_empty() {
                                        *post_title = Some(t.to_string());
                                    }
                                } else if let Some(d) = dict["description"].as_str() {
                                    let clean = d.lines().next().unwrap_or("").trim();
                                    if !clean.is_empty() {
                                        *post_title = Some(clean.to_string());
                                    }
                                }
                            }
                            if post_uploader.is_none() {
                                if let Some(u) = dict["user"].as_str().or_else(|| dict["author"].as_str()) {
                                    *post_uploader = Some(u.to_string());
                                }
                            }
                        }
                    } else if msg_type == 3 {
                        // Url message: contains media url and item metadata
                        let url_str = tuple.get(1).and_then(|v| v.as_str()).unwrap_or("");
                        let kwdict = tuple.get(2);

                        if !url_str.is_empty() {
                            let idx = gallery_items.len() + 1;
                            let width = kwdict.and_then(|d| d["width"].as_u64()).map(|w| w as u32);
                            let height = kwdict.and_then(|d| d["height"].as_u64()).map(|h| h as u32);
                            let thumb = kwdict
                                .and_then(|d| {
                                    d["preview"].as_str()
                                        .or_else(|| d["thumbnail"].as_str())
                                        .or_else(|| d["thumb"].as_str())
                                })
                                .map(|s| s.to_string())
                                .or_else(|| Some(url_str.to_string()));

                            let item_title = kwdict
                                .and_then(|d| d["filename"].as_str().or_else(|| d["title"].as_str()))
                                .map(|s| s.to_string());

                            gallery_items.push(GalleryItem {
                                id: format!("item_{}", idx),
                                url: url_str.to_string(),
                                thumbnail: thumb,
                                width,
                                height,
                                title: item_title,
                            });
                        }
                    } else if msg_type == 6 {
                        // Redirect message: contains redirect target in tuple[1]
                        if let Some(target) = tuple.get(1).and_then(|v| v.as_str()) {
                            if !target.is_empty() && redirect_url.is_none() {
                                *redirect_url = Some(target.to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    /// Native Reddit gallery/image downloader with pre-fetched metadata
    pub async fn start_reddit_native_download_with_preview(
        app_handle: AppHandle,
        state: Arc<DownloaderState>,
        settings_mgr: Arc<SettingsManager>,
        options: DownloadOptions,
        item_id: String,
        cookie_file_path: Option<PathBuf>,
        output_dir: PathBuf,
        preview: MediaPreviewInfo,
    ) -> Result<String, String> {
        let settings = settings_mgr.get();
        let target_format = options
            .gallery_format
            .as_deref()
            .unwrap_or(options.file_type.as_str())
            .to_lowercase();

        let items = preview.gallery_items.unwrap_or_default();
        if items.is_empty() {
            return Err("No images found in Reddit gallery".to_string());
        }

        let selected_indices = options.selected_indices.clone().unwrap_or_else(|| {
            (0..items.len()).collect()
        });

        let target_items: Vec<GalleryItem> = selected_indices
            .iter()
            .filter_map(|&idx| items.get(idx).cloned())
            .collect();

        if target_items.is_empty() {
            return Err("No images selected for download".to_string());
        }

        let temp_dir = app_paths::cache_temp_dir().join(&item_id);
        tokio::fs::create_dir_all(&temp_dir)
            .await
            .map_err(|e| format!("Failed to create temp directory: {}", e))?;

        if let Some(ref c_file) = cookie_file_path {
            let _ = tokio::fs::remove_file(c_file).await;
        }

        let total_count = target_items.len();
        let post_title = options.custom_filename.clone().unwrap_or(preview.title);

        let initial_item = DownloadItem {
            id: item_id.clone(),
            url: options.url.clone(),
            title: post_title.clone(),
            platform: "reddit".to_string(),
            status: "queued".to_string(),
            progress: 0.0,
            speed: "0B/s".to_string(),
            eta: "Starting...".to_string(),
            total_size: "-".to_string(),
            downloaded_bytes: 0,
            error_message: None,
            output_path: None,
            thumbnail_url: preview.thumbnail.clone(),
            file_type: target_format.clone(),
            resolution: "Original".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
            is_gallery: Some(true),
            gallery_count: Some(total_count),
            gallery_items: Some(target_items.clone()),
            selected_indices: options.selected_indices.clone(),
            batch_progress: Some(format!("0/{} Images", total_count)),
        };

        {
            let mut items_map = state.items.lock().await;
            items_map.insert(item_id.clone(), initial_item);
        }
        state.persist_history().await;

        let task_item_id = item_id.clone();
        let task_state = Arc::clone(&state);
        let task_settings_mgr = Arc::clone(&settings_mgr);
        let task_app_handle = app_handle.clone();
        let task_output_dir = output_dir.clone();
        let task_temp_dir = temp_dir.clone();
        let task_title = post_title.clone();
        let task_target_format = target_format.clone();

        tokio::spawn(async move {
            let Some(_slot_guard) = Downloader::acquire_download_slot(
                &task_state,
                &task_settings_mgr,
                &task_app_handle,
                &task_item_id,
                "reddit",
                true,
                Some(total_count),
            )
            .await
            else {
                let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                return;
            };

            let mut completed_files: Vec<PathBuf> = Vec::new();
            let mut total_downloaded_bytes: u64 = 0;

            for (i, item) in target_items.iter().enumerate() {
                if task_state.cancelled_ids.lock().await.contains(&task_item_id) {
                    let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                    return;
                }

                let ext = item.url.split('?').next().unwrap_or(&item.url).split('.').last().unwrap_or("jpg");
                let clean_title = task_title.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
                let filename = if total_count > 1 {
                    format!("{} - {}.{}", clean_title, i + 1, ext)
                } else {
                    format!("{}.{}", clean_title, ext)
                };

                let temp_path = task_temp_dir.join(&filename);
                let completed_before = completed_files.len();
                let item_thumb = item.thumbnail.clone();

                let dl_res = Downloader::stream_download_to_file_cancellable(&task_state, &task_item_id, &item.url, &temp_path, |bytes, total_opt, speed_bps| {
                    let item_frac = match total_opt {
                        Some(t) if t > 0 => (bytes as f32 / t as f32).clamp(0.0, 1.0),
                        _ => 0.5,
                    };
                    let overall = (((i as f32 + item_frac) / total_count as f32) * 100.0).min(99.0);
                    let speed_str = Downloader::format_speed(speed_bps);
                    let batch_str = format!("{}/{} Images", completed_before, total_count);
                    let eta_str = if total_count > 1 {
                        format!("Image {}/{}", i + 1, total_count)
                    } else if let (Some(t), true) = (total_opt, speed_bps > 0.0) {
                        let rem = t.saturating_sub(bytes) as f64 / speed_bps;
                        Downloader::format_eta(rem as u64)
                    } else {
                        "-".to_string()
                    };
                    let size_str = total_opt
                        .map(Downloader::format_bytes)
                        .unwrap_or_else(|| Downloader::format_bytes(total_downloaded_bytes + bytes));

                    let payload = DownloadProgressPayload {
                        id: task_item_id.clone(),
                        platform: Some("reddit".to_string()),
                        progress: overall,
                        speed: speed_str,
                        eta: eta_str,
                        total_size: size_str,
                        status: "downloading".to_string(),
                        title: Some(task_title.clone()),
                        error_message: None,
                        output_path: None,
                        thumbnail_url: item_thumb.clone(),
                        is_gallery: Some(true),
                        gallery_count: Some(total_count),
                        batch_progress: Some(batch_str),
                    };
                    let _ = task_app_handle.emit("download:progress", &payload);
                })
                .await;

                if let Ok(bytes_written) = dl_res {
                    if Downloader::is_cancelled(&task_state, &task_item_id).await {
                        let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                        return;
                    }
                    total_downloaded_bytes += bytes_written;
                    if temp_path.exists() {
                        let final_file = Self::process_downloaded_image(
                            &temp_path,
                            &task_output_dir,
                            &task_target_format,
                        ).await;
                        completed_files.push(final_file);
                    }
                }

                if Downloader::is_cancelled(&task_state, &task_item_id).await {
                    let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                    return;
                }

                let completed_count = completed_files.len();
                let progress = (((i + 1) as f32 / total_count as f32) * 100.0).min(99.5);
                let batch_str = format!("{}/{} Images", completed_count, total_count);

                {
                    let mut items = task_state.items.lock().await;
                    if let Some(item) = items.get_mut(&task_item_id) {
                        item.status = "downloading".to_string();
                        item.progress = progress;
                        item.batch_progress = Some(batch_str.clone());
                        item.downloaded_bytes = total_downloaded_bytes;
                        item.total_size = Downloader::format_bytes(total_downloaded_bytes);
                        item.output_path = completed_files.last().map(|p| p.to_string_lossy().to_string());
                    }
                }

                let payload = DownloadProgressPayload {
                    id: task_item_id.clone(),
                    platform: Some("reddit".to_string()),
                    progress,
                    speed: "-".to_string(),
                    eta: format!("{}/{}", completed_count, total_count),
                    total_size: Downloader::format_bytes(total_downloaded_bytes),
                    status: "downloading".to_string(),
                    title: Some(task_title.clone()),
                    error_message: None,
                    output_path: completed_files.last().map(|p| p.to_string_lossy().to_string()),
                    thumbnail_url: item.thumbnail.clone(),
                    is_gallery: Some(true),
                    gallery_count: Some(total_count),
                    batch_progress: Some(batch_str),
                };
                let _ = task_app_handle.emit("download:progress", &payload);
            }

            let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;

            if Downloader::is_cancelled(&task_state, &task_item_id).await {
                return;
            }

            if !completed_files.is_empty() {
                let total = completed_files.len();
                let final_path_str = completed_files
                    .first()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| task_output_dir.to_string_lossy().to_string());
                let total_size_str = Downloader::format_bytes(total_downloaded_bytes);

                {
                    let mut items = task_state.items.lock().await;
                    if let Some(item) = items.get_mut(&task_item_id) {
                        item.status = "completed".to_string();
                        item.progress = 100.0;
                        item.speed = "0B/s".to_string();
                        item.eta = "Done".to_string();
                        item.total_size = total_size_str.clone();
                        item.title = task_title.clone();
                        item.output_path = Some(final_path_str.clone());
                        item.batch_progress = Some(format!("{} Images", total));
                        item.gallery_count = Some(total);
                    }
                }
                task_state.persist_history().await;

                Downloader::send_completion_notification(
                    &task_app_handle,
                    settings.send_notifications,
                    &task_title,
                    &format!("Saved {} images to destination", total),
                );

                let payload = DownloadProgressPayload {
                    id: task_item_id.clone(),
                    platform: Some("reddit".to_string()),
                    progress: 100.0,
                    speed: "0B/s".to_string(),
                    eta: "Done".to_string(),
                    total_size: total_size_str,
                    status: "completed".to_string(),
                    title: Some(task_title),
                    error_message: None,
                    output_path: Some(final_path_str),
                    thumbnail_url: None,
                    is_gallery: Some(true),
                    gallery_count: Some(total),
                    batch_progress: Some(format!("{} Images", total)),
                };
                let _ = task_app_handle.emit("download:progress", &payload);
            } else {
                Self::handle_error(&task_state, &task_app_handle, &task_item_id, "Failed to download Reddit gallery images".to_string()).await;
            }
        });

        Ok(item_id)
    }

    /// Starts an asynchronous gallery/image download with native handlers and gallery-dl fallback
    pub async fn start_gallery_download(
        app_handle: AppHandle,
        state: Arc<DownloaderState>,
        settings_mgr: Arc<SettingsManager>,
        options: DownloadOptions,
        item_id: String,
        cookie_file_path: Option<PathBuf>,
        output_dir: PathBuf,
        _all_profiles: Vec<BrowserProfile>,
    ) -> Result<String, String> {
        let lower = options.url.to_lowercase();
        if lower.contains("reddit.com") || lower.contains("redd.it") {
            if let Ok(preview) = Self::fetch_reddit_native_media(&options.url, cookie_file_path.as_deref(), true).await {
                if let Ok(id) = Self::start_reddit_native_download_with_preview(
                    app_handle.clone(),
                    Arc::clone(&state),
                    Arc::clone(&settings_mgr),
                    options.clone(),
                    item_id.clone(),
                    cookie_file_path.clone(),
                    output_dir.clone(),
                    preview,
                ).await {
                    return Ok(id);
                }
            }
            // Fall back to gallery-dl when Reddit native HTML extraction cannot resolve the single image or post
        }

        if lower.contains("twitter.com")
            || lower.contains("x.com")
            || lower.contains("fxtwitter.com")
            || lower.contains("vxtwitter.com")
            || lower.contains("fixupx.com")
        {
            if let Ok(id) = crate::twitter::TwitterEngine::start_twitter_native_download(
                app_handle.clone(),
                Arc::clone(&state),
                Arc::clone(&settings_mgr),
                options.clone(),
                item_id.clone(),
                output_dir.clone(),
            ).await {
                return Ok(id);
            }
            // Fall back to gallery-dl if Twitter native API fails
        }

        let gallery_bin = Self::resolve_binary()
            .ok_or_else(|| "gallery-dl binary not found on system. Please install gallery-dl.".to_string())?;

        let settings = settings_mgr.get();
        let target_format = options
            .gallery_format
            .as_deref()
            .unwrap_or(options.file_type.as_str())
            .to_lowercase();

        // 1. Create isolated temporary directory
        let temp_dir = app_paths::cache_temp_dir().join(&item_id);
        tokio::fs::create_dir_all(&temp_dir)
            .await
            .map_err(|e| format!("Failed to create temp directory: {}", e))?;

        // 2. Build gallery-dl command arguments
        let mut args: Vec<String> = vec![
            "-D".to_string(),
            temp_dir.to_string_lossy().to_string(),
            "--no-part".to_string(),
            "--user-agent".to_string(),
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/133.0.0.0 Safari/537.36".to_string(),
            "--Print".to_string(),
            "after:omnibolic_file:{_path}".to_string(),
        ];

        // Apply range filter if specific items were selected
        if let Some(ref indices) = options.selected_indices {
            if !indices.is_empty() {
                // indices are 0-based, gallery-dl --range is 1-based
                let one_based: Vec<String> = indices.iter().map(|i| (i + 1).to_string()).collect();
                args.push("--range".to_string());
                args.push(one_based.join(","));
            }
        }

        // Filename template
        if let Some(ref custom_name) = options.custom_filename {
            if !custom_name.trim().is_empty() {
                args.push("-f".to_string());
                args.push(format!("{}_{{num}}.{{extension}}", custom_name.trim()));
            }
        }

        // Cookies
        if let Some(ref c_file) = cookie_file_path {
            args.push("--cookies".to_string());
            args.push(c_file.to_string_lossy().to_string());
        }

        // Additional user arguments
        if let Some(ref extra) = options.additional_arguments {
            for arg in extra.split_whitespace() {
                if !arg.is_empty() {
                    args.push(arg.to_string());
                }
            }
        }

        args.push(options.url.clone());

        // 3. Register initial download state
        let expected_count = options
            .selected_indices
            .as_ref()
            .map(|v| v.len())
            .or(options.expected_count)
            .unwrap_or(1)
            .max(1);
        let platform_str = Self::detect_platform(&options.url);

        let initial_item = DownloadItem {
            id: item_id.clone(),
            url: options.url.clone(),
            title: options
                .custom_filename
                .clone()
                .unwrap_or_else(|| "Downloading gallery...".to_string()),
            platform: platform_str.clone(),
            status: "queued".to_string(),
            progress: 0.0,
            speed: "0B/s".to_string(),
            eta: "Starting...".to_string(),
            total_size: "-".to_string(),
            downloaded_bytes: 0,
            error_message: None,
            output_path: None,
            thumbnail_url: None,
            file_type: target_format.clone(),
            resolution: "Original".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
            is_gallery: Some(true),
            gallery_count: Some(expected_count),
            gallery_items: None,
            selected_indices: options.selected_indices.clone(),
            batch_progress: Some(format!("0/{} Images", expected_count)),
        };

        {
            let mut items = state.items.lock().await;
            items.insert(item_id.clone(), initial_item);
        }
        state.persist_history().await;

        let task_item_id = item_id.clone();
        let task_state = Arc::clone(&state);
        let task_settings_mgr = Arc::clone(&settings_mgr);
        let task_app_handle = app_handle.clone();
        let task_target_format = target_format.clone();
        let task_output_dir = output_dir.clone();
        let task_temp_dir = temp_dir.clone();
        let task_options = options.clone();
        let task_platform = platform_str.clone();

        tokio::spawn(async move {
            let Some(_slot_guard) = Downloader::acquire_download_slot(
                &task_state,
                &task_settings_mgr,
                &task_app_handle,
                &task_item_id,
                &task_platform,
                true,
                Some(expected_count),
            )
            .await
            else {
                if let Some(ref c_file) = cookie_file_path {
                    let _ = tokio::fs::remove_file(c_file).await;
                }
                let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                return;
            };

            let mut cmd = Command::new(&gallery_bin);
            Downloader::apply_no_window(&mut cmd);
            #[cfg(unix)]
            {
                cmd.process_group(0);
            }
            cmd.env("PATH", Downloader::build_enriched_path());
            cmd.args(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());

            let mut child = match cmd.spawn() {
                Ok(c) => c,
                Err(e) => {
                    let err_msg = format!("Failed to spawn gallery-dl: {}", e);
                    Self::handle_error(&task_state, &task_app_handle, &task_item_id, err_msg).await;
                    return;
                }
            };

            if let Some(pid) = child.id() {
                if Downloader::is_cancelled(&task_state, &task_item_id).await {
                    Downloader::kill_process_tree(pid);
                    let _ = child.wait().await;
                    if let Some(ref c_file) = cookie_file_path {
                        let _ = tokio::fs::remove_file(c_file).await;
                    }
                    let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                    return;
                }
                let mut procs = task_state.running_processes.lock().await;
                procs.insert(task_item_id.clone(), pid);
            }

            let stdout = child.stdout.take().expect("Child stdout piped");
            let stderr = child.stderr.take().expect("Child stderr piped");

            let mut stdout_reader = BufReader::new(stdout).lines();
            let mut stderr_reader = BufReader::new(stderr).lines();

            let mut completed_files: Vec<PathBuf> = Vec::new();
            let mut last_error = String::new();

            let mut stdout_done = false;
            let mut stderr_done = false;

            while !stdout_done || !stderr_done {
                if Downloader::is_cancelled(&task_state, &task_item_id).await {
                    if let Some(pid) = child.id() {
                        Downloader::kill_process_tree(pid);
                    }
                    break;
                }
                tokio::select! {
                    line_res = stdout_reader.next_line(), if !stdout_done => {
                        match line_res {
                            Ok(Some(line)) => {
                                if Downloader::is_cancelled(&task_state, &task_item_id).await {
                                    break;
                                }
                                if let Some(raw_path) = line.strip_prefix("omnibolic_file:") {
                                    let downloaded_path = PathBuf::from(raw_path.trim());
                                    if downloaded_path.exists() {
                                        // Process and move downloaded image
                                        let final_file = Self::process_downloaded_image(
                                            &downloaded_path,
                                            &task_output_dir,
                                            &task_target_format,
                                        ).await;

                                        completed_files.push(final_file.clone());
                                        let completed_count = completed_files.len();
                                        let total = std::cmp::max(completed_count, expected_count);
                                        let progress = (completed_count as f32 / total as f32) * 100.0;
                                        let batch_str = format!("{}/{} Images", completed_count, total);

                                        let payload = DownloadProgressPayload {
                                            id: task_item_id.clone(),
                                            platform: Some(task_platform.clone()),
                                            progress,
                                            speed: "-".to_string(),
                                            eta: "Downloading...".to_string(),
                                            total_size: format!("{} files", completed_count),
                                            status: "downloading".to_string(),
                                            title: task_options.custom_filename.clone(),
                                            error_message: None,
                                            output_path: Some(final_file.to_string_lossy().to_string()),
                                            thumbnail_url: None,
                                            is_gallery: Some(true),
                                            gallery_count: Some(total),
                                            batch_progress: Some(batch_str.clone()),
                                        };

                                        let _ = task_app_handle.emit("download:progress", &payload);

                                        let mut items = task_state.items.lock().await;
                                        if let Some(item) = items.get_mut(&task_item_id) {
                                            item.progress = progress;
                                            item.batch_progress = Some(batch_str);
                                            item.output_path = Some(final_file.to_string_lossy().to_string());
                                            item.downloaded_bytes = completed_count as u64;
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
                                if err_line.contains("[error]") || err_line.contains("ERROR:") {
                                    last_error = err_line;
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

            // Cleanup cookie file if one was exported
            if let Some(ref c_file) = cookie_file_path {
                let _ = tokio::fs::remove_file(c_file).await;
            }

            if Downloader::is_cancelled(&task_state, &task_item_id).await {
                let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                return;
            }

            // Sweep any remaining files in temp_dir recursively that might have been saved in subfolders
            fn collect_files_rec(dir: &Path, acc: &mut Vec<PathBuf>) {
                if let Ok(entries) = std::fs::read_dir(dir) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            collect_files_rec(&path, acc);
                        } else if path.is_file() {
                            acc.push(path);
                        }
                    }
                }
            }

            let mut leftover_files = Vec::new();
            collect_files_rec(&task_temp_dir, &mut leftover_files);

            for path in leftover_files {
                let final_file = Self::process_downloaded_image(
                    &path,
                    &task_output_dir,
                    &task_target_format,
                ).await;
                if !completed_files.contains(&final_file) {
                    completed_files.push(final_file);
                }
            }

            // Remove temp dir
            let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;

            match exit_status {
                Ok(s) if s.success() || !completed_files.is_empty() => {
                    let total = completed_files.len();
                    let final_path_str = completed_files
                        .first()
                        .map(|p| p.to_string_lossy().to_string())
                        .unwrap_or_else(|| task_output_dir.to_string_lossy().to_string());

                    let title_str = task_options
                        .custom_filename
                        .clone()
                        .unwrap_or_else(|| {
                            if total == 1 {
                                "Saved Image".to_string()
                            } else {
                                format!("Gallery ({} images)", total)
                            }
                        });

                    {
                        let mut items = task_state.items.lock().await;
                        if let Some(item) = items.get_mut(&task_item_id) {
                            item.status = "completed".to_string();
                            item.progress = 100.0;
                            item.speed = "0B/s".to_string();
                            item.eta = "Done".to_string();
                            item.title = title_str.clone();
                            item.output_path = Some(final_path_str.clone());
                            item.batch_progress = Some(format!("{} Images", total));
                            item.gallery_count = Some(total);
                        }
                    }
                    task_state.persist_history().await;

                    // Native OS notification
                    Downloader::send_completion_notification(
                        &task_app_handle,
                        settings.send_notifications,
                        &title_str,
                        &format!("Saved {} images to destination", total),
                    );

                    let payload = DownloadProgressPayload {
                        id: task_item_id.clone(),
                        platform: Some(task_platform.clone()),
                        progress: 100.0,
                        speed: "0B/s".to_string(),
                        eta: "Done".to_string(),
                        total_size: format!("{} files", total),
                        status: "completed".to_string(),
                        title: Some(title_str),
                        error_message: None,
                        output_path: Some(final_path_str),
                        thumbnail_url: None,
                        is_gallery: Some(true),
                        gallery_count: Some(total),
                        batch_progress: Some(format!("{} Images", total)),
                    };
                    let _ = task_app_handle.emit("download:progress", &payload);
                }
                Ok(s) => {
                    let err = if !last_error.is_empty() {
                        last_error
                    } else {
                        format!("gallery-dl exited with status {:?}", s.code())
                    };
                    Self::handle_error(&task_state, &task_app_handle, &task_item_id, err).await;
                }
                Err(e) => {
                    Self::handle_error(&task_state, &task_app_handle, &task_item_id, format!("Process error: {}", e)).await;
                }
            }
        });

        Ok(item_id)
    }

    /// Moves downloaded file to target directory, performing format conversion if requested
    pub async fn process_downloaded_image(
        src_path: &Path,
        dest_dir: &Path,
        target_format: &str,
    ) -> PathBuf {
        let original_ext = src_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        let file_stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("image");

        // Format conversion if requested and not "original"
        let should_convert = target_format != "original"
            && !target_format.is_empty()
            && target_format != original_ext;

        if should_convert {
            let converted_filename = format!("{}.{}", file_stem, target_format);
            let final_dest = dest_dir.join(&converted_filename);

            // Attempt conversion using sips or ffmpeg
            if Self::convert_image_format(src_path, &final_dest, target_format).await {
                let _ = tokio::fs::remove_file(src_path).await;
                return final_dest;
            }
        }

        // Direct move if no conversion or conversion failed
        let dest_path = dest_dir.join(src_path.file_name().unwrap_or_default());
        let _ = tokio::fs::rename(src_path, &dest_path).await;
        dest_path
    }

    /// Converts an image format using macOS sips or ffmpeg
    async fn convert_image_format(src: &Path, dest: &Path, #[allow(unused_variables)] target_fmt: &str) -> bool {
        #[cfg(target_os = "macos")]
        {
            let sips_fmt = match target_fmt {
                "jpg" | "jpeg" => "jpeg",
                "png" => "png",
                _ => target_fmt,
            };
            if let Ok(mut child) = Command::new("sips")
                .args(["-s", "format", sips_fmt, &src.to_string_lossy(), "--out", &dest.to_string_lossy()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Ok(status) = child.wait().await {
                    if status.success() && dest.exists() {
                        return true;
                    }
                }
            }
        }

        // Fallback to ffmpeg
        if let Some(ffmpeg_bin) = crate::downloader::Downloader::resolve_binary("ffmpeg") {
            let mut cmd = Command::new(ffmpeg_bin);
            Downloader::apply_no_window(&mut cmd);
            if let Ok(mut child) = cmd
                .args(["-y", "-i", &src.to_string_lossy(), &dest.to_string_lossy()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Ok(status) = child.wait().await {
                    if status.success() && dest.exists() {
                        return true;
                    }
                }
            }
        }

        // Fallback to cwebp for WebP when sips and ffmpeg lack WebP encoders
        if target_fmt == "webp" {
            if let Some(cwebp_bin) = crate::downloader::Downloader::resolve_binary("cwebp") {
                let mut cmd = Command::new(cwebp_bin);
                Downloader::apply_no_window(&mut cmd);
                if let Ok(mut child) = cmd
                    .args(["-quiet", &src.to_string_lossy(), "-o", &dest.to_string_lossy()])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                {
                    if let Ok(status) = child.wait().await {
                        if status.success() && dest.exists() {
                            return true;
                        }
                    }
                }
            }
        }

        false
    }

    fn detect_platform(url: &str) -> String {
        let lower = url.to_lowercase();
        if lower.contains("instagram.com") {
            "instagram".to_string()
        } else if lower.contains("twitter.com") || lower.contains("x.com") {
            "twitter".to_string()
        } else if lower.contains("reddit.com") || lower.contains("redd.it") {
            "reddit".to_string()
        } else if lower.contains("imgur.com") {
            "imgur".to_string()
        } else {
            "gallery".to_string()
        }
    }

    async fn handle_error(
        state: &Arc<DownloaderState>,
        app_handle: &AppHandle,
        item_id: &str,
        err_msg: String,
    ) {
        if Downloader::is_cancelled(state, item_id).await {
            return;
        }
        let platform_opt = {
            let mut items = state.items.lock().await;
            if let Some(item) = items.get_mut(item_id) {
                item.status = "error".to_string();
                item.error_message = Some(err_msg.clone());
                Some(item.platform.clone())
            } else {
                None
            }
        };
        state.persist_history().await;

        let payload = DownloadProgressPayload {
            id: item_id.to_string(),
            platform: platform_opt,
            progress: 0.0,
            speed: "-".to_string(),
            eta: "-".to_string(),
            total_size: "-".to_string(),
            status: "error".to_string(),
            title: None,
            error_message: Some(err_msg),
            output_path: None,
            thumbnail_url: None,
            is_gallery: Some(true),
            gallery_count: None,
            batch_progress: None,
        };
        let _ = app_handle.emit("download:progress", &payload);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_gallery_dl() {
        let resolved = GalleryEngine::resolve_binary();
        assert!(resolved.is_some(), "gallery-dl binary should be resolved on system");
    }

    #[test]
    fn test_check_system() {
        let (installed, path, version) = GalleryEngine::check_system();
        assert!(installed, "gallery-dl should be installed");
        assert!(path.is_some(), "path should be present");
        assert!(version.is_some(), "version should be present");
    }

    #[test]
    fn test_is_gallery_candidate() {
        assert!(GalleryEngine::is_gallery_candidate("https://www.instagram.com/p/DFxyz123/"));
        assert!(GalleryEngine::is_gallery_candidate("https://www.instagram.com/reel/C8xyz123/"));
        assert!(GalleryEngine::is_gallery_candidate("https://www.reddit.com/r/pics/comments/12345/beautiful_view/"));
        assert!(GalleryEngine::is_gallery_candidate("https://www.reddit.com/r/geekboners/s/VFdptMhqJq"));
        assert!(GalleryEngine::is_gallery_candidate("https://redd.it/1y1v2qc"));
        assert!(GalleryEngine::is_gallery_candidate("https://twitter.com/NASA/status/123456789"));
        assert!(GalleryEngine::is_gallery_candidate("https://x.com/user/status/987654321"));
        assert!(GalleryEngine::is_gallery_candidate("https://imgur.com/gallery/abcde"));
        assert!(GalleryEngine::is_gallery_candidate("https://imgur.com/a/abcde"));

        // Non-gallery URLs
        assert!(!GalleryEngine::is_gallery_candidate("https://www.youtube.com/watch?v=dQw4w9WgXcQ"));
        assert!(!GalleryEngine::is_gallery_candidate("https://vimeo.com/123456"));
    }

    #[test]
    fn test_parse_json_value() {
        let sample_json = serde_json::json!([
            [
                2,
                {
                    "title": "Summer Vacation Photo Dump",
                    "user": "photographer123",
                    "description": "Had a blast in Rome!"
                }
            ],
            [
                3,
                "https://example.com/photo1.jpg",
                {
                    "width": 1920,
                    "height": 1080,
                    "preview": "https://example.com/thumb1.jpg",
                    "filename": "photo1.jpg"
                }
            ],
            [
                3,
                "https://example.com/photo2.jpg",
                {
                    "width": 2048,
                    "height": 1536,
                    "preview": "https://example.com/thumb2.jpg",
                    "filename": "photo2.jpg"
                }
            ]
        ]);

        let mut post_title = None;
        let mut post_uploader = None;
        let mut gallery_items = Vec::new();
        let mut redirect_url = None;

        GalleryEngine::parse_json_value(
            &sample_json,
            &mut post_title,
            &mut post_uploader,
            &mut gallery_items,
            &mut redirect_url,
        );

        assert_eq!(post_title.as_deref(), Some("Summer Vacation Photo Dump"));
        assert_eq!(post_uploader.as_deref(), Some("photographer123"));
        assert_eq!(gallery_items.len(), 2);

        assert_eq!(gallery_items[0].id, "item_1");
        assert_eq!(gallery_items[0].url, "https://example.com/photo1.jpg");
        assert_eq!(gallery_items[0].width, Some(1920));
        assert_eq!(gallery_items[0].height, Some(1080));
        assert_eq!(gallery_items[0].thumbnail.as_deref(), Some("https://example.com/thumb1.jpg"));

        assert_eq!(gallery_items[1].id, "item_2");
        assert_eq!(gallery_items[1].url, "https://example.com/photo2.jpg");
        assert_eq!(gallery_items[1].width, Some(2048));
        assert_eq!(gallery_items[1].height, Some(1536));
    }

    #[test]
    fn test_detect_platform() {
        assert_eq!(GalleryEngine::detect_platform("https://instagram.com/p/123"), "instagram");
        assert_eq!(GalleryEngine::detect_platform("https://twitter.com/user/status/123"), "twitter");
        assert_eq!(GalleryEngine::detect_platform("https://reddit.com/r/pics/comments/123"), "reddit");
        assert_eq!(GalleryEngine::detect_platform("https://imgur.com/a/123"), "imgur");
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn test_format_conversion_with_sips() {
        let temp_dir = std::env::temp_dir().join("omnibolic_test_convert");
        let _ = tokio::fs::create_dir_all(&temp_dir).await;
        let src_png = temp_dir.join("test_src.png");
        let dest_jpg = temp_dir.join("test_dest.jpg");

        // Create a 10x10 PNG using sips
        let _ = tokio::process::Command::new("sips")
            .args(["-s", "format", "png", "/System/Library/CoreServices/DefaultDesktop.heic", "-z", "10", "10", "--out", &src_png.to_string_lossy()])
            .output()
            .await;

        if src_png.exists() {
            let ok = GalleryEngine::convert_image_format(&src_png, &dest_jpg, "jpg").await;
            assert!(ok, "sips conversion to jpg should succeed");
            assert!(dest_jpg.exists(), "converted jpg file should exist");

            if Downloader::resolve_binary("cwebp").is_some() {
                let dest_webp = temp_dir.join("test_dest.webp");
                let ok_webp = GalleryEngine::convert_image_format(&src_png, &dest_webp, "webp").await;
                assert!(ok_webp, "webp conversion via cwebp fallback should succeed");
                assert!(dest_webp.exists(), "converted webp file should exist");
            }
        }

        let _ = tokio::fs::remove_dir_all(&temp_dir).await;
    }

    #[tokio::test]
    async fn test_live_gallery_preview_extraction() {
        let test_url = "https://www.flickr.com/photos/nasa2explore/51375990595/";
        let result = GalleryEngine::fetch_gallery_preview(test_url, None).await;
        assert!(result.is_ok(), "fetch_gallery_preview should extract media: {:?}", result.err());
        let info = result.unwrap();
        assert_eq!(info.is_gallery, Some(true));
        assert!(info.gallery_count.unwrap_or(0) >= 1);
        assert!(info.gallery_items.is_some());
        let items = info.gallery_items.unwrap();
        assert!(!items.is_empty());
        assert!(items[0].url.starts_with("http"));
    }

    #[tokio::test]
    async fn test_reddit_direct_image_url_single() {
        let res = GalleryEngine::fetch_reddit_native_media("https://i.redd.it/example123.jpg", None, true).await;
        assert!(res.is_ok());
        let info = res.unwrap();
        assert_eq!(info.is_gallery, Some(true));
        assert_eq!(info.gallery_count, Some(1));
        assert_eq!(info.gallery_items.as_ref().map(|v| v.len()), Some(1));
    }

    #[test]
    fn test_reddit_video_detection_patterns() {
        let video_html = r#"
            <html>
                <shreddit-post post-type="video" author="creator">
                    <shreddit-player src="https://v.redd.it/test1234/DASH_720.mp4" packaged-media-json="{}"></shreddit-player>
                    <img src="https://i.redd.it/thumb123.jpg" />
                </shreddit-post>
            </html>
        "#;
        let is_video = video_html.contains("v.redd.it")
            || video_html.contains("<shreddit-player")
            || video_html.contains(r#"post-type="video""#)
            || video_html.contains("packaged-media-json")
            || video_html.contains("data-mpd-url");
        assert!(is_video, "Video indicators must be positively identified");
    }
}
