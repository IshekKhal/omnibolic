use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use tokio::sync::Mutex;

use crate::app_paths;
use crate::downloader::Downloader;
use crate::models::{EngineBootstrapProgress, SystemEngineStatus};

static BOOTSTRAP_LOCK: OnceLock<Arc<Mutex<()>>> = OnceLock::new();
static IS_BOOTSTRAPPING: AtomicBool = AtomicBool::new(false);

fn bootstrap_lock() -> &'static Arc<Mutex<()>> {
    BOOTSTRAP_LOCK.get_or_init(|| Arc::new(Mutex::new(())))
}

pub struct EngineManager;

impl EngineManager {
    pub fn is_bootstrapping() -> bool {
        IS_BOOTSTRAPPING.load(Ordering::SeqCst)
    }

    /// Reads an executable's `--version` output cleanly with `CREATE_NO_WINDOW`.
    pub fn read_tool_version(bin_path: &Path) -> Option<String> {
        let mut cmd = std::process::Command::new(bin_path);
        cmd.arg("--version");
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let out = cmd.output().ok()?;
        if !out.status.success() {
            return None;
        }
        let raw = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if raw.is_empty() {
            None
        } else {
            Some(raw.lines().next().unwrap_or(&raw).trim().to_string())
        }
    }

    /// Parses Deno version output (`deno 2.9.9 ...` or `2.9.9`) and verifies `>= 2.3.0`.
    pub fn is_deno_version_sufficient(version_str: &str) -> bool {
        let cleaned = version_str
            .trim()
            .strip_prefix("deno ")
            .unwrap_or(version_str.trim())
            .split_whitespace()
            .next()
            .unwrap_or("");
        let mut parts = cleaned.trim_start_matches('v').split('.');
        let major: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        let minor: u32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        major > 2 || (major == 2 && minor >= 3)
    }

