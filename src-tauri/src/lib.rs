pub mod app_paths;
pub mod browser_detector;
pub mod cookie_engine;
pub mod downloader;
pub mod engine_manager;
pub mod gallery;
pub mod models;
pub mod settings;
pub mod twitter;
pub mod types;

#[cfg(target_os = "macos")]
use tauri_nspanel::{tauri_panel, panel_event, ManagerExt, WebviewWindowExt};

#[cfg(target_os = "macos")]
tauri_panel! {
    TrayPanel {
        config: {
            can_become_key_window: true,
            is_floating_panel: true,
        }
    }
}

#[cfg(target_os = "macos")]
panel_event! {
    TrayEventHandler {
        window_did_resign_key(notification: &NSNotification) -> ()
    }
}

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager, State};

use crate::browser_detector::BrowserDetector;
use crate::cookie_engine::CookieEngine;
use crate::downloader::{Downloader, DownloaderState};
use crate::engine_manager::EngineManager;
use crate::models::{
    AppSettings, DownloadItem, DownloadOptions, MediaPreviewInfo, ProfileOption,
    SiteMatrixRow, SiteSession, SystemEngineStatus,
};
use crate::settings::SettingsManager;

pub struct AppState {
    pub settings_mgr: Arc<SettingsManager>,
    pub downloader_state: Arc<DownloaderState>,
    pub last_activity_epoch_secs: Arc<AtomicU64>,
    pub is_quitting: Arc<AtomicBool>,
}

static TRAY_ANCHOR_TOP: AtomicBool = AtomicBool::new(false);

#[tauri::command]
fn get_tray_anchor() -> String {
    if cfg!(target_os = "macos") || TRAY_ANCHOR_TOP.load(Ordering::SeqCst) {
        "top".to_string()
    } else {
        "bottom".to_string()
    }
}

#[cfg(target_os = "windows")]
fn is_windows_taskbar_light() -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ, REG_DWORD,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    let subkey = to_wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let value_name = to_wide("SystemUsesLightTheme");
    let mut hkey = std::ptr::null_mut();

    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut data: u32 = 0;
        let mut data_size: u32 = std::mem::size_of::<u32>() as u32;
        let mut reg_type: u32 = 0;
        let status = RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            std::ptr::null(),
            &mut reg_type,
            &mut data as *mut u32 as *mut u8,
            &mut data_size,
        );
        RegCloseKey(hkey);
        status == 0 && reg_type == REG_DWORD && data == 1
    }
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn touch_activity(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state
            .last_activity_epoch_secs
            .store(now_epoch_secs(), Ordering::SeqCst);
    }
}

#[cfg(target_os = "macos")]
fn configure_tray_panel(app: &AppHandle, tray_win: &tauri::WebviewWindow) {
    if let Ok(panel) = tray_win.to_panel::<TrayPanel>() {
        let ns_panel = panel.as_panel();
        use tauri_nspanel::objc2_app_kit::{NSColor, NSWindowCollectionBehavior, NSWindowStyleMask};
        let mut behavior = ns_panel.collectionBehavior();
        behavior |= NSWindowCollectionBehavior::CanJoinAllSpaces;
        behavior |= NSWindowCollectionBehavior::FullScreenAuxiliary;
        ns_panel.setCollectionBehavior(behavior);

        let mut mask = ns_panel.styleMask();
        mask |= NSWindowStyleMask::NonactivatingPanel;
        ns_panel.setStyleMask(mask);

        ns_panel.setLevel(101);
        ns_panel.setOpaque(false);
        ns_panel.setBackgroundColor(Some(&NSColor::clearColor()));
        ns_panel.setHasShadow(false);

        let handler = TrayEventHandler::new();
        let handle = app.clone();
        handler.window_did_resign_key(move |_| {
            touch_activity(&handle);
            if let Ok(p) = handle.get_webview_panel("tray") {
                p.hide();
            }
        });
        panel.set_event_handler(Some(handler.as_ref()));
    }
}

#[cfg(target_os = "windows")]
fn configure_windows_main_window(main_win: &tauri::WebviewWindow) {
    let (work_x, work_y, work_w, work_h) = main_win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| main_win.primary_monitor().ok().flatten())
        .map(|m| {
            let s = m.scale_factor();
            let wa = m.work_area();
            let pos = wa.position.to_logical::<f64>(s);
            let size = wa.size.to_logical::<f64>(s);
            (pos.x, pos.y, size.width, size.height)
        })
        .unwrap_or((0.0, 0.0, 1920.0, 1032.0));

    let raw_h = (work_h * 0.78).clamp(640.0, 960.0);
    let raw_w = (raw_h * 1.5).min(work_w * 0.88);
    let w = raw_w.round();
    let h = (raw_w / 1.5).round();

    let _ = main_win.set_maximizable(false);
    let _ = main_win.set_min_size(Some(tauri::LogicalSize::new((w * 0.88).round(), (h * 0.88).round())));
    let _ = main_win.set_max_size(Some(tauri::LogicalSize::new((w * 1.12).round(), (h * 1.12).round())));
    let _ = main_win.set_size(tauri::LogicalSize::new(w, h));
    let _ = main_win.set_position(tauri::LogicalPosition::new(
        work_x + ((work_w - w) / 2.0).max(0.0),
        work_y + ((work_h - h) / 2.0).max(0.0),
    ));
}

