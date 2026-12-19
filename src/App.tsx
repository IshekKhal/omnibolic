import React, { useState, useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import {
  AppSettings,
  DownloadItem,
  DownloadOptions,
  DownloadProgressPayload,
  EngineBootstrapProgress,
  SiteMatrixRow,
  SystemEngineStatus,
} from "./types";
import { Sidebar, NavView } from "./components/Sidebar";
import { HomeView } from "./components/HomeView";
import { DownloadsListView } from "./components/DownloadsListView";
import { CookieMatrixView } from "./components/CookieMatrixView";
import { SettingsView } from "./components/SettingsView";
import { AddDownloadModal } from "./components/AddDownloadModal";
import { TrayPopoverView } from "./components/TrayPopoverView";
import "./App.css";

export const App: React.FC = () => {
  const isTray = typeof window !== "undefined" && window.location.search.includes("view=tray");

  if (isTray) {
    return <TrayPopoverView />;
  }

  const isWindows = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");

  // Windows proportional scaling inside the semi-square window (macOS remains untouched at 16px)
  useEffect(() => {
    if (!isWindows || isTray) return;
    const root = document.documentElement;
    root.classList.add("os-windows");

    const updateScale = () => {
      const targetPx = Math.min(23, Math.max(17.5, (window.innerWidth / 960) * 16));
      root.style.fontSize = `${targetPx.toFixed(2)}px`;
    };
    updateScale();
    window.addEventListener("resize", updateScale);
    return () => {
      window.removeEventListener("resize", updateScale);
    };
  }, [isWindows, isTray]);

  const [currentView, setCurrentView] = useState<NavView>("home");
  const [items, setItems] = useState<DownloadItem[]>([]);
  const [matrix, setMatrix] = useState<SiteMatrixRow[]>([]);
  const [settings, setSettings] = useState<AppSettings>({
    output_directory: "~/Downloads/Omnibolic",
    default_file_type: "mp4",
    default_video_resolution: "1080p",
    default_video_codec: "h264",
    default_audio_codec: "aac",
    download_thumbnails: false,
    embed_thumbnail: false,
    embed_metadata: true,
    embed_chapters: true,
    sponsor_block: false,
    download_subtitles: false,
    subtitle_language: "en",
    embed_subtitles: true,
    subtitle_format: "srt",
    max_concurrent_downloads: 3,
    show_menu_bar_icon: true,
    close_to_tray: true,
    launch_at_login: false,
    send_notifications: true,
    selected_profiles: {},
    custom_browser_paths: [],
    selected_preset: "max_compatibility",
    custom_additional_arguments: "",
    custom_presets: [],
    speed_limit: "",
    socket_timeout: 30,
    max_retries: 10,
    webview_idle_timeout_minutes: 5,
    toolchain_mode: "managed",
    imported_cookie_files: {},
    theme: "dark",
  });
  const [engineStatus, setEngineStatus] = useState<SystemEngineStatus | null>(null);
  const [bootstrapProgress, setBootstrapProgress] = useState<EngineBootstrapProgress | null>(null);
  const [isBootstrapping, setIsBootstrapping] = useState(false);
  const [isScanning, setIsScanning] = useState(false);

  // Add Download Modal state
  const [isAddModalOpen, setIsAddModalOpen] = useState(false);
  const [initialModalUrl, setInitialModalUrl] = useState("");

  // Theme application effect
  useEffect(() => {
    const applyTheme = (themeName: string) => {
      const root = document.documentElement;
      let effectiveTheme = themeName;
      if (themeName === "system") {
        effectiveTheme = window.matchMedia("(prefers-color-scheme: dark)").matches
          ? "dark"
          : "light";
      }

      if (effectiveTheme === "light") {
        root.classList.remove("dark");
        root.classList.add("light");
        root.setAttribute("data-theme", "light");
      } else {
        root.classList.remove("light");
        root.classList.add("dark");
        root.setAttribute("data-theme", "dark");
      }
    };

    applyTheme(settings.theme || "dark");

    if (settings.theme === "system") {
      const media = window.matchMedia("(prefers-color-scheme: dark)");
      const listener = () => applyTheme("system");
      media.addEventListener("change", listener);
      return () => media.removeEventListener("change", listener);
    }
  }, [settings.theme]);

  // Initial load
  useEffect(() => {
    loadInitialData();

    // Listen for real-time download progress events from Rust
    let unlistenFn: (() => void) | undefined;
    listen<DownloadProgressPayload>("download:progress", (event) => {
      const payload = event.payload;
      setItems((prevItems) => {
        const index = prevItems.findIndex((item) => item.id === payload.id);
        if (index === -1) {
          fetchDownloadItems();
          return prevItems;
        }

        const existing = prevItems[index];
        const isTerminal =
          existing.status === "cancelled" ||
          existing.status === "completed" ||
          existing.status === "error";
        const nextStatus = payload.status as DownloadItem["status"];
        // Never allow stale in-flight progress events to resurrect a cancelled/finished download
        if (isTerminal && (nextStatus === "downloading" || nextStatus === "queued")) {
          return prevItems;
        }

        const updated = [...prevItems];
        updated[index] = {
          ...existing,
          platform: payload.platform || existing.platform,
          progress: payload.progress,
          speed: payload.speed,
          eta: payload.eta,
          total_size: payload.total_size,
          status: nextStatus,
          title: payload.title || existing.title,
          error_message: payload.error_message !== undefined ? payload.error_message : existing.error_message,
          output_path: payload.output_path || existing.output_path,
          is_gallery: payload.is_gallery !== undefined ? payload.is_gallery : existing.is_gallery,
          gallery_count: payload.gallery_count !== undefined ? payload.gallery_count : existing.gallery_count,
          batch_progress: payload.batch_progress !== undefined ? (payload.batch_progress || undefined) : existing.batch_progress,
        };
        return updated;
      });
    }).then((fn) => {
      unlistenFn = fn;
    });

    // Listen for real-time engine bootstrap progress
    let unlistenBootstrapFn: (() => void) | undefined;
    listen<EngineBootstrapProgress>("engine:bootstrap", (event) => {
      const payload = event.payload;
      setBootstrapProgress(payload);
      if (payload.stage === "complete" || payload.stage === "error") {
        setIsBootstrapping(false);
        invoke<SystemEngineStatus>("get_system_status")
          .then((s) => setEngineStatus(s))
          .catch(() => {});
      } else {
        setIsBootstrapping(true);
      }
    }).then((fn) => {
      unlistenBootstrapFn = fn;
    });

    // Keyboard shortcuts (Cmd+, for settings, Cmd+N for new download)
    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === ",") {
        e.preventDefault();
        setCurrentView("settings");
      }
      if ((e.metaKey || e.ctrlKey) && (e.key === "n" || e.key === "N")) {
        e.preventDefault();
        setIsAddModalOpen(true);
      }
    };
    window.addEventListener("keydown", handleKeyDown);

    return () => {
      if (unlistenFn) unlistenFn();
      if (unlistenBootstrapFn) unlistenBootstrapFn();
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, []);

  const loadInitialData = async () => {
    try {
      const [sysStatus, appSettings, downloadList, bootstrapping] = await Promise.all([
        invoke<SystemEngineStatus>("get_system_status"),
        invoke<AppSettings>("get_settings"),
        invoke<DownloadItem[]>("get_download_items"),
        invoke<boolean>("get_engine_bootstrap_state").catch(() => false),
      ]);
      setEngineStatus(sysStatus);
      setSettings(appSettings);
      setItems(downloadList);
      setIsBootstrapping(bootstrapping);
    } catch (err) {
      console.error("Failed to load initial data:", err);
    }

    refreshMatrix();
  };

  const fetchDownloadItems = async () => {
    try {
      const list = await invoke<DownloadItem[]>("get_download_items");
      setItems(list);
    } catch (err) {
      console.error("Failed to fetch download items:", err);
    }
  };

  const refreshMatrix = async () => {
    setIsScanning(true);
    try {
      const rows = await invoke<SiteMatrixRow[]>("get_cookie_matrix");
      setMatrix(rows);
    } catch (err) {
      console.error("Failed to scan cookie matrix:", err);
    } finally {
      setIsScanning(false);
    }
  };

  const handleStartDownload = async (options: DownloadOptions) => {
    await invoke<string>("start_download", { options });
    await fetchDownloadItems();
    setCurrentView("downloading");
  };

  const handleCancelDownload = async (id: string) => {
    setItems((prev) =>
      prev.map((item) =>
        item.id === id && (item.status === "downloading" || item.status === "queued")
          ? { ...item, status: "cancelled", speed: "0B/s", eta: "-", error_message: "Download cancelled by user" }
          : item
      )
    );
    try {
      await invoke("cancel_download", { id });
    } catch (err) {
      console.warn("Cancel download notice:", err);
    }
    await fetchDownloadItems();
  };

  const handleClearCompleted = async () => {
    await invoke("clear_completed_downloads");
    await fetchDownloadItems();
  };

  const handleDeleteItem = async (id: string) => {
    await invoke("delete_download_item", { id });
    await fetchDownloadItems();
  };

  const handleOpenFile = async (path: string) => {
    await invoke("open_file", { path });
  };

  const handleShowInFinder = async (path: string) => {
    await invoke("show_in_finder", { path });
  };

  const handleOpenFolder = async (path: string) => {
    await invoke("open_folder", { path });
  };

  const handleSelectProfile = async (siteId: string, profileId: string) => {
    await invoke("select_site_profile", { siteId, profileId });
    setSettings((prev) => ({
      ...prev,
      selected_profiles: {
        ...prev.selected_profiles,
        [siteId]: profileId,
      },
    }));
    await refreshMatrix();
  };

  const handleUpdateSettings = async (newSettings: AppSettings) => {
    await invoke("update_settings", { settings: newSettings });
    setSettings(newSettings);
    if (newSettings.toolchain_mode !== settings.toolchain_mode) {
      const sysStatus = await invoke<SystemEngineStatus>("get_system_status");
      setEngineStatus(sysStatus);
    }
  };

  const handleInstallOrRepairEngines = async (checkUpdates: boolean) => {
    setIsBootstrapping(true);
    try {
      const sysStatus = await invoke<SystemEngineStatus>("install_or_repair_engines", {
        checkUpdates,
      });
      setEngineStatus(sysStatus);
    } finally {
      setIsBootstrapping(false);
    }
  };

  const handleImportCookiesTxt = async (siteId: string) => {
    const updated = await invoke<AppSettings>("import_site_cookies_txt", { siteId });
    setSettings(updated);
    await refreshMatrix();
  };

  const handleClearCookiesTxt = async (siteId: string) => {
    const updated = await invoke<AppSettings>("clear_site_cookies_txt", { siteId });
    setSettings(updated);
    await refreshMatrix();
  };

  const handleAddCustomPath = async (path: string) => {
    const updated = await invoke<AppSettings>("add_custom_browser_path", { path });
    setSettings(updated);
    await refreshMatrix();
  };

  const handleRemoveCustomPath = async (path: string) => {
    const updated = await invoke<AppSettings>("remove_custom_browser_path", { path });
    setSettings(updated);
    await refreshMatrix();
  };

  const openAddModal = (url?: string) => {
    setInitialModalUrl(url || "");
    setIsAddModalOpen(true);
  };

  const downloadingCount = items.filter((item) => item.status === "downloading").length;
  const queuedCount = items.filter((item) => item.status === "queued").length;
  const completedCount = items.filter((item) => item.status === "completed").length;
  const failedCount = items.filter(
    (item) => item.status === "error" || item.status === "cancelled"
  ).length;
  const activeSessionsCount = matrix.filter((row) => row.active_session?.has_session).length;
  const recentCompleted = items.filter((item) => item.status === "completed");

  return (
    <div className="h-screen w-screen flex bg-zinc-950 text-zinc-100 overflow-hidden font-sans select-none">
      <Sidebar
        currentView={currentView}
        setCurrentView={setCurrentView}
        downloadingCount={downloadingCount}
        queuedCount={queuedCount}
        completedCount={completedCount}
        failedCount={failedCount}
        activeSessionsCount={activeSessionsCount}
        engineStatus={engineStatus}
        outputDirectory={settings.output_directory}
        onOpenFolder={handleOpenFolder}
      />

      <main className="flex-1 flex flex-col h-full min-h-0 min-w-0 overflow-hidden">
        {currentView === "home" && (
          <HomeView
            onOpenAddModal={openAddModal}
            recentItems={recentCompleted}
            engineStatus={engineStatus}
            bootstrapProgress={bootstrapProgress}
            isBootstrapping={isBootstrapping}
            onOpenFile={handleOpenFile}
            onShowInFinder={handleShowInFinder}
            outputDirectory={settings.output_directory}
            onOpenFolder={handleOpenFolder}
          />
        )}

        {(currentView === "downloading" ||
          currentView === "queued" ||
          currentView === "completed" ||
          currentView === "failed") && (
          <DownloadsListView
            currentView={currentView}
            items={items}
            onOpenAddModal={openAddModal}
            onCancelDownload={handleCancelDownload}
            onClearCompleted={handleClearCompleted}
            onDeleteItem={handleDeleteItem}
            onOpenFile={handleOpenFile}
            onShowInFinder={handleShowInFinder}
            outputDirectory={settings.output_directory}
            onOpenFolder={handleOpenFolder}
          />
        )}

        {currentView === "matrix" && (
          <CookieMatrixView
            matrix={matrix}
            onSelectProfile={handleSelectProfile}
            onImportCookiesTxt={handleImportCookiesTxt}
            onClearCookiesTxt={handleClearCookiesTxt}
            onRefresh={refreshMatrix}
            isScanning={isScanning}
          />
        )}

        {currentView === "settings" && (
          <SettingsView
            settings={settings}
            onUpdateSettings={handleUpdateSettings}
            engineStatus={engineStatus}
            bootstrapProgress={bootstrapProgress}
            isBootstrapping={isBootstrapping}
            onInstallOrRepairEngines={handleInstallOrRepairEngines}
            onOpenFolder={handleOpenFolder}
            onAddCustomPath={handleAddCustomPath}
            onRemoveCustomPath={handleRemoveCustomPath}
          />
        )}
      </main>

      {/* Add Download Sheet Modal */}
      <AddDownloadModal
        isOpen={isAddModalOpen}
        onClose={() => setIsAddModalOpen(false)}
        onStartDownload={handleStartDownload}
        settings={settings}
        initialUrl={initialModalUrl}
      />
    </div>
  );
};

export default App;