    /// Computes lowercase hex SHA-256 of a local file.
    pub fn compute_sha256_hex(path: &Path) -> Result<String, String> {
        let file = File::open(path).map_err(|e| format!("Failed to open file for SHA-256: {}", e))?;
        let mut reader = BufReader::new(file);
        let mut hasher = Sha256::new();
        let mut buf = [0u8; 65536];
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| format!("Failed to read file for SHA-256: {}", e))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        let digest = hasher.finalize();
        Ok(digest.iter().map(|b| format!("{:02x}", b)).collect())
    }

    /// Extracts a 64-char SHA-256 hex digest from standard checksums or PowerShell `Get-FileHash` output.
    pub fn parse_sha256_for_asset(text: &str, asset_name: &str) -> Option<String> {
        // 1. Standard `<hex>  <filename>` or `<hex> *<filename>`
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let mut tokens = trimmed.split_whitespace();
            if let (Some(hash_cand), Some(file_cand)) = (tokens.next(), tokens.next()) {
                let clean_file = file_cand.trim_start_matches('*');
                if clean_file == asset_name
                    && hash_cand.len() == 64
                    && hash_cand.chars().all(|c| c.is_ascii_hexdigit())
                {
                    return Some(hash_cand.to_ascii_lowercase());
                }
            }
        }

        // 2. PowerShell Get-FileHash (`Hash      : <64HEX>`) used by Deno `.sha256sum`
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("Hash") {
                if let Some((_, val)) = rest.split_once(':') {
                    let candidate = val.trim();
                    if candidate.len() == 64 && candidate.chars().all(|c| c.is_ascii_hexdigit()) {
                        return Some(candidate.to_ascii_lowercase());
                    }
                }
            }
        }

        None
    }

    /// Returns true if any managed engine binary is missing (or Deno is `< 2.3.0`) on Windows.
    pub fn needs_bootstrap() -> bool {
        #[cfg(not(target_os = "windows"))]
        {
            false
        }
        #[cfg(target_os = "windows")]
        {
            let Some(bin_dir) = app_paths::managed_bin_dir() else {
                return false;
            };
            let required = ["yt-dlp.exe", "deno.exe", "ffmpeg.exe", "ffprobe.exe", "gallery-dl.exe"];
            for exe in required {
                if !bin_dir.join(exe).is_file() {
                    return true;
                }
            }
            if let Some(ver) = Self::read_tool_version(&bin_dir.join("deno.exe")) {
                if !Self::is_deno_version_sufficient(&ver) {
                    return true;
                }
            } else {
                return true;
            }
            false
        }
    }

    fn build_engine_http_client() -> reqwest::Client {
        reqwest::Client::builder()
            .user_agent("Omnibolic/1.0")
            .connect_timeout(std::time::Duration::from_secs(15))
            .read_timeout(std::time::Duration::from_secs(90))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    }

    fn emit_progress(
        app: &AppHandle,
        tool: &str,
        stage: &str,
        percent: f32,
        speed: &str,
        downloaded_bytes: u64,
        total_bytes: Option<u64>,
        message: &str,
        completed_steps: usize,
        total_steps: usize,
    ) {
        let payload = EngineBootstrapProgress {
            tool: tool.to_string(),
            stage: stage.to_string(),
            percent,
            speed: speed.to_string(),
            downloaded_bytes,
            total_bytes,
            message: message.to_string(),
            completed_steps,
            total_steps,
        };
        let _ = app.emit("engine:bootstrap", &payload);
    }

    async fn stream_download_with_client<F>(
        client: &reqwest::Client,
        url: &str,
        dest: &Path,
        mut on_progress: F,
    ) -> Result<u64, String>
    where
        F: FnMut(u64, Option<u64>, f64),
    {
        let mut resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Request failed for {}: {}", url, e))?;

        if !resp.status().is_success() {
            return Err(format!("HTTP {} downloading {}", resp.status(), url));
        }

        let total = resp.content_length();
        let mut file = tokio::fs::File::create(dest)
            .await
            .map_err(|e| format!("Failed to create {}: {}", dest.display(), e))?;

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

    fn atomic_install_with_rollback(staging_file: &Path, target_file: &Path) -> Result<(), String> {
        if let Some(parent) = target_file.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create bin dir {}: {}", parent.display(), e))?;
        }

        let backup_file = PathBuf::from(format!("{}.bak", target_file.display()));
        let had_existing = target_file.exists();
        if had_existing {
            if backup_file.exists() {
                let _ = fs::remove_file(&backup_file);
            }
            fs::rename(target_file, &backup_file).map_err(|e| {
                format!(
                    "Failed to back up existing {}: {} (close active downloads and retry)",
                    target_file.display(),
                    e
                )
            })?;
        }

        if let Err(e) = fs::rename(staging_file, target_file) {
            if had_existing && backup_file.exists() {
                let _ = fs::rename(&backup_file, target_file);
            }
            return Err(format!(
                "Failed to install {} into {}: {}",
                staging_file.display(),
                target_file.display(),
                e
            ));
        }

        Ok(())
    }

    /// Installs missing engines or updates existing ones into Omnibolic's isolated `bin` directory.
    pub async fn install_or_repair_engines(
        app: &AppHandle,
        check_updates: bool,
    ) -> Result<SystemEngineStatus, String> {
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (app, check_updates);
            return Ok(Downloader::check_system_engines());
        }

        #[cfg(target_os = "windows")]
        {
            let _guard = bootstrap_lock().lock().await;
            IS_BOOTSTRAPPING.store(true, Ordering::SeqCst);

            struct ResetFlag;
            impl Drop for ResetFlag {
                fn drop(&mut self) {
                    IS_BOOTSTRAPPING.store(false, Ordering::SeqCst);
                }
            }
            let _reset = ResetFlag;

            let bin_dir = app_paths::managed_bin_dir()
                .ok_or_else(|| "Could not determine Omnibolic managed bin directory".to_string())?;
            let staging_dir = bin_dir.join(".staging");
            tokio::fs::create_dir_all(&staging_dir)
                .await
                .map_err(|e| format!("Failed to create staging directory: {}", e))?;

            let client = Self::build_engine_http_client();
            let total_steps = 4usize;
            let mut completed_steps = 0usize;

            // 1. yt-dlp.exe
            Self::ensure_ytdlp(&client, app, &bin_dir, &staging_dir, check_updates, completed_steps, total_steps).await?;
            completed_steps += 1;

            // 2. deno.exe (>= 2.3.0)
            Self::ensure_deno(&client, app, &bin_dir, &staging_dir, check_updates, completed_steps, total_steps).await?;
            completed_steps += 1;

            // 3. ffmpeg.exe + ffprobe.exe
            Self::ensure_ffmpeg(&client, app, &bin_dir, &staging_dir, check_updates, completed_steps, total_steps).await?;
            completed_steps += 1;

            // 4. gallery-dl.exe
            Self::ensure_gallery_dl(&client, app, &bin_dir, &staging_dir, check_updates, completed_steps, total_steps).await?;
            completed_steps += 1;

            let _ = tokio::fs::remove_dir_all(&staging_dir).await;

            Self::emit_progress(
                app,
                "all",
                "complete",
                100.0,
                "-",
                0,
                None,
                "All isolated media engines verified and ready.",
                completed_steps,
                total_steps,
            );

            Ok(Downloader::check_system_engines())
        }
    }

    #[cfg(target_os = "windows")]
    async fn ensure_ytdlp(
        client: &reqwest::Client,
        app: &AppHandle,
        bin_dir: &Path,
        staging_dir: &Path,
        check_updates: bool,
        completed_steps: usize,
        total_steps: usize,
    ) -> Result<(), String> {
        let target = bin_dir.join("yt-dlp.exe");
        let asset_name = if cfg!(target_arch = "aarch64") {
            "yt-dlp_arm64.exe"
        } else {
            "yt-dlp.exe"
        };

        Self::emit_progress(
            app,
            "yt-dlp",
            "checking",
            0.0,
            "-",
            0,
            None,
            "Checking yt-dlp release...",
            completed_steps,
            total_steps,
        );

        let local_ver = if target.is_file() {
            Self::read_tool_version(&target)
        } else {
            None
        };

        if target.is_file() && local_ver.is_some() && !check_updates {
            Self::emit_progress(app, "yt-dlp", "ready", 100.0, "-", 0, None, "yt-dlp ready", completed_steps, total_steps);
            return Ok(());
        }

        if check_updates {
            if let Some(ref cur_ver) = local_ver {
                if let Ok(resp) = client
                    .get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
                    .send()
                    .await
                {
                    if resp.status().is_success() {
                        if let Ok(json) = resp.json::<serde_json::Value>().await {
                            if let Some(tag) = json["tag_name"].as_str() {
                                if tag.trim_start_matches('v') == cur_ver.trim_start_matches('v') {
                                    Self::emit_progress(
                                        app,
                                        "yt-dlp",
                                        "ready",
                                        100.0,
                                        "-",
                                        0,
                                        None,
                                        &format!("yt-dlp {} is up to date", cur_ver),
                                        completed_steps,
                                        total_steps,
                                    );
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }
        }

        let sums_text = client
            .get("https://github.com/yt-dlp/yt-dlp/releases/latest/download/SHA2-256SUMS")
            .send()
            .await
            .map_err(|e| format!("Failed to fetch yt-dlp SHA2-256SUMS: {}", e))?
            .text()
            .await
            .map_err(|e| format!("Failed to read yt-dlp SHA2-256SUMS: {}", e))?;

        let expected_sha = Self::parse_sha256_for_asset(&sums_text, asset_name)
            .ok_or_else(|| format!("SHA-256 entry for {} not found in SHA2-256SUMS", asset_name))?;

        let url = format!("https://github.com/yt-dlp/yt-dlp/releases/latest/download/{}", asset_name);
        let staged = staging_dir.join("yt-dlp.exe.tmp");

        Self::stream_download_with_client(client, &url, &staged, |dl, total_opt, speed_bps| {
            let pct = total_opt
                .filter(|&t| t > 0)
                .map(|t| (dl as f32 / t as f32) * 100.0)
                .unwrap_or(0.0);
            Self::emit_progress(
                app,
                "yt-dlp",
                "downloading",
                pct,
                &Downloader::format_speed(speed_bps),
                dl,
                total_opt,
                "Downloading yt-dlp.exe...",
                completed_steps,
                total_steps,
            );
        })
        .await?;

        Self::emit_progress(app, "yt-dlp", "verifying", 99.0, "-", 0, None, "Verifying SHA-256 checksum...", completed_steps, total_steps);
        let actual_sha = Self::compute_sha256_hex(&staged)?;
        if actual_sha != expected_sha {
            let _ = tokio::fs::remove_file(&staged).await;
            return Err(format!("yt-dlp SHA-256 mismatch: expected {}, got {}", expected_sha, actual_sha));
        }

        Self::atomic_install_with_rollback(&staged, &target)?;
        Self::emit_progress(app, "yt-dlp", "ready", 100.0, "-", 0, None, "yt-dlp.exe installed", completed_steps, total_steps);
        Ok(())
    }

    #[cfg(target_os = "windows")]
    async fn ensure_deno(
        client: &reqwest::Client,
        app: &AppHandle,
        bin_dir: &Path,
        staging_dir: &Path,
        check_updates: bool,
        completed_steps: usize,
        total_steps: usize,
    ) -> Result<(), String> {
        let target = bin_dir.join("deno.exe");
        let zip_name = if cfg!(target_arch = "aarch64") {
            "deno-aarch64-pc-windows-msvc.zip"
        } else {
            "deno-x86_64-pc-windows-msvc.zip"
        };

        Self::emit_progress(app, "deno", "checking", 0.0, "-", 0, None, "Checking Deno JS runtime...", completed_steps, total_steps);

        let local_ver = if target.is_file() {
            Self::read_tool_version(&target)
        } else {
            None
        };
        let local_sufficient = local_ver
            .as_deref()
            .map(Self::is_deno_version_sufficient)
            .unwrap_or(false);

        if target.is_file() && local_sufficient && !check_updates {
            Self::emit_progress(app, "deno", "ready", 100.0, "-", 0, None, "Deno ready", completed_steps, total_steps);
            return Ok(());
        }

        if check_updates && local_sufficient {
            if let Some(ref cur_ver) = local_ver {
                let clean_local = cur_ver
                    .strip_prefix("deno ")
                    .unwrap_or(cur_ver)
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                if let Ok(resp) = client
                    .get("https://api.github.com/repos/denoland/deno/releases/latest")
                    .send()
                    .await
                {
                    if resp.status().is_success() {
                        if let Ok(json) = resp.json::<serde_json::Value>().await {
                            if let Some(tag) = json["tag_name"].as_str() {
                                if tag.trim_start_matches('v') == clean_local {
                                    Self::emit_progress(
                                        app,
                                        "deno",
                                        "ready",
                                        100.0,
                                        "-",
                                        0,
                                        None,
                                        &format!("Deno v{} is up to date", clean_local),
                                        completed_steps,
                                        total_steps,
                                    );
                                    return Ok(());
                                }
                            }
                        }
                    }
                }
            }
        }

        let sum_url = format!("https://github.com/denoland/deno/releases/latest/download/{}.sha256sum", zip_name);
        let sum_text = client
            .get(&sum_url)
            .send()
            .await
            .map_err(|e| format!("Failed to fetch Deno checksum: {}", e))?
            .text()
            .await
            .map_err(|e| format!("Failed to read Deno checksum: {}", e))?;

        let expected_sha = Self::parse_sha256_for_asset(&sum_text, zip_name)
            .ok_or_else(|| format!("SHA-256 entry for {} not found", zip_name))?;

        let zip_url = format!("https://github.com/denoland/deno/releases/latest/download/{}", zip_name);
        let staged_zip = staging_dir.join(format!("{}.tmp", zip_name));

        Self::stream_download_with_client(client, &zip_url, &staged_zip, |dl, total_opt, speed_bps| {
            let pct = total_opt
                .filter(|&t| t > 0)
                .map(|t| (dl as f32 / t as f32) * 100.0)
                .unwrap_or(0.0);
            Self::emit_progress(
                app,
                "deno",
                "downloading",
                pct,
                &Downloader::format_speed(speed_bps),
                dl,
                total_opt,
                "Downloading Deno runtime...",
                completed_steps,
                total_steps,
            );
        })
        .await?;

        Self::emit_progress(app, "deno", "verifying", 98.0, "-", 0, None, "Verifying Deno SHA-256...", completed_steps, total_steps);
        let actual_sha = Self::compute_sha256_hex(&staged_zip)?;
        if actual_sha != expected_sha {
            let _ = tokio::fs::remove_file(&staged_zip).await;
            return Err(format!("Deno SHA-256 mismatch: expected {}, got {}", expected_sha, actual_sha));
        }

        Self::emit_progress(app, "deno", "extracting", 99.0, "-", 0, None, "Extracting deno.exe...", completed_steps, total_steps);
        let staged_exe = staging_dir.join("deno.exe.tmp");
        let zip_clone = staged_zip.clone();
        let exe_clone = staged_exe.clone();
        tokio::task::spawn_blocking(move || Self::extract_single_from_zip(&zip_clone, "deno.exe", &exe_clone))
            .await
            .map_err(|e| format!("Zip task panicked: {}", e))??;

        let _ = tokio::fs::remove_file(&staged_zip).await;
        Self::atomic_install_with_rollback(&staged_exe, &target)?;
        Self::emit_progress(app, "deno", "ready", 100.0, "-", 0, None, "deno.exe installed", completed_steps, total_steps);
        Ok(())
    }

    #[cfg(target_os = "windows")]
    async fn ensure_ffmpeg(
        client: &reqwest::Client,
        app: &AppHandle,
        bin_dir: &Path,
        staging_dir: &Path,
        check_updates: bool,
        completed_steps: usize,
        total_steps: usize,
    ) -> Result<(), String> {
        let ffmpeg_target = bin_dir.join("ffmpeg.exe");
        let ffprobe_target = bin_dir.join("ffprobe.exe");
        let marker_path = bin_dir.join(".ffmpeg.sha256");

        let zip_name = if cfg!(target_arch = "aarch64") {
            "ffmpeg-master-latest-winarm64-gpl.zip"
        } else {
            "ffmpeg-master-latest-win64-gpl.zip"
        };

        Self::emit_progress(app, "ffmpeg", "checking", 0.0, "-", 0, None, "Checking FFmpeg + FFprobe...", completed_steps, total_steps);

        let both_present = ffmpeg_target.is_file() && ffprobe_target.is_file();
        if both_present && !check_updates {
            Self::emit_progress(app, "ffmpeg", "ready", 100.0, "-", 0, None, "FFmpeg & FFprobe ready", completed_steps, total_steps);
            return Ok(());
        }

        let sums_text = client
            .get("https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/checksums.sha256")
            .send()
            .await
            .map_err(|e| format!("Failed to fetch FFmpeg checksums: {}", e))?
            .text()
            .await
            .map_err(|e| format!("Failed to read FFmpeg checksums: {}", e))?;

        let expected_sha = Self::parse_sha256_for_asset(&sums_text, zip_name)
            .ok_or_else(|| format!("SHA-256 entry for {} not found", zip_name))?;

        if both_present && check_updates {
            if let Ok(saved_sha) = tokio::fs::read_to_string(&marker_path).await {
                if saved_sha.trim().eq_ignore_ascii_case(&expected_sha) {
                    Self::emit_progress(app, "ffmpeg", "ready", 100.0, "-", 0, None, "FFmpeg & FFprobe are up to date", completed_steps, total_steps);
                    return Ok(());
                }
            }
        }

        let zip_url = format!("https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/{}", zip_name);
        let staged_zip = staging_dir.join(format!("{}.tmp", zip_name));

        Self::stream_download_with_client(client, &zip_url, &staged_zip, |dl, total_opt, speed_bps| {
            let pct = total_opt
                .filter(|&t| t > 0)
                .map(|t| (dl as f32 / t as f32) * 100.0)
                .unwrap_or(0.0);
            Self::emit_progress(
                app,
                "ffmpeg",
                "downloading",
                pct,
                &Downloader::format_speed(speed_bps),
                dl,
                total_opt,
                "Downloading FFmpeg GPL bundle...",
                completed_steps,
                total_steps,
            );
        })
        .await?;

        Self::emit_progress(app, "ffmpeg", "verifying", 97.0, "-", 0, None, "Verifying FFmpeg archive SHA-256...", completed_steps, total_steps);
        let actual_sha = Self::compute_sha256_hex(&staged_zip)?;
        if actual_sha != expected_sha {
            let _ = tokio::fs::remove_file(&staged_zip).await;
            return Err(format!("FFmpeg SHA-256 mismatch: expected {}, got {}", expected_sha, actual_sha));
        }

        Self::emit_progress(app, "ffmpeg", "extracting", 99.0, "-", 0, None, "Extracting ffmpeg.exe & ffprobe.exe...", completed_steps, total_steps);
        let staged_ffmpeg = staging_dir.join("ffmpeg.exe.tmp");
        let staged_ffprobe = staging_dir.join("ffprobe.exe.tmp");
        let zip_clone = staged_zip.clone();
        let ff_clone = staged_ffmpeg.clone();
        let fp_clone = staged_ffprobe.clone();

        tokio::task::spawn_blocking(move || {
            Self::extract_single_from_zip(&zip_clone, "ffmpeg.exe", &ff_clone)?;
            Self::extract_single_from_zip(&zip_clone, "ffprobe.exe", &fp_clone)
        })
        .await
        .map_err(|e| format!("FFmpeg extract task panicked: {}", e))??;

        let _ = tokio::fs::remove_file(&staged_zip).await;

        Self::atomic_install_with_rollback(&staged_ffmpeg, &ffmpeg_target)?;
        Self::atomic_install_with_rollback(&staged_ffprobe, &ffprobe_target)?;
        let _ = tokio::fs::write(&marker_path, &expected_sha).await;

        Self::emit_progress(app, "ffmpeg", "ready", 100.0, "-", 0, None, "ffmpeg.exe & ffprobe.exe installed", completed_steps, total_steps);
        Ok(())
    }

    #[cfg(target_os = "windows")]
    async fn ensure_gallery_dl(
        client: &reqwest::Client,
        app: &AppHandle,
        bin_dir: &Path,
        staging_dir: &Path,
        check_updates: bool,
        completed_steps: usize,
        total_steps: usize,
    ) -> Result<(), String> {
        let target = bin_dir.join("gallery-dl.exe");
        Self::emit_progress(app, "gallery-dl", "checking", 0.0, "-", 0, None, "Checking gallery-dl release...", completed_steps, total_steps);

        let local_ver = if target.is_file() {
            Self::read_tool_version(&target)
        } else {
            None
        };

        if target.is_file() && local_ver.is_some() && !check_updates {
            Self::emit_progress(app, "gallery-dl", "ready", 100.0, "-", 0, None, "gallery-dl ready", completed_steps, total_steps);
            return Ok(());
        }

        // Note: gallery-dl moved active releases to Codeberg; check Codeberg first, then fall back to GitHub.
        let mut selected: Option<(String, String, Option<String>)> = None;

        if let Ok(resp) = client
            .get("https://codeberg.org/api/v1/repos/mikf/gallery-dl/releases?limit=5")
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(releases) = resp.json::<Vec<serde_json::Value>>().await {
                    for rel in releases {
                        let tag = rel["tag_name"].as_str().unwrap_or("").to_string();
                        if let Some(assets) = rel["assets"].as_array() {
                            if let Some(asset) = assets.iter().find(|a| a["name"].as_str() == Some("gallery-dl.exe")) {
                                if let Some(url) = asset["browser_download_url"].as_str() {
                                    let mut sha_opt = None;
                                    if let Some(sums_url) = assets
                                        .iter()
                                        .find(|a| a["name"].as_str() == Some("SHA256SUMS"))
                                        .and_then(|a| a["browser_download_url"].as_str())
                                    {
                                        if let Ok(s_resp) = client.get(sums_url).send().await {
                                            if s_resp.status().is_success() {
                                                if let Ok(s_text) = s_resp.text().await {
                                                    sha_opt = Self::parse_sha256_for_asset(&s_text, "gallery-dl.exe");
                                                }
                                            }
                                        }
                                    }
                                    selected = Some((tag, url.to_string(), sha_opt));
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        if selected.is_none() {
            if let Ok(resp) = client
                .get("https://api.github.com/repos/mikf/gallery-dl/releases?per_page=30")
                .send()
                .await
            {
                if resp.status().is_success() {
                    if let Ok(releases) = resp.json::<Vec<serde_json::Value>>().await {
                        for rel in releases {
                            let tag = rel["tag_name"].as_str().unwrap_or("").to_string();
                            if let Some(assets) = rel["assets"].as_array() {
                                if let Some(asset) = assets.iter().find(|a| a["name"].as_str() == Some("gallery-dl.exe")) {
                                    if let Some(url) = asset["browser_download_url"].as_str() {
                                        let sha = asset["digest"]
                                            .as_str()
                                            .and_then(|d| d.strip_prefix("sha256:"))
                                            .map(|s| s.to_ascii_lowercase());
                                        selected = Some((tag, url.to_string(), sha));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        let (tag, dl_url, expected_sha_opt) = selected
            .ok_or_else(|| "Could not find a Windows gallery-dl.exe asset from Codeberg or GitHub releases".to_string())?;

        if check_updates {
            if let Some(ref cur_ver) = local_ver {
                if tag.trim_start_matches('v') == cur_ver.trim_start_matches('v') {
                    Self::emit_progress(
                        app,
                        "gallery-dl",
                        "ready",
                        100.0,
                        "-",
                        0,
                        None,
                        &format!("gallery-dl v{} is up to date", cur_ver),
                        completed_steps,
                        total_steps,
                    );
                    return Ok(());
                }
            }
        }

        let staged = staging_dir.join("gallery-dl.exe.tmp");
        Self::stream_download_with_client(client, &dl_url, &staged, |dl, total_opt, speed_bps| {
            let pct = total_opt
                .filter(|&t| t > 0)
                .map(|t| (dl as f32 / t as f32) * 100.0)
                .unwrap_or(0.0);
            Self::emit_progress(
                app,
                "gallery-dl",
                "downloading",
                pct,
                &Downloader::format_speed(speed_bps),
                dl,
                total_opt,
                "Downloading gallery-dl.exe...",
                completed_steps,
                total_steps,
            );
        })
        .await?;

        if let Some(expected_sha) = expected_sha_opt {
            Self::emit_progress(app, "gallery-dl", "verifying", 99.0, "-", 0, None, "Verifying gallery-dl SHA-256...", completed_steps, total_steps);
            let actual_sha = Self::compute_sha256_hex(&staged)?;
            if actual_sha != expected_sha {
                let _ = tokio::fs::remove_file(&staged).await;
                return Err(format!("gallery-dl SHA-256 mismatch: expected {}, got {}", expected_sha, actual_sha));
            }
        }

        Self::atomic_install_with_rollback(&staged, &target)?;
        Self::emit_progress(app, "gallery-dl", "ready", 100.0, "-", 0, None, "gallery-dl.exe installed", completed_steps, total_steps);
        Ok(())
    }

    #[cfg(target_os = "windows")]
    fn extract_single_from_zip(zip_path: &Path, target_filename: &str, dest_path: &Path) -> Result<(), String> {
        let file = File::open(zip_path)
            .map_err(|e| format!("Failed to open zip {}: {}", zip_path.display(), e))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| format!("Failed to parse zip {}: {}", zip_path.display(), e))?;

        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("Failed to read zip entry {}: {}", i, e))?;
            if entry.is_dir() {
                continue;
            }
            let entry_name = Path::new(entry.name())
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if entry_name.eq_ignore_ascii_case(target_filename) {
                let mut out_file = File::create(dest_path)
                    .map_err(|e| format!("Failed to create {}: {}", dest_path.display(), e))?;
                std::io::copy(&mut entry, &mut out_file)
                    .map_err(|e| format!("Failed to extract {}: {}", target_filename, e))?;
                return Ok(());
            }
        }

        Err(format!("{} not found inside {}", target_filename, zip_path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_sha256_formats() {
        let ytdlp_sums = "4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6  yt-dlp.exe\n\
                          3d672ebda85418e572033f6239c9f93f1c93b0db4f85460a84e62333e3e2a229  yt-dlp_arm64.exe\n";
        assert_eq!(
            EngineManager::parse_sha256_for_asset(ytdlp_sums, "yt-dlp.exe").as_deref(),
            Some("4ecf269cf8d492df9a1e5c8b52658a2b531bb18cb7739045229707fa3d8c76b6")
        );

        let deno_sum = "Algorithm : SHA256\nHash      : EFDEB5D780FABA02B4AF2DDDAAAE6B360C188F97F0E43774DF56E0240B7AEADE\nPath      : C:\\a\\deno.zip\n";
        assert_eq!(
            EngineManager::parse_sha256_for_asset(deno_sum, "deno-x86_64-pc-windows-msvc.zip").as_deref(),
            Some("efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade")
        );
    }

    #[test]
    fn test_deno_version_check() {
        assert!(EngineManager::is_deno_version_sufficient("deno 2.9.9 (stable, release, x86_64-pc-windows-msvc)"));
        assert!(EngineManager::is_deno_version_sufficient("deno 2.3.0"));
        assert!(!EngineManager::is_deno_version_sufficient("deno 2.2.9"));
        assert!(!EngineManager::is_deno_version_sufficient("deno 1.46.0"));
    }
}