fn ensure_main_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window("main") {
        return Some(w);
    }
    let cfg = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")?
        .clone();
    let win = tauri::WebviewWindowBuilder::from_config(app, &cfg)
        .ok()?
        .build()
        .ok()?;
    #[cfg(target_os = "windows")]
    configure_windows_main_window(&win);
    Some(win)
}

fn ensure_tray_window(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    if let Some(w) = app.get_webview_window("tray") {
        return Some(w);
    }
    let cfg = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "tray")?
        .clone();
    let win = tauri::WebviewWindowBuilder::from_config(app, &cfg)
        .ok()?
        .build()
        .ok()?;
    #[cfg(target_os = "macos")]
    configure_tray_panel(app, &win);
    Some(win)
}

fn unload_idle_webviews_on_main(app: &AppHandle) {
    if let Some(main_win) = app.get_webview_window("main") {
        if !main_win.is_visible().unwrap_or(false) {
            let _ = main_win.destroy();
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(panel) = app.get_webview_panel("tray") {
            if !panel.is_visible() {
                if let Some(tray_win) = panel.to_window() {
                    let _ = tray_win.destroy();
                }
            }
        } else if let Some(tray_win) = app.get_webview_window("tray") {
            if !tray_win.is_visible().unwrap_or(false) {
                let _ = tray_win.destroy();
            }
        }
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Some(tray_win) = app.get_webview_window("tray") {
            if !tray_win.is_visible().unwrap_or(false) {
                let _ = tray_win.destroy();
            }
        }
    }
}

#[tauri::command]
fn get_system_status() -> SystemEngineStatus {
    Downloader::check_system_engines()
}

#[tauri::command]
async fn install_or_repair_engines(
    app: AppHandle,
    check_updates: bool,
) -> Result<SystemEngineStatus, String> {
    touch_activity(&app);
    EngineManager::install_or_repair_engines(&app, check_updates).await
}

#[tauri::command]
fn get_engine_bootstrap_state() -> bool {
    EngineManager::is_bootstrapping()
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.settings_mgr.get()
}

#[tauri::command]
fn update_settings(app: AppHandle, state: State<'_, AppState>, settings: AppSettings) -> Result<(), String> {
    touch_activity(&app);
    state.settings_mgr.update(settings)
}

#[tauri::command]
fn scan_browser_profiles(state: State<'_, AppState>) -> Vec<crate::models::BrowserProfile> {
    let settings = state.settings_mgr.get();
    BrowserDetector::detect_all_profiles(&settings.custom_browser_paths)
}

#[tauri::command]
fn get_locked_browser_profiles(state: State<'_, AppState>) -> Vec<String> {
    let settings = state.settings_mgr.get();
    BrowserDetector::detect_all_profiles(&settings.custom_browser_paths)
        .into_iter()
        .filter(|p| CookieEngine::is_profile_db_locked(p))
        .map(|p| format!("{} ({})", p.browser_name, p.display_name))
        .collect()
}

/// Helper function to build the site-to-profile matrix for the UI
pub fn build_cookie_matrix(settings: &AppSettings) -> Vec<SiteMatrixRow> {
    let profiles = BrowserDetector::detect_all_profiles(&settings.custom_browser_paths);

    let sites = vec![
        ("instagram", "Instagram", "instagram.com", "instagram"),
        ("twitter", "X / Twitter", "x.com", "twitter"),
        ("reddit", "Reddit", "reddit.com", "reddit"),
        ("youtube", "YouTube", "youtube.com", "youtube"),
        ("tiktok", "TikTok", "tiktok.com", "tiktok"),
    ];

    let mut matrix = Vec::new();

    // Cache profile inspection so we don't re-extract from the same profile 5 times
    let mut profile_sessions_cache: HashMap<String, HashMap<String, crate::models::SiteSession>> = HashMap::new();
    for p in &profiles {
        let sessions = CookieEngine::inspect_profile_sessions(p);
        profile_sessions_cache.insert(p.id.clone(), sessions);
    }

    for (site_id, site_name, site_domain, icon) in sites {
        let mut valid_profiles = Vec::new();
        let mut profile_sessions_map: HashMap<String, SiteSession> = HashMap::new();
        let mut any_app_bound_blocked = false;

        for p in &profiles {
            if let Some(sessions) = profile_sessions_cache.get(&p.id) {
                if let Some(session) = sessions.get(site_id) {
                    if session.app_bound_encrypted && !session.has_session {
                        any_app_bound_blocked = true;
                    }
                    let has_any_signal = if cfg!(target_os = "windows") {
                        session.has_session || session.v20_session_detected
                    } else {
                        session.has_session || session.cookie_count > 0 || session.v20_session_detected
                    };

                    if has_any_signal {
                        profile_sessions_map.insert(p.id.clone(), session.clone());
                        let display_handle = session.account_handle.clone().or_else(|| session.account_id.clone());
                        let base_label = if let Some(ref handle) = session.account_handle {
                            if handle.contains('@') {
                                format!("{} ({}) - {}", p.browser_name, p.display_name, handle)
                            } else {
                                format!("{} ({}) - @{}", p.browser_name, p.display_name, handle)
                            }
                        } else if let Some(ref id) = session.account_id {
                            format!("{} ({}) - ID: {}", p.browser_name, p.display_name, id)
                        } else {
                            format!("{} ({})", p.browser_name, p.display_name)
                        };

                        let label = if !session.has_session && session.v20_session_detected {
                            format!("{} (v20)", base_label)
                        } else {
                            base_label
                        };

                        valid_profiles.push(ProfileOption {
                            profile_id: p.id.clone(),
                            label,
                            browser_name: p.browser_name.clone(),
                            account_id: session.account_id.clone(),
                            account_handle: display_handle,
                        });
                    }
                }
            }
        }

        // Include imported Netscape cookies.txt if configured for this site
        let imported_cookie_path = settings
            .imported_cookie_files
            .get(site_id)
            .filter(|path_str| std::path::Path::new(path_str).is_file())
            .cloned();

        if let Some(ref imported_path) = imported_cookie_path {
            let count = CookieEngine::count_netscape_cookies(std::path::Path::new(imported_path));
            if count > 0 {
                let imp_id = format!("imported_{}", site_id);
                let imp_session = SiteSession {
                    site_id: site_id.to_string(),
                    site_name: site_name.to_string(),
                    has_session: true,
                    account_id: None,
                    account_handle: Some("cookies.txt".to_string()),
                    cookie_count: count,
                    last_checked: Some(chrono::Utc::now().to_rfc3339()),
                    app_bound_encrypted: false,
                    v20_cookie_count: 0,
                    v20_session_detected: false,
                    db_locked_by_browser: false,
                };
                profile_sessions_map.insert(imp_id.clone(), imp_session);
                valid_profiles.push(ProfileOption {
                    profile_id: imp_id,
                    label: format!("Imported cookies.txt ({} cookies)", count),
                    browser_name: "Netscape File".to_string(),
                    account_id: None,
                    account_handle: Some("cookies.txt".to_string()),
                });
            }
        }

        // Sort valid_profiles: decrypted active sessions first, then v20 session-detected, then v20 count, then unlocked
        valid_profiles.sort_by(|a, b| {
            let sa = profile_sessions_map.get(&a.profile_id);
            let sb = profile_sessions_map.get(&b.profile_id);
            let key = |s: Option<&SiteSession>| -> (bool, bool, bool, usize, bool) {
                match s {
                    Some(x) => (
                        x.has_session,
                        x.cookie_count > 0,
                        x.v20_session_detected,
                        x.v20_cookie_count,
                        !x.db_locked_by_browser,
                    ),
                    None => (false, false, false, 0, false),
                }
            };
            key(sb).cmp(&key(sa))
        });

        let selected_id = settings.selected_profiles.get(site_id).cloned();
        let resolved_selected_id = if let Some(id) = selected_id {
            if valid_profiles.iter().any(|opt| opt.profile_id == id) {
                Some(id)
            } else {
                valid_profiles.first().map(|opt| opt.profile_id.clone())
            }
        } else {
            valid_profiles.first().map(|opt| opt.profile_id.clone())
        };

        let active_session = resolved_selected_id
            .as_ref()
            .and_then(|id| profile_sessions_map.get(id).cloned());

        let active_has_session = active_session.as_ref().map(|s| s.has_session).unwrap_or(false);

        matrix.push(SiteMatrixRow {
            site_id: site_id.to_string(),
            site_name: site_name.to_string(),
            site_domain: site_domain.to_string(),
            icon: icon.to_string(),
            selected_profile_id: resolved_selected_id,
            valid_profiles,
            active_session,
            app_bound_blocked: any_app_bound_blocked && !active_has_session,
            imported_cookie_path,
        });
    }

    matrix
}

#[tauri::command]
fn get_cookie_matrix(state: State<'_, AppState>) -> Vec<SiteMatrixRow> {
    let settings = state.settings_mgr.get();
    build_cookie_matrix(&settings)
}

#[tauri::command]
fn select_site_profile(
    state: State<'_, AppState>,
    site_id: String,
    profile_id: String,
) -> Result<(), String> {
    let mut current_settings = state.settings_mgr.get();
    current_settings.selected_profiles.insert(site_id, profile_id);
    state.settings_mgr.update(current_settings)
}

#[tauri::command]
fn add_custom_browser_path(state: State<'_, AppState>, path: String) -> Result<AppSettings, String> {
    let mut current_settings = state.settings_mgr.get();
    if !current_settings.custom_browser_paths.contains(&path) {
        current_settings.custom_browser_paths.push(path);
        state.settings_mgr.update(current_settings.clone())?;
    }
    Ok(current_settings)
}

#[tauri::command]
fn remove_custom_browser_path(state: State<'_, AppState>, path: String) -> Result<AppSettings, String> {
    let mut current_settings = state.settings_mgr.get();
    current_settings.custom_browser_paths.retain(|p| p != &path);
    state.settings_mgr.update(current_settings.clone())?;
    Ok(current_settings)
}

#[tauri::command]
fn import_site_cookies_txt(
    app: AppHandle,
    state: State<'_, AppState>,
    site_id: String,
) -> Result<AppSettings, String> {
    touch_activity(&app);

    let selected_file: Option<PathBuf> = {
        #[cfg(target_os = "windows")]
        {
            rfd::FileDialog::new()
                .set_title("Select Netscape cookies.txt")
                .add_filter("Cookies Text", &["txt"])
                .pick_file()
        }
        #[cfg(target_os = "macos")]
        {
            let script = r#"POSIX path of (choose file with prompt "Select Netscape cookies.txt" of type {"txt", "public.plain-text"})"#;
            let output = std::process::Command::new("osascript")
                .arg("-e")
                .arg(script)
                .output()
                .map_err(|e| format!("Failed to open file dialog: {}", e))?;
            if output.status.success() {
                let p = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if p.is_empty() { None } else { Some(PathBuf::from(p)) }
            } else {
                None
            }
        }
        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            None
        }
    };

    let Some(src_path) = selected_file else {
        return Ok(state.settings_mgr.get());
    };

    let saved_path = CookieEngine::validate_and_save_netscape_file(&src_path, &site_id)?;
    let mut current_settings = state.settings_mgr.get();
    current_settings
        .imported_cookie_files
        .insert(site_id.clone(), saved_path.to_string_lossy().to_string());
    current_settings
        .selected_profiles
        .insert(site_id.clone(), format!("imported_{}", site_id));
    state.settings_mgr.update(current_settings.clone())?;
    Ok(current_settings)
}

