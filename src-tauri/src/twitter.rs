use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

use crate::app_paths;
use crate::downloader::{Downloader, DownloaderState};
use crate::gallery::GalleryEngine;
use crate::models::{
    DownloadItem, DownloadOptions, DownloadProgressPayload, GalleryItem, MediaPreviewInfo,
};
use crate::settings::SettingsManager;

#[derive(Debug, Clone)]
pub struct TwitterVideoVariant {
    pub url: String,
    pub bitrate: Option<u64>,
    pub container: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TwitterVideoMedia {
    pub url: String,
    pub thumbnail_url: Option<String>,
    pub duration_secs: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub variants: Vec<TwitterVideoVariant>,
}

#[derive(Debug, Clone)]
pub struct TwitterPhotoMedia {
    pub url: String,
    pub thumbnail_url: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub alt_text: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TwitterStatusData {
    pub id: String,
    pub url: String,
    pub text: String,
    pub author_name: Option<String>,
    pub author_screen_name: Option<String>,
    pub videos: Vec<TwitterVideoMedia>,
    pub photos: Vec<TwitterPhotoMedia>,
}

pub struct TwitterEngine;

impl TwitterEngine {
    /// Detects whether a URL is a Twitter or X status link
    pub fn is_twitter_url(url: &str) -> bool {
        let lower = url.to_lowercase();
        (lower.contains("twitter.com")
            || lower.contains("x.com")
            || lower.contains("fxtwitter.com")
            || lower.contains("vxtwitter.com")
            || lower.contains("fixupx.com"))
            && (lower.contains("/status/") || lower.contains("/statuses/"))
    }

    /// Extracts the numeric tweet ID from any Twitter/X permalink
    pub fn extract_tweet_id(url: &str) -> Option<String> {
        let re = regex::Regex::new(r"/(?:status|statuses)/(\d+)").ok()?;
        re.captures(url)
            .and_then(|cap| cap.get(1))
            .map(|m| m.as_str().to_string())
    }

    /// Strips tracking parameters and normalizes Twitter/X URL to a clean canonical status URL
    pub fn clean_url(url: &str) -> String {
        if let Some(id) = Self::extract_tweet_id(url) {
            format!("https://x.com/i/status/{}", id)
        } else {
            url.split('?').next().unwrap_or(url).trim().to_string()
        }
    }

    /// Sanitizes tweet text into a safe, human-readable file title
    pub fn sanitize_title(text: &str, tweet_id: &str) -> String {
        let first_line = text.lines().next().unwrap_or("").trim();
        // Remove URLs from title
        let url_regex = regex::Regex::new(r"https?://\S+").ok();
        let cleaned = if let Some(ref re) = url_regex {
            re.replace_all(first_line, "").to_string()
        } else {
            first_line.to_string()
        };

        // Remove problematic filesystem characters
        let mut title = cleaned
            .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-")
            .trim()
            .to_string();

        if title.is_empty() {
            title = format!("Twitter_{}", tweet_id);
        }

        // Limit length to 100 characters for safety across all filesystems
        if title.chars().count() > 100 {
            title = title.chars().take(100).collect::<String>().trim().to_string();
        }

        title
    }

    /// Ensures photo URL uses maximum original resolution (?name=orig)
    fn ensure_orig_photo_url(url: &str) -> String {
        if url.contains("twimg.com/media/") {
            if url.contains("?name=") || url.contains(":orig") {
                return url.to_string();
            }
            if url.contains('?') {
                return format!("{}&name=orig", url);
            }
            return format!("{}?name=orig", url);
        }
        url.to_string()
    }