#[tauri::command]
fn clear_site_cookies_txt(
    app: AppHandle,
    state: State<'_, AppState>,
    site_id: String,
) -> Result<AppSettings, String> {
    touch_activity(&app);
    let mut current_settings = state.settings_mgr.get();
    if let Some(old_path) = current_settings.imported_cookie_files.remove(&site_id) {
        let _ = std::fs::remove_file(old_path);
    }
    if current_settings.selected_profiles.get(&site_id).map(|s| s.as_str()) == Some(&format!("imported_{}", site_id)) {
        current_settings.selected_profiles.remove(&site_id);
    }
    state.settings_mgr.update(current_settings.clone())?;
    Ok(current_settings)
}

#[tauri::command]
async fn fetch_media_preview(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<MediaPreviewInfo, String> {
    touch_activity(&app);
    let settings = state.settings_mgr.get();
    let site_id = Downloader::detect_site_from_url(&url);
    let all_profiles = BrowserDetector::detect_all_profiles(&settings.custom_browser_paths);

    let cookie_file_path = CookieEngine::resolve_cookie_file_for_site(&settings, &all_profiles, site_id);

    let result = Downloader::fetch_media_preview(&url, cookie_file_path.as_deref()).await;

    if let Some(ref c_file) = cookie_file_path {
        let _ = tokio::fs::remove_file(c_file).await;
    }

    result
}

#[tauri::command]
async fn start_download(
    app: AppHandle,
    state: State<'_, AppState>,
    options: DownloadOptions,
) -> Result<String, String> {
    touch_activity(&app);
    let settings = state.settings_mgr.get();
    let all_profiles = BrowserDetector::detect_all_profiles(&settings.custom_browser_paths);

    Downloader::start_download(
        app,
        Arc::clone(&state.downloader_state),
        Arc::clone(&state.settings_mgr),
        options,
        all_profiles,
    ).await
}

#[tauri::command]
async fn cancel_download(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<(), String> {
    Downloader::cancel_download(Arc::clone(&state.downloader_state), &app, &id).await
}

#[tauri::command]
async fn get_download_items(state: State<'_, AppState>) -> Result<Vec<DownloadItem>, String> {
    let items = state.downloader_state.items.lock().await;
    let mut list: Vec<DownloadItem> = items.values().cloned().collect();
    // Sort descending by created_at
    list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(list)
}

#[tauri::command]
async fn clear_completed_downloads(state: State<'_, AppState>) -> Result<(), String> {
    {
        let mut items = state.downloader_state.items.lock().await;
        items.retain(|_, item| item.status != "completed");
    }
    state.downloader_state.persist_history().await;
    Ok(())
}

#[tauri::command]
async fn delete_download_item(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<(), String> {
    let is_active = {
        let items = state.downloader_state.items.lock().await;
        items
            .get(&id)
            .map(|i| i.status == "downloading" || i.status == "queued")
            .unwrap_or(false)
    };
    if is_active {
        let _ = Downloader::cancel_download(Arc::clone(&state.downloader_state), &app, &id).await;
    }
    {
        let mut items = state.downloader_state.items.lock().await;
        items.remove(&id);
    }
    state.downloader_state.persist_history().await;
    Ok(())
}

#[tauri::command]
fn choose_folder() -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        let script = r#"POSIX path of (choose folder with prompt "Select Media Destination")"#;
        let output = std::process::Command::new("osascript")
            .arg("-e")
            .arg(script)
            .output()
            .map_err(|e| format!("Failed to open directory dialog: {}", e))?;

        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path.is_empty() {
                // Strip trailing slash if present
                let clean = path.trim_end_matches('/').to_string();
                return Ok(Some(clean));
            }
        }
        Ok(None)
    }
    #[cfg(target_os = "windows")]
    {
        Ok(rfd::FileDialog::new()
            .set_title("Select Media Destination")
            .pick_folder()
            .map(|p| p.to_string_lossy().to_string()))
    }
    #[cfg(target_os = "linux")]
    {
        let output = std::process::Command::new("zenity")
            .args(["--file-selection", "--directory"])
            .output();

        if let Ok(out) = output {
            if out.status.success() {
                let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !path.is_empty() {
                    return Ok(Some(path));
                }
            }
        }
        Ok(None)
    }
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    let _ = std::fs::create_dir_all(&p);

    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to open folder: {}", e))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to open folder: {}", e))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to open folder: {}", e))?;
        Ok(())
    }
}