    /// Fetches structured tweet metadata with automatic multi-backend failover (FxTwitter -> VxTwitter)
    pub async fn fetch_tweet_metadata(tweet_id: &str) -> Result<TwitterStatusData, String> {
        let client = Downloader::http_client();

        // Backend 1: FxTwitter API
        let fx_url = format!("https://api.fxtwitter.com/status/{}", tweet_id);
        if let Ok(resp) = client
            .get(&fx_url)
            .header("User-Agent", "Omnibolic/1.0")
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<serde_json::Value>().await {
                    if v["code"].as_i64() == Some(200) && v["tweet"].is_object() {
                        let tweet = &v["tweet"];
                        let text = tweet["text"].as_str().unwrap_or("").to_string();
                        let canonical_url = tweet["url"].as_str().unwrap_or(&fx_url).to_string();
                        let author_name = tweet["author"]["name"].as_str().map(|s| s.to_string());
                        let author_screen_name = tweet["author"]["screen_name"].as_str().map(|s| s.to_string());

                        let mut videos = Vec::new();
                        let mut photos = Vec::new();

                        // Parse videos
                        if let Some(vids) = tweet["media"]["videos"].as_array().or_else(|| tweet["media"]["all"].as_array()) {
                            for item in vids {
                                let item_type = item["type"].as_str().unwrap_or("");
                                if item_type == "video" || item_type == "gif" {
                                    let url = item["url"].as_str().unwrap_or("").to_string();
                                    if !url.is_empty() {
                                        let thumb = item["thumbnail_url"].as_str().map(|s| s.to_string());
                                        let dur = item["duration"].as_f64();
                                        let width = item["width"].as_u64().map(|w| w as u32);
                                        let height = item["height"].as_u64().map(|h| h as u32);

                                        let mut variants = Vec::new();
                                        if let Some(fmts) = item["formats"].as_array().or_else(|| item["variants"].as_array()) {
                                            for f in fmts {
                                                let f_url = f["url"].as_str().unwrap_or("").to_string();
                                                if !f_url.is_empty() {
                                                    let br = f["bitrate"].as_u64();
                                                    let ct = f["container"].as_str().or_else(|| f["content_type"].as_str()).map(|s| s.to_string());
                                                    variants.push(TwitterVideoVariant {
                                                        url: f_url,
                                                        bitrate: br,
                                                        container: ct,
                                                    });
                                                }
                                            }
                                        }

                                        videos.push(TwitterVideoMedia {
                                            url,
                                            thumbnail_url: thumb,
                                            duration_secs: dur,
                                            width,
                                            height,
                                            variants,
                                        });
                                    }
                                }
                            }
                        }

                        // Parse photos
                        if let Some(p_arr) = tweet["media"]["photos"].as_array().or_else(|| tweet["media"]["all"].as_array()) {
                            for item in p_arr {
                                if item["type"].as_str() == Some("photo") {
                                    let raw_url = item["url"].as_str().unwrap_or("");
                                    if !raw_url.is_empty() {
                                        let orig_url = Self::ensure_orig_photo_url(raw_url);
                                        let width = item["width"].as_u64().map(|w| w as u32);
                                        let height = item["height"].as_u64().map(|h| h as u32);
                                        let alt = item["altText"].as_str().map(|s| s.to_string());

                                        photos.push(TwitterPhotoMedia {
                                            url: orig_url.clone(),
                                            thumbnail_url: Some(orig_url),
                                            width,
                                            height,
                                            alt_text: alt,
                                        });
                                    }
                                }
                            }
                        }

                        if !videos.is_empty() || !photos.is_empty() {
                            return Ok(TwitterStatusData {
                                id: tweet_id.to_string(),
                                url: canonical_url,
                                text,
                                author_name,
                                author_screen_name,
                                videos,
                                photos,
                            });
                        }
                    }
                }
            }
        }