#[tauri::command]
fn open_temp_folder() -> Result<(), String> {
    let temp_dir = app_paths::cache_temp_dir();
    open_folder(temp_dir.to_string_lossy().to_string())
}

#[tauri::command]
fn show_in_finder(path: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to reveal file in Finder: {}", e))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let win_path = path.replace('/', "\\");
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{}", win_path))
            .spawn()
            .map_err(|e| format!("Failed to reveal file: {}", e))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let parent = std::path::Path::new(&path).parent().unwrap_or(std::path::Path::new("/"));
        let _ = std::process::Command::new("xdg-open")
            .arg(parent)
            .spawn()
            .map_err(|e| format!("Failed to reveal file: {}", e))?;
        Ok(())
    }
}

#[tauri::command]
fn open_file(app: AppHandle, path: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let _ = app;
        let _ = std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to open file: {}", e))?;
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        use tauri_plugin_opener::OpenerExt;
        let win_path = path.replace('/', "\\");
        if app.opener().open_path(&win_path, None::<&str>).is_ok() {
            return Ok(());
        }
        let mut cmd = std::process::Command::new("cmd");
        Downloader::apply_no_window_std(&mut cmd);
        let _ = cmd
            .args(["/C", "start", "", &win_path])
            .spawn()
            .map_err(|e| format!("Failed to open file: {}", e))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        let _ = std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Failed to open file: {}", e))?;
        Ok(())
    }
}