        // Backend 2: VxTwitter API failover
        let vx_url = format!("https://api.vxtwitter.com/status/{}", tweet_id);
        if let Ok(resp) = client
            .get(&vx_url)
            .header("User-Agent", "Omnibolic/1.0")
            .timeout(std::time::Duration::from_secs(10))
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(v) = resp.json::<serde_json::Value>().await {
                    if v["hasMedia"].as_bool() == Some(true) || v["media_extended"].is_array() {
                        let text = v["text"].as_str().unwrap_or("").to_string();
                        let canonical_url = v["tweetURL"].as_str().unwrap_or(&vx_url).to_string();
                        let author_name = v["user_name"].as_str().map(|s| s.to_string());
                        let author_screen_name = v["user_screen_name"].as_str().map(|s| s.to_string());

                        let mut videos = Vec::new();
                        let mut photos = Vec::new();

                        if let Some(media_ext) = v["media_extended"].as_array() {
                            for item in media_ext {
                                let m_type = item["type"].as_str().unwrap_or("");
                                let m_url = item["url"].as_str().unwrap_or("").to_string();
                                if m_url.is_empty() {
                                    continue;
                                }

                                if m_type == "video" || m_type == "gif" {
                                    let thumb = item["thumbnail_url"].as_str().map(|s| s.to_string());
                                    let dur_ms = item["duration_millis"].as_f64();
                                    let dur_secs = dur_ms.map(|ms| ms / 1000.0);
                                    let width = item["size"]["width"].as_u64().map(|w| w as u32);
                                    let height = item["size"]["height"].as_u64().map(|h| h as u32);

                                    videos.push(TwitterVideoMedia {
                                        url: m_url,
                                        thumbnail_url: thumb,
                                        duration_secs: dur_secs,
                                        width,
                                        height,
                                        variants: Vec::new(),
                                    });
                                } else if m_type == "image" {
                                    let orig_url = Self::ensure_orig_photo_url(&m_url);
                                    let width = item["size"]["width"].as_u64().map(|w| w as u32);
                                    let height = item["size"]["height"].as_u64().map(|h| h as u32);
                                    let alt = item["altText"].as_str().map(|s| s.to_string());

                                    photos.push(TwitterPhotoMedia {
                                        url: orig_url.clone(),
                                        thumbnail_url: Some(orig_url),
                                        width,
                                        height,
                                        alt_text: alt,
                                    });
                                }
                            }
                        }

                        if !videos.is_empty() || !photos.is_empty() {
                            return Ok(TwitterStatusData {
                                id: tweet_id.to_string(),
                                url: canonical_url,
                                text,
                                author_name,
                                author_screen_name,
                                videos,
                                photos,
                            });
                        }
                    }
                }
            }
        }

        Err(format!("Could not extract media metadata for tweet ID {}", tweet_id))
    }

    /// Fetches MediaPreviewInfo for any Twitter/X post
    pub async fn fetch_twitter_preview(url: &str) -> Result<MediaPreviewInfo, String> {
        let tweet_id = Self::extract_tweet_id(url)
            .ok_or_else(|| "Invalid Twitter/X status URL: could not find tweet ID".to_string())?;

        let status = Self::fetch_tweet_metadata(&tweet_id).await?;
        let clean_title = Self::sanitize_title(&status.text, &tweet_id);
        let uploader_label = status
            .author_screen_name
            .map(|handle| format!("@{}", handle))
            .or(status.author_name);

        // Case 1: Post contains video(s)
        if let Some(video) = status.videos.first() {
            let duration_str = video.duration_secs.map(|d| {
                let total_s = d as u64;
                let m = total_s / 60;
                let s = total_s % 60;
                format!("{:02}:{:02}", m, s)
            });

            return Ok(MediaPreviewInfo {
                url: status.url,
                title: clean_title,
                uploader: uploader_label,
                duration: duration_str,
                thumbnail: video.thumbnail_url.clone(),
                is_playlist: false,
                is_gallery: Some(false),
                gallery_count: None,
                gallery_items: None,
            });
        }

        // Case 2: Post contains photo(s) / carousel
        if !status.photos.is_empty() {
            let total_count = status.photos.len();
            let mut gallery_items = Vec::new();

            for (idx, p) in status.photos.iter().enumerate() {
                gallery_items.push(GalleryItem {
                    id: format!("tw_photo_{}", idx + 1),
                    url: p.url.clone(),
                    thumbnail: p.thumbnail_url.clone().or_else(|| Some(p.url.clone())),
                    width: p.width,
                    height: p.height,
                    title: Some(format!("Photo {}", idx + 1)),
                });
            }

            let first_thumb = gallery_items.first().and_then(|i| i.thumbnail.clone());
            let count_desc = if total_count == 1 {
                "Photo • 1 Image".to_string()
            } else {
                format!("Gallery • {} Images", total_count)
            };

            return Ok(MediaPreviewInfo {
                url: status.url,
                title: clean_title,
                uploader: uploader_label,
                duration: Some(count_desc),
                thumbnail: first_thumb,
                is_playlist: false,
                is_gallery: Some(true),
                gallery_count: Some(total_count),
                gallery_items: Some(gallery_items),
            });
        }

        Err("This tweet contains text only, with no downloadable video or photo media.".to_string())
    }

    /// Resolves the highest quality direct MP4 video stream and tweet title for a Twitter video URL
    pub async fn resolve_best_video_stream(url: &str) -> Option<(String, String)> {
        let tweet_id = Self::extract_tweet_id(url)?;
        let status = Self::fetch_tweet_metadata(&tweet_id).await.ok()?;
        let video = status.videos.first()?;

        // Find the best MP4 variant with the highest bitrate
        let mut best_variant: Option<&TwitterVideoVariant> = None;
        let mut max_bitrate: u64 = 0;

        for v in &video.variants {
            // Check container or URL extension is mp4
            let is_mp4 = v.container.as_deref() == Some("mp4")
                || v.container.as_deref() == Some("video/mp4")
                || v.url.contains(".mp4");

            if is_mp4 {
                let br = v.bitrate.unwrap_or(0);
                if br >= max_bitrate {
                    max_bitrate = br;
                    best_variant = Some(v);
                }
            }
        }

        let stream_url = if let Some(best) = best_variant {
            best.url.clone()
        } else {
            video.url.clone()
        };

        let clean_title = Self::sanitize_title(&status.text, &tweet_id);
        Some((stream_url, clean_title))
    }

    /// Native resilient download of Twitter photos and carousels directly from twimg CDN
    pub async fn start_twitter_native_download(
        app_handle: AppHandle,
        state: Arc<DownloaderState>,
        settings_mgr: Arc<SettingsManager>,
        options: DownloadOptions,
        item_id: String,
        output_dir: PathBuf,
    ) -> Result<String, String> {
        let tweet_id = Self::extract_tweet_id(&options.url)
            .ok_or_else(|| "Invalid Twitter URL: tweet ID not found".to_string())?;

        let status = Self::fetch_tweet_metadata(&tweet_id)
            .await
            .map_err(|e| format!("Failed to fetch tweet media: {}", e))?;

        if status.photos.is_empty() {
            return Err("No photos found in tweet".to_string());
        }

        let settings = settings_mgr.get();
        let target_format = options
            .gallery_format
            .as_deref()
            .unwrap_or(options.file_type.as_str())
            .to_lowercase();

        let temp_dir = app_paths::cache_temp_dir().join(&item_id);
        tokio::fs::create_dir_all(&temp_dir)
            .await
            .map_err(|e| format!("Failed to create temp directory: {}", e))?;

        let selected_indices = options.selected_indices.clone().unwrap_or_else(|| {
            (0..status.photos.len()).collect()
        });

        let target_photos: Vec<TwitterPhotoMedia> = selected_indices
            .iter()
            .filter_map(|&idx| status.photos.get(idx).cloned())
            .collect();

        let total_count = target_photos.len();
        if total_count == 0 {
            return Err("No items selected for download".to_string());
        }

        let clean_title = Self::sanitize_title(&status.text, &tweet_id);
        let post_title = options.custom_filename.clone().unwrap_or(clean_title);

        let initial_item = DownloadItem {
            id: item_id.clone(),
            url: options.url.clone(),
            title: post_title.clone(),
            platform: "twitter".to_string(),
            status: "queued".to_string(),
            progress: 0.0,
            speed: "0B/s".to_string(),
            eta: "Starting...".to_string(),
            total_size: "-".to_string(),
            downloaded_bytes: 0,
            error_message: None,
            output_path: None,
            thumbnail_url: target_photos.first().and_then(|p| p.thumbnail_url.clone()),
            file_type: target_format.clone(),
            resolution: "Original".to_string(),
            created_at: chrono::Utc::now().to_rfc3339(),
            is_gallery: Some(true),
            gallery_count: Some(total_count),
            gallery_items: None,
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
                "twitter",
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

            for (i, photo) in target_photos.iter().enumerate() {
                if task_state.cancelled_ids.lock().await.contains(&task_item_id) {
                    let _ = tokio::fs::remove_dir_all(&task_temp_dir).await;
                    return;
                }

                // Determine file extension
                let ext = if photo.url.contains(".png") {
                    "png"
                } else if photo.url.contains(".webp") {
                    "webp"
                } else {
                    "jpg"
                };

                let clean_name = task_title.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-");
                let filename = if total_count > 1 {
                    format!("{} - {}.{}", clean_name, i + 1, ext)
                } else {
                    format!("{}.{}", clean_name, ext)
                };

                let temp_path = task_temp_dir.join(&filename);
                let completed_before = completed_files.len();
                let photo_thumb = photo.thumbnail_url.clone();

                let dl_res = Downloader::stream_download_to_file_cancellable(&task_state, &task_item_id, &photo.url, &temp_path, |bytes, total_opt, speed_bps| {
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
                        platform: Some("twitter".to_string()),
                        progress: overall,
                        speed: speed_str,
                        eta: eta_str,
                        total_size: size_str,
                        status: "downloading".to_string(),
                        title: Some(task_title.clone()),
                        error_message: None,
                        output_path: None,
                        thumbnail_url: photo_thumb.clone(),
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
                        let final_file = GalleryEngine::process_downloaded_image(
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
                    platform: Some("twitter".to_string()),
                    progress,
                    speed: "-".to_string(),
                    eta: format!("{}/{}", completed_count, total_count),
                    total_size: Downloader::format_bytes(total_downloaded_bytes),
                    status: "downloading".to_string(),
                    title: Some(task_title.clone()),
                    error_message: None,
                    output_path: completed_files.last().map(|p| p.to_string_lossy().to_string()),
                    thumbnail_url: photo.thumbnail_url.clone(),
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
                    platform: Some("twitter".to_string()),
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
                let mut items = task_state.items.lock().await;
                if let Some(item) = items.get_mut(&task_item_id) {
                    item.status = "error".to_string();
                    item.error_message = Some("Failed to download Twitter photos from CDN".to_string());
                }
                let payload = DownloadProgressPayload {
                    id: task_item_id.clone(),
                    platform: Some("twitter".to_string()),
                    progress: 0.0,
                    speed: "0B/s".to_string(),
                    eta: "-".to_string(),
                    total_size: "-".to_string(),
                    status: "error".to_string(),
                    title: Some(task_title),
                    error_message: Some("Failed to download Twitter photos from CDN".to_string()),
                    output_path: None,
                    thumbnail_url: None,
                    is_gallery: Some(true),
                    gallery_count: Some(total_count),
                    batch_progress: None,
                };
                let _ = task_app_handle.emit("download:progress", &payload);
            }
        });

        Ok(item_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_twitter_url() {
        assert!(TwitterEngine::is_twitter_url("https://twitter.com/NASA/status/123456789"));
        assert!(TwitterEngine::is_twitter_url("https://x.com/user/status/987654321?s=20&t=abc"));
        assert!(TwitterEngine::is_twitter_url("https://fxtwitter.com/user/status/987654321"));
        assert!(TwitterEngine::is_twitter_url("https://vxtwitter.com/user/status/987654321"));
        assert!(TwitterEngine::is_twitter_url("https://fixupx.com/user/status/987654321"));
        assert!(TwitterEngine::is_twitter_url("https://x.com/sol_user03/status/2114358699577966604?a=rehAlfsZWd1bq"));

        // Non-twitter or non-status
        assert!(!TwitterEngine::is_twitter_url("https://x.com/home"));
        assert!(!TwitterEngine::is_twitter_url("https://twitter.com/explore"));
        assert!(!TwitterEngine::is_twitter_url("https://instagram.com/p/123"));
    }

    #[test]
    fn test_extract_tweet_id() {
        assert_eq!(
            TwitterEngine::extract_tweet_id("https://x.com/sol_user03/status/2114358699577966604?a=rehAlfsZWd1bq"),
            Some("2114358699577966604".to_string())
        );
        assert_eq!(
            TwitterEngine::extract_tweet_id("https://twitter.com/NASA/status/123456789/photo/1"),
            Some("123456789".to_string())
        );
        assert_eq!(
            TwitterEngine::extract_tweet_id("https://x.com/i/status/999888777"),
            Some("999888777".to_string())
        );
    }

    #[test]
    fn test_clean_url() {
        assert_eq!(
            TwitterEngine::clean_url("https://x.com/sol_user03/status/2114358699577966604?a=rehAlfsZWd1bq"),
            "https://x.com/i/status/2114358699577966604"
        );
        assert_eq!(
            TwitterEngine::clean_url("https://twitter.com/user/status/12345/photo/1"),
            "https://x.com/i/status/12345"
        );
    }

    #[test]
    fn test_sanitize_title() {
        let title = TwitterEngine::sanitize_title(
            "-Random Fortnite Comp Edit-\n🔞🔞🔞\n#goon #Gooner https://t.co/abc",
            "2114358699577966604"
        );
        assert_eq!(title, "-Random Fortnite Comp Edit-");

        let empty_title = TwitterEngine::sanitize_title("", "12345");
        assert_eq!(empty_title, "Twitter_12345");
    }

    #[tokio::test]
    async fn test_fetch_twitter_video_preview() {
        let url = "https://x.com/sol_user03/status/2114358699577966604?a=rehAlfsZWd1bq";
        let res = TwitterEngine::fetch_twitter_preview(url).await;
        assert!(res.is_ok(), "Should successfully fetch video preview for sol_user03 tweet");
        let preview = res.unwrap();
        assert_eq!(preview.is_gallery, Some(false));
        assert!(preview.thumbnail.is_some());
        assert!(preview.duration.is_some());
        assert_eq!(preview.uploader, Some("@sol_user03".to_string()));
    }

    #[tokio::test]
    async fn test_resolve_best_video_stream() {
        let url = "https://x.com/sol_user03/status/2114358699577966604?a=rehAlfsZWd1bq";
        let res = TwitterEngine::resolve_best_video_stream(url).await;
        assert!(res.is_some(), "Should resolve stream for sol_user03 tweet");
        let (stream_url, title) = res.unwrap();
        assert!(stream_url.contains("video.twimg.com"));
        assert!(stream_url.ends_with(".mp4") || stream_url.contains(".mp4?"));
        assert!(!title.is_empty());
    }

    #[tokio::test]
    async fn test_fetch_twitter_photo_preview() {
        let url = "https://x.com/aakarshasawaa/status/2117987064432238609";
        let res = TwitterEngine::fetch_twitter_preview(url).await;
        assert!(res.is_ok(), "Should successfully fetch photo preview");
        let preview = res.unwrap();
        assert_eq!(preview.is_gallery, Some(true));
        assert_eq!(preview.gallery_count, Some(1));
        assert!(preview.gallery_items.is_some());
        let items = preview.gallery_items.unwrap();
        assert_eq!(items.len(), 1);
        assert!(items[0].url.contains("pbs.twimg.com/media/"));
    }

    #[tokio::test]
    async fn test_fetch_twitter_carousel_preview() {
        let url = "https://x.com/DimePieceChicks/status/842843950914437121";
        let res = TwitterEngine::fetch_twitter_preview(url).await;
        assert!(res.is_ok(), "Should successfully fetch carousel preview");
        let preview = res.unwrap();
        assert_eq!(preview.is_gallery, Some(true));
        assert_eq!(preview.gallery_count, Some(3));
        assert!(preview.gallery_items.is_some());
        let items = preview.gallery_items.unwrap();
        assert_eq!(items.len(), 3);
        for item in &items {
            assert!(item.url.contains("pbs.twimg.com/media/"));
        }
    }
}