#[tauri::command]
fn open_privacy_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
            .spawn()
            .map_err(|e| format!("Failed to open Privacy Settings: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
fn read_clipboard(app: AppHandle) -> Option<String> {
    touch_activity(&app);
    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("pbpaste").output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        use windows_sys::Win32::System::DataExchange::{
            CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        };
        use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
        const CF_UNICODETEXT: u32 = 13;

        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 {
                return None;
            }
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let handle = GetClipboardData(CF_UNICODETEXT);
            let mut result: Option<String> = None;
            if !handle.is_null() {
                let ptr = GlobalLock(handle) as *const u16;
                if !ptr.is_null() {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    let text = String::from_utf16_lossy(slice).trim().to_string();
                    if !text.is_empty() {
                        result = Some(text);
                    }
                    GlobalUnlock(handle);
                }
            }
            CloseClipboard();
            if result.is_some() {
                return result;
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(out) = std::process::Command::new("xclip").args(["-selection", "clipboard", "-o"]).output() {
            if out.status.success() {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
    }
    None
}

#[tauri::command]
fn show_main_window(app: AppHandle) -> Result<(), String> {
    touch_activity(&app);
    #[cfg(target_os = "macos")]
    {
        let _ = app.set_activation_policy(tauri::ActivationPolicy::Regular);
    }
    if let Some(main_win) = ensure_main_window(&app) {
        let _ = main_win.show();
        let _ = main_win.unminimize();
        let _ = main_win.set_focus();
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(panel) = app.get_webview_panel("tray") {
            panel.hide();
        }
    }
    if let Some(tray_win) = app.get_webview_window("tray") {
        let _ = tray_win.hide();
    }
    Ok(())
}

#[tauri::command]
fn quit_app(app: AppHandle, state: State<'_, AppState>) {
    state.is_quitting.store(true, Ordering::SeqCst);
    app.exit(0);
}

#[tauri::command]
fn hide_tray_popover(app: AppHandle) -> Result<(), String> {
    touch_activity(&app);
    #[cfg(target_os = "macos")]
    {
        if let Ok(panel) = app.get_webview_panel("tray") {
            panel.hide();
            return Ok(());
        }
    }
    if let Some(tray_win) = app.get_webview_window("tray") {
        let _ = tray_win.hide();
    }
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let settings_mgr = Arc::new(SettingsManager::new());
    let downloader_state = Arc::new(DownloaderState::new());
    let last_activity_epoch_secs = Arc::new(AtomicU64::new(now_epoch_secs()));
    let is_quitting = Arc::new(AtomicBool::new(false));

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_notification::init());

    #[cfg(target_os = "macos")]
    let builder = builder.plugin(tauri_nspanel::init());

    let app = builder
        .manage(AppState {
            settings_mgr: Arc::clone(&settings_mgr),
            downloader_state: Arc::clone(&downloader_state),
            last_activity_epoch_secs: Arc::clone(&last_activity_epoch_secs),
            is_quitting: Arc::clone(&is_quitting),
        })
        .setup(|app| {
            #[cfg(target_os = "macos")]
            if let Some(tray_win) = app.get_webview_window("tray") {
                configure_tray_panel(app.handle(), &tray_win);
            }

            // On Windows, size main window proportionally to monitor work area (semi-square 3:2) and auto-bootstrap engines
            #[cfg(target_os = "windows")]
            {
                if let Some(main_win) = app.get_webview_window("main") {
                    configure_windows_main_window(&main_win);
                }
                let settings = app.state::<AppState>().settings_mgr.get();
                if settings.toolchain_mode == "managed" && EngineManager::needs_bootstrap() {
                    let boot_app = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = EngineManager::install_or_repair_engines(&boot_app, false).await;
                    });
                }
            }

            // Spawn lightweight idle WebView janitor (checks every 15s; 0ms work when active or timeout == 0)
            let janitor_app = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(std::time::Duration::from_secs(15));
                loop {
                    interval.tick().await;

                    let state = janitor_app.state::<AppState>();
                    if state.is_quitting.load(Ordering::SeqCst) {
                        break;
                    }

                    let timeout_mins = state.settings_mgr.get().webview_idle_timeout_minutes;
                    if timeout_mins == 0 {
                        continue;
                    }

                    let has_active_downloads = state
                        .downloader_state
                        .active_downloads
                        .load(Ordering::SeqCst)
                        > 0
                        || {
                            let items = state.downloader_state.items.lock().await;
                            items
                                .values()
                                .any(|i| i.status == "downloading" || i.status == "queued")
                        };

                    let main_visible = janitor_app
                        .get_webview_window("main")
                        .and_then(|w| w.is_visible().ok())
                        .unwrap_or(false);

                    #[cfg(target_os = "macos")]
                    let tray_visible = janitor_app
                        .get_webview_panel("tray")
                        .map(|p| p.is_visible())
                        .unwrap_or_else(|_| {
                            janitor_app
                                .get_webview_window("tray")
                                .and_then(|w| w.is_visible().ok())
                                .unwrap_or(false)
                        });

                    #[cfg(not(target_os = "macos"))]
                    let tray_visible = janitor_app
                        .get_webview_window("tray")
                        .and_then(|w| w.is_visible().ok())
                        .unwrap_or(false);

                    if has_active_downloads || main_visible || tray_visible {
                        state
                            .last_activity_epoch_secs
                            .store(now_epoch_secs(), Ordering::SeqCst);
                        continue;
                    }

                    let has_any_webview = janitor_app.get_webview_window("main").is_some()
                        || janitor_app.get_webview_window("tray").is_some();

                    if !has_any_webview {
                        continue;
                    }

                    let elapsed = now_epoch_secs()
                        .saturating_sub(state.last_activity_epoch_secs.load(Ordering::SeqCst));
                    if elapsed >= (timeout_mins as u64) * 60 {
                        let app_main = janitor_app.clone();
                        let _ = janitor_app.run_on_main_thread(move || {
                            unload_idle_webviews_on_main(&app_main);
                        });
                    }
                }
            });

            // Build the tray icon (adapt stroke for Windows dark/light taskbar while keeping tray.png untouched)
            let tray_icon_image = {
                let base_img = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))
                    .unwrap_or_else(|_| app.default_window_icon().unwrap().clone());
                #[cfg(target_os = "windows")]
                {
                    let light_taskbar = is_windows_taskbar_light();
                    if !light_taskbar {
                        let mut rgba = base_img.rgba().to_vec();
                        for px in rgba.chunks_exact_mut(4) {
                            if px[3] > 0 {
                                px[0] = 255;
                                px[1] = 255;
                                px[2] = 255;
                            }
                        }
                        tauri::image::Image::new_owned(rgba, base_img.width(), base_img.height())
                    } else {
                        base_img
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    base_img
                }
            };

            let tray_builder = tauri::tray::TrayIconBuilder::with_id("omnibolic-tray")
                .icon(tray_icon_image)
                .icon_as_template(cfg!(target_os = "macos"))
                .tooltip("Omnibolic");

            #[cfg(target_os = "windows")]
            let tray_builder = {
                use tauri::menu::{MenuBuilder, MenuItemBuilder};
                let open_item = MenuItemBuilder::with_id("tray_open", "Open Omnibolic").build(app)?;
                let quit_item = MenuItemBuilder::with_id("tray_quit", "Quit Omnibolic").build(app)?;
                let tray_menu = MenuBuilder::new(app)
                    .item(&open_item)
                    .separator()
                    .item(&quit_item)
                    .build()?;
                tray_builder
                    .menu(&tray_menu)
                    .show_menu_on_left_click(false)
                    .on_menu_event(|app, event| {
                        match event.id().as_ref() {
                            "tray_open" => {
                                let _ = show_main_window(app.clone());
                            }
                            "tray_quit" => {
                                if let Some(state) = app.try_state::<AppState>() {
                                    state.is_quitting.store(true, Ordering::SeqCst);
                                }
                                app.exit(0);
                            }
                            _ => {}
                        }
                    })
            };

            let tray = tray_builder
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::Click { rect, button, button_state, .. } = event {
                        if button == tauri::tray::MouseButton::Left && button_state == tauri::tray::MouseButtonState::Up {
                            let app = tray.app_handle();
                            touch_activity(&app);

                            #[cfg(target_os = "macos")]
                            let is_vis = if let Ok(panel) = app.get_webview_panel("tray") {
                                panel.is_visible()
                            } else if let Some(tray_win) = app.get_webview_window("tray") {
                                tray_win.is_visible().unwrap_or(false)
                            } else {
                                false
                            };

                            #[cfg(not(target_os = "macos"))]
                            let is_vis = if let Some(tray_win) = app.get_webview_window("tray") {
                                tray_win.is_visible().unwrap_or(false)
                            } else {
                                false
                            };

                            if is_vis {
                                #[cfg(target_os = "macos")]
                                if let Ok(panel) = app.get_webview_panel("tray") {
                                    panel.hide();
                                } else if let Some(tray_win) = app.get_webview_window("tray") {
                                    let _ = tray_win.hide();
                                }

                                #[cfg(not(target_os = "macos"))]
                                if let Some(tray_win) = app.get_webview_window("tray") {
                                    let _ = tray_win.hide();
                                }
                            } else if let Some(tray_win) = ensure_tray_window(&app) {
                                let (rx, ry) = match rect.position {
                                    tauri::Position::Physical(p) => (p.x as f64, p.y as f64),
                                    tauri::Position::Logical(l) => (l.x, l.y),
                                };
                                let (rw, rh) = match rect.size {
                                    tauri::Size::Physical(s) => (s.width as f64, s.height as f64),
                                    tauri::Size::Logical(l) => (l.width, l.height),
                                };
                                let scale = tray_win.scale_factor().unwrap_or(2.0);
                                let is_physical = matches!(rect.position, tauri::Position::Physical(_));
                                let rx_log = if is_physical { rx / scale } else { rx };
                                let ry_log = if is_physical { ry / scale } else { ry };
                                let rw_log = if is_physical { rw / scale } else { rw };
                                let rh_log = if is_physical { rh / scale } else { rh };

                                #[cfg(target_os = "macos")]
                                let (target_x, target_y) = {
                                    let popover_w = 340.0;
                                    let tx = rx_log + (rw_log / 2.0) - (popover_w / 2.0);
                                    let ty = ry_log + rh_log + 4.0;
                                    (tx, ty)
                                };

                                #[cfg(not(target_os = "macos"))]
                                let (target_x, target_y) = {
                                    let popover_w = 356.0;
                                    let popover_h = 400.0;
                                    let _ = tray_win.set_size(tauri::LogicalSize::new(popover_w, popover_h));

                                    let (mon_x, mon_y, mon_w, mon_h) = tray_win
                                        .current_monitor()
                                        .ok()
                                        .flatten()
                                        .or_else(|| tray_win.primary_monitor().ok().flatten())
                                        .map(|m| {
                                            let m_scale = m.scale_factor();
                                            let pos = m.position().to_logical::<f64>(m_scale);
                                            let size = m.size().to_logical::<f64>(m_scale);
                                            (pos.x, pos.y, size.width, size.height)
                                        })
                                        .unwrap_or((0.0, 0.0, 1920.0, 1080.0));

                                    let raw_x = rx_log + (rw_log / 2.0) - (popover_w / 2.0);
                                    let clamped_x = raw_x.clamp(
                                        mon_x + 8.0,
                                        (mon_x + mon_w - popover_w - 8.0).max(mon_x + 8.0),
                                    );
                                    let anchor_top = ry_log < mon_y + (mon_h / 2.0);
                                    TRAY_ANCHOR_TOP.store(anchor_top, Ordering::SeqCst);
                                    let ty = if anchor_top {
                                        (ry_log + rh_log + 4.0).min((mon_y + mon_h - popover_h - 8.0).max(mon_y + 4.0))
                                    } else {
                                        (ry_log - popover_h - 4.0).max(mon_y + 8.0)
                                    };
                                    let anchor_str = if anchor_top { "top" } else { "bottom" };
                                    let js = format!(
                                        "window.__OMNIBOLIC_TRAY_ANCHOR__='{0}';window.dispatchEvent(new CustomEvent('omnibolic:tray-anchor',{{detail:'{0}'}}));",
                                        anchor_str
                                    );
                                    let _ = tray_win.eval(&js);
                                    (clamped_x, ty)
                                };

                                let _ = tray_win.set_position(tauri::Position::Logical(tauri::LogicalPosition::new(target_x, target_y)));

                                #[cfg(target_os = "macos")]
                                {
                                    if let Ok(panel) = app.get_webview_panel("tray") {
                                        let ns_panel = panel.as_panel();
                                        ns_panel.makeKeyAndOrderFront(None);
                                    } else {
                                        let _ = tray_win.show();
                                        let _ = tray_win.set_focus();
                                    }
                                }

                                #[cfg(not(target_os = "macos"))]
                                {
                                    let _ = tray_win.show();
                                    let _ = tray_win.set_focus();
                                }
                            }
                        }
                    }
                })
                .build(app)?;

            // Retain tray icon instance in app state so it is never dropped by the runtime
            app.manage(tray);

            Ok(())
        })
        .on_window_event(|window, event| {
            match event {
                tauri::WindowEvent::Focused(true) => {
                    touch_activity(&window.app_handle());
                }
                tauri::WindowEvent::Focused(false) => {
                    touch_activity(&window.app_handle());
                    if window.label() == "tray" {
                        #[cfg(target_os = "macos")]
                        if let Ok(panel) = window.app_handle().get_webview_panel("tray") {
                            panel.hide();
                        } else {
                            let _ = window.hide();
                        }

                        #[cfg(not(target_os = "macos"))]
                        let _ = window.hide();
                    }
                }
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    touch_activity(&window.app_handle());
                    if window.label() == "main" {
                        let settings_mgr = window.state::<AppState>().settings_mgr.clone();
                        let close_to_tray = settings_mgr.get().close_to_tray;
                        if close_to_tray {
                            api.prevent_close();
                            let _ = window.hide();
                            #[cfg(target_os = "macos")]
                            {
                                let _ = window.app_handle().set_activation_policy(tauri::ActivationPolicy::Accessory);
                            }
                        }
                    } else if window.label() == "tray" {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
                #[cfg(target_os = "windows")]
                tauri::WindowEvent::Resized(new_size) => {
                    if window.label() == "main" {
                        let scale = window.scale_factor().unwrap_or(1.0);
                        let w_log = (new_size.width as f64) / scale;
                        let h_log = (new_size.height as f64) / scale;
                        if w_log > 400.0 && h_log > 300.0 {
                            let expected_h = (w_log / 1.5).round();
                            if (h_log - expected_h).abs() > 6.0 {
                                let _ = window.set_size(tauri::LogicalSize::new(w_log.round(), expected_h));
                            }
                        }
                    }
                }
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_system_status,
            install_or_repair_engines,
            get_engine_bootstrap_state,
            get_settings,
            update_settings,
            scan_browser_profiles,
            get_locked_browser_profiles,
            get_cookie_matrix,
            select_site_profile,
            import_site_cookies_txt,
            clear_site_cookies_txt,
            add_custom_browser_path,
            remove_custom_browser_path,
            fetch_media_preview,
            start_download,
            cancel_download,
            get_download_items,
            clear_completed_downloads,
            delete_download_item,
            choose_folder,
            open_folder,
            open_temp_folder,
            show_in_finder,
            open_file,
            open_privacy_settings,
            read_clipboard,
            show_main_window,
            quit_app,
            hide_tray_popover,
            get_tray_anchor
        ])
        .build(tauri::generate_context!())
        .expect("error while building Omnibolic application");

    app.run(|app_handle, event| {
        match event {
            tauri::RunEvent::ExitRequested { api, code, .. } => {
                if code.is_none() {
                    if let Some(state) = app_handle.try_state::<AppState>() {
                        if !state.is_quitting.load(Ordering::SeqCst) {
                            api.prevent_exit();
                        }
                    }
                }
            }
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { has_visible_windows, .. } => {
                if !has_visible_windows {
                    let _ = show_main_window(app_handle.clone());
                }
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_resolution() {
        let status = Downloader::check_system_engines();
        assert!(status.ytdlp_installed, "yt-dlp should be resolved");
        assert!(status.ffmpeg_installed, "ffmpeg should be resolved");
    }



    #[test]
    fn test_cookie_matrix_json() {
        let settings = AppSettings::default();
        let matrix = build_cookie_matrix(&settings);
        println!("COOKIE MATRIX: {:#?}", matrix);
        assert!(!matrix.is_empty(), "Cookie matrix should not be empty");
    }
}
