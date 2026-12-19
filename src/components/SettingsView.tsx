import React, { useState } from "react";
import {
  HardDrive,
  FolderOpen,
  Plus,
  Trash2,
  CheckCircle,
  Bell,
  Sun,
  Moon,
  Laptop,
  RefreshCw,
  Wrench,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import {
  AppSettings,
  CustomPreset,
  EngineBootstrapProgress,
  SystemEngineStatus,
} from "../types";
import { ToggleSwitch } from "./ToggleSwitch";
import { PlatformIcon } from "./PlatformIcon";

interface SettingsViewProps {
  settings: AppSettings;
  onUpdateSettings: (newSettings: AppSettings) => Promise<void>;
  engineStatus: SystemEngineStatus | null;
  bootstrapProgress: EngineBootstrapProgress | null;
  isBootstrapping: boolean;
  onInstallOrRepairEngines: (checkUpdates: boolean) => Promise<void>;
  onOpenFolder: (path: string) => Promise<void>;
  onAddCustomPath: (path: string) => Promise<void>;
  onRemoveCustomPath: (path: string) => Promise<void>;
}

type SettingsTab = "general" | "download" | "subtitles" | "advanced" | "browser" | "subsystems";

export const SettingsView: React.FC<SettingsViewProps> = ({
  settings,
  onUpdateSettings,
  engineStatus,
  bootstrapProgress,
  isBootstrapping,
  onInstallOrRepairEngines,
  onOpenFolder,
  onAddCustomPath,
  onRemoveCustomPath,
}) => {
  const isWindows = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");
  const [activeTab, setActiveTab] = useState<SettingsTab>("general");
  const [customPathInput, setCustomPathInput] = useState("");
  const [subsystemError, setSubsystemError] = useState<string | null>(null);

  // New Custom Preset Form State
  const [showNewPresetModal, setShowNewPresetModal] = useState(false);
  const [presetName, setPresetName] = useState("");
  const [presetFileType, setPresetFileType] = useState("mp4");
  const [presetRes, setPresetRes] = useState("1080p");
  const [presetVCodec, setPresetVCodec] = useState("h264");
  const [presetACodec, setPresetACodec] = useState("aac");
  const [presetEmbedSubs, setPresetEmbedSubs] = useState(true);
  const [presetSponsorBlock, setPresetSponsorBlock] = useState(false);

  const handleChooseFolder = async () => {
    try {
      const chosen = await invoke<string | null>("choose_folder");
      if (chosen) {
        await onUpdateSettings({ ...settings, output_directory: chosen });
      }
    } catch (err) {
      console.error("Choose folder error:", err);
    }
  };

  const handleOpenTempFolder = async () => {
    try {
      await invoke("open_temp_folder");
    } catch (err) {
      console.error("Open temp folder error:", err);
    }
  };

  const handleEngineAction = async (checkUpdates: boolean) => {
    setSubsystemError(null);
    try {
      await onInstallOrRepairEngines(checkUpdates);
    } catch (err) {
      setSubsystemError(err instanceof Error ? err.message : String(err));
    }
  };

  const handlePresetChange = async (presetId: string) => {
    const updated = { ...settings, selected_preset: presetId };
    if (presetId === "max_compatibility") {
      updated.default_file_type = "mp4";
      updated.default_video_resolution = "1080p";
      updated.default_video_codec = "h264";
      updated.default_audio_codec = "aac";
    } else if (presetId === "highest_quality") {
      updated.default_file_type = "mp4";
      updated.default_video_resolution = "best";
      updated.default_video_codec = "any";
      updated.default_audio_codec = "any";
    } else if (presetId === "audio_mp3") {
      updated.default_file_type = "mp3";
      updated.default_audio_codec = "mp3";
    } else if (presetId === "audio_m4a") {
      updated.default_file_type = "m4a";
      updated.default_audio_codec = "aac";
    } else if (presetId === "audio_flac") {
      updated.default_file_type = "flac";
      updated.default_audio_codec = "flac";
    }
    await onUpdateSettings(updated);
  };

  const handleAddPath = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!customPathInput.trim()) return;
    await onAddCustomPath(customPathInput.trim());
    setCustomPathInput("");
  };

  const handleSaveCustomPreset = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!presetName.trim()) return;

    const newPreset: CustomPreset = {
      id: `custom_${Date.now()}`,
      name: presetName.trim(),
      file_type: presetFileType,
      video_resolution: presetRes,
      video_codec: presetVCodec,
      audio_codec: presetACodec,
      embed_subtitles: presetEmbedSubs,
      subtitle_lang: "en",
      subtitle_format: "srt",
      sponsor_block: presetSponsorBlock,
      embed_metadata: true,
      embed_thumbnail: true,
    };

    const updatedPresets = [...(settings.custom_presets || []), newPreset];
    await onUpdateSettings({ ...settings, custom_presets: updatedPresets });
    setPresetName("");
    setShowNewPresetModal(false);
  };

  const handleDeleteCustomPreset = async (id: string) => {
    const updatedPresets = (settings.custom_presets || []).filter((p) => p.id !== id);
    await onUpdateSettings({ ...settings, custom_presets: updatedPresets });
  };

  return (
    <div className="flex-1 flex flex-col h-full min-h-0 overflow-hidden bg-zinc-950/40 text-zinc-100">
      {/* Titlebar with tabs */}
      <div
        data-tauri-drag-region
        className={`flex shrink-0 border-b border-zinc-900 bg-zinc-950/30 ${
          isWindows
            ? "flex-col gap-2.5 px-7 py-3.5"
            : "flex-col gap-2.5 px-6 pt-3 pb-2.5"
        }`}
      >
        <h2 className="text-xs font-semibold text-zinc-200 tracking-wide uppercase">
          Settings & Preferences
        </h2>

        {/* Tab Switcher */}
        <div
          className="flex rounded-lg bg-zinc-900 p-0.5 border border-zinc-800 w-full justify-between gap-0.5 overflow-x-auto"
        >
          {[
            { id: "general", label: "General" },
            { id: "download", label: "Presets & Formats" },
            { id: "subtitles", label: "Metadata & Subtitles" },
            { id: "advanced", label: "Advanced & Network" },
            { id: "browser", label: "Browser Profiles" },
            { id: "subsystems", label: "Subsystems" },
          ].map((tab) => (
            <button
              key={tab.id}
              onClick={() => setActiveTab(tab.id as SettingsTab)}
              className={`rounded-md font-medium transition-all cursor-pointer shrink-0 px-2.5 py-1.5 text-[11px] text-center whitespace-nowrap ${
                activeTab === tab.id
                  ? "bg-zinc-800 text-zinc-100 font-semibold shadow-sm"
                  : "text-zinc-400 hover:text-zinc-200"
              }`}
            >
              {tab.label}
            </button>
          ))}
        </div>
      </div>

      {/* Settings Form Body */}
      <div
        className={`flex-1 min-h-0 overflow-y-auto mx-auto w-full space-y-6 ${
          isWindows ? "px-7 py-6 max-w-none" : "p-6 max-w-3xl"
        }`}
      >
        {/* TAB 1: GENERAL */}
        {activeTab === "general" && (
          <div className="space-y-6 animate-fade-in">
            {/* Output Directory */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 space-y-4">
              <div className="flex items-center gap-2">
                <HardDrive className="w-4 h-4 text-sky-400" />
                <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider">
                  Media Save Destination
                </h3>
              </div>

              <div className="space-y-2">
                <div className="flex items-center gap-3">
                  <input
                    type="text"
                    readOnly
                    value={settings.output_directory}
                    className="flex-1 min-w-0 bg-zinc-950 border border-zinc-800 rounded-xl px-3.5 py-2.5 text-xs font-mono text-zinc-300"
                  />
                  <div className="flex items-center gap-2 shrink-0">
                    <button
                      type="button"
                      onClick={handleChooseFolder}
                      className="px-4 py-2.5 rounded-xl bg-zinc-800 hover:bg-zinc-700 text-zinc-200 text-xs font-semibold flex items-center gap-1.5 transition-colors border border-zinc-700/50 cursor-pointer"
                    >
                      <FolderOpen className="w-3.5 h-3.5" />
                      <span>Browse...</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => onOpenFolder(settings.output_directory)}
                      className="px-3.5 py-2.5 rounded-xl bg-zinc-900 hover:bg-zinc-800 text-zinc-400 hover:text-zinc-200 text-xs font-medium transition-colors border border-zinc-800 cursor-pointer"
                    >
                      {isWindows ? "Open in Explorer" : "Open in Finder"}
                    </button>
                  </div>
                </div>
                <p className="text-[11px] text-zinc-500 max-w-xl leading-relaxed">
                  All finalized downloads are cleanly saved into this directory. Intermediate streaming chunks are isolated in temporary cache storage.
                </p>
              </div>
            </div>

            {/* Concurrent Downloads */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 flex items-center justify-between gap-6">
              <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                <h4 className="text-xs font-semibold text-zinc-200">Concurrent Downloads Limit</h4>
                <p className="text-[11px] text-zinc-500 leading-relaxed">
                  Maximum simultaneous download processes running concurrently (1 - 10).
                </p>
              </div>

              <div className="flex items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={() =>
                    onUpdateSettings({
                      ...settings,
                      max_concurrent_downloads: Math.max(1, settings.max_concurrent_downloads - 1),
                    })
                  }
                  className="w-8 h-8 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-200 font-bold flex items-center justify-center cursor-pointer"
                >
                  -
                </button>
                <span className="w-8 text-center text-xs font-mono font-semibold text-zinc-100">
                  {settings.max_concurrent_downloads}
                </span>
                <button
                  type="button"
                  onClick={() =>
                    onUpdateSettings({
                      ...settings,
                      max_concurrent_downloads: Math.min(10, settings.max_concurrent_downloads + 1),
                    })
                  }
                  className="w-8 h-8 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-200 font-bold flex items-center justify-center cursor-pointer"
                >
                  +
                </button>
              </div>
            </div>

            {/* Menu Bar & Background Execution */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 space-y-4">
              <div className="flex items-center gap-2">
                <Bell className="w-4 h-4 text-sky-400" />
                <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider">
                  Menu Bar & Background Lifecycle
                </h3>
              </div>

              <div className="space-y-3">
                <div className="flex items-center justify-between gap-6 py-1">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">Show Menu Bar Icon</h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      Displays the quick-download icon in the macOS menu bar / Windows tray.
                    </p>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={settings.show_menu_bar_icon}
                      onChange={(checked) =>
                        onUpdateSettings({ ...settings, show_menu_bar_icon: checked })
                      }
                    />
                  </div>
                </div>

                <div className="flex items-center justify-between gap-6 py-1 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">
                      Keep Running in Background on Window Close
                    </h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      {isWindows
                        ? "Closing the main window hides Omnibolic to the Windows system tray, keeping background downloads active."
                        : "Closing the main window with the red (X) button hides the app from the Dock, keeping background downloads active and accessible via the menu bar."}
                    </p>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={settings.close_to_tray}
                      onChange={(checked) =>
                        onUpdateSettings({ ...settings, close_to_tray: checked })
                      }
                    />
                  </div>
                </div>

                <div className="flex items-center justify-between gap-6 py-1 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">Send System Notifications</h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      {isWindows
                        ? "Display native Windows toast notifications when media downloads finish."
                        : "Display native macOS Notification Center alerts when media downloads finish."}
                    </p>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={settings.send_notifications}
                      onChange={(checked) =>
                        onUpdateSettings({ ...settings, send_notifications: checked })
                      }
                    />
                  </div>
                </div>

                <div className="flex items-center justify-between gap-6 py-1 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">Launch at Login</h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      {isWindows
                        ? "Automatically start Omnibolic in the system tray when signing into Windows."
                        : "Automatically start Omnibolic in the menu bar when logging into your Mac."}
                    </p>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={settings.launch_at_login}
                      onChange={(checked) =>
                        onUpdateSettings({ ...settings, launch_at_login: checked })
                      }
                    />
                  </div>
                </div>

                <div className="flex items-center justify-between gap-6 py-1 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">Idle WebView Memory Unload</h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      Unloads hidden UI WebViews after inactivity to reclaim WebKit memory, waking instantly when you open the tray, paste a link, or start a download.
                    </p>
                  </div>
                  <div className="flex items-center gap-1 rounded-xl bg-zinc-950 p-1 border border-zinc-800 shrink-0">
                    {[
                      { value: 1, label: "1m" },
                      { value: 3, label: "3m" },
                      { value: 5, label: "5m" },
                      { value: 10, label: "10m" },
                      { value: 30, label: "30m" },
                      { value: 0, label: "Never" },
                    ].map((opt) => {
                      const active = (settings.webview_idle_timeout_minutes ?? 5) === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          onClick={() =>
                            onUpdateSettings({ ...settings, webview_idle_timeout_minutes: opt.value })
                          }
                          className={`px-2.5 py-1 rounded-lg text-[11px] font-medium transition-all cursor-pointer ${
                            active
                              ? "bg-sky-600 text-white font-semibold shadow-sm"
                              : "text-zinc-400 hover:text-zinc-200"
                          }`}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>
                </div>
              </div>
            </div>

            {/* Theme */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 flex items-center justify-between gap-6">
              <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                <h4 className="text-xs font-semibold text-zinc-200">Interface Appearance</h4>
                <p className="text-[11px] text-zinc-500 leading-relaxed">
                  Choose between Dark mode, Light mode, or follow {isWindows ? "Windows" : "macOS"} System preferences.
                </p>
              </div>

              <div className="flex rounded-xl bg-zinc-950 p-1 border border-zinc-800 shrink-0">
                {[
                  { id: "dark", label: "Dark", icon: Moon },
                  { id: "system", label: "System", icon: Laptop },
                  { id: "light", label: "Light", icon: Sun },
                ].map((t) => {
                  const Icon = t.icon;
                  const isActive = settings.theme === t.id;
                  return (
                    <button
                      key={t.id}
                      type="button"
                      onClick={() => onUpdateSettings({ ...settings, theme: t.id })}
                      className={`flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium transition-all cursor-pointer ${
                        isActive
                          ? "bg-sky-600 text-white font-semibold shadow-sm"
                          : "text-zinc-400 hover:text-zinc-200"
                      }`}
                    >
                      <Icon className="w-3.5 h-3.5" />
                      <span>{t.label}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          </div>
        )}

        {/* TAB 2: PRESETS & FORMATS */}
        {activeTab === "download" && (
          <div className="space-y-6 animate-fade-in">
            {/* Quick Presets */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 space-y-4">
              <div className="flex items-center justify-between gap-4">
                <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                  <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider">
                    Quick Download Presets
                  </h3>
                  <p className="text-[11px] text-zinc-500 leading-relaxed">
                    Select a built-in profile or activate your custom presets.
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => setShowNewPresetModal(true)}
                  className="px-3.5 py-2 rounded-xl bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold flex items-center gap-1.5 transition-colors shrink-0 cursor-pointer shadow-sm"
                >
                  <Plus className="w-3.5 h-3.5" />
                  <span>New Preset</span>
                </button>
              </div>

              <div className="grid grid-cols-3 gap-2.5">
                {[
                  {
                    id: "max_compatibility",
                    title: "Max Compatibility",
                    sub: "MP4 • H.264 + AAC • 1080p (Plays everywhere)",
                  },
                  {
                    id: "highest_quality",
                    title: "Highest Quality",
                    sub: "Best Video + Audio • 4K/Best • Merged",
                  },
                  {
                    id: "audio_mp3",
                    title: "Audio Only (MP3)",
                    sub: "MP3 • 320kbps • High Quality Audio",
                  },
                  {
                    id: "audio_m4a",
                    title: "High Quality (M4A)",
                    sub: "M4A • AAC 256kbps • Apple Native",
                  },
                  {
                    id: "audio_flac",
                    title: "Lossless (FLAC)",
                    sub: "FLAC • Bit-perfect Studio Audio",
                  },
                ].map((preset) => (
                  <button
                    key={preset.id}
                    type="button"
                    onClick={() => handlePresetChange(preset.id)}
                    className={`p-3 rounded-xl border text-left transition-all cursor-pointer ${
                      settings.selected_preset === preset.id
                        ? "bg-sky-500/15 border-sky-500 text-sky-200"
                        : "bg-zinc-950 border-zinc-800 hover:border-zinc-700 text-zinc-300"
                    }`}
                  >
                    <div className="text-xs font-semibold">{preset.title}</div>
                    <div className="text-[10px] text-zinc-500 mt-1 leading-normal">{preset.sub}</div>
                  </button>
                ))}
              </div>

              {/* Custom Presets List */}
              {settings.custom_presets && settings.custom_presets.length > 0 && (
                <div className="pt-3 border-t border-zinc-800/60 space-y-2">
                  <h4 className="text-[11px] font-semibold text-zinc-400 uppercase tracking-wider">
                    Custom Presets
                  </h4>
                  <div className="grid grid-cols-2 gap-2">
                    {settings.custom_presets.map((cp) => (
                      <div
                        key={cp.id}
                        className="flex items-center justify-between p-3 rounded-xl bg-zinc-950 border border-zinc-800 text-xs"
                      >
                        <div className="space-y-0.5">
                          <div className="font-semibold text-zinc-200">{cp.name}</div>
                          <div className="text-[10px] text-zinc-500">
                            {cp.file_type.toUpperCase()} • {cp.video_resolution} • {cp.video_codec.toUpperCase()}
                          </div>
                        </div>
                        <button
                          type="button"
                          onClick={() => handleDeleteCustomPreset(cp.id)}
                          className="p-1 text-zinc-500 hover:text-red-400 transition-colors cursor-pointer"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>

            {/* Container format and resolution defaults */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 space-y-4">
              <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider">
                Default Format & Codec Preferences
              </h3>

              <div className="space-y-4">
                <div className="space-y-1.5">
                  <label className="text-xs font-medium text-zinc-300">Default Container Format</label>
                  <div className="grid grid-cols-5 gap-1.5">
                    {["mp4", "mkv", "webm", "mov", "mp3"].map((fmt) => (
                      <button
                        key={fmt}
                        type="button"
                        onClick={() => onUpdateSettings({ ...settings, default_file_type: fmt })}
                        className={`py-1.5 rounded-lg border text-xs font-semibold uppercase transition-all cursor-pointer ${
                          settings.default_file_type === fmt
                            ? "bg-sky-600 border-sky-500 text-white"
                            : "bg-zinc-950 border-zinc-800 text-zinc-400 hover:text-zinc-200"
                        }`}
                      >
                        {fmt}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="space-y-1.5">
                  <label className="text-xs font-medium text-zinc-300">Default Resolution Cap</label>
                  <div className="grid grid-cols-6 gap-1.5">
                    {["best", "2160p", "1440p", "1080p", "720p", "480p"].map((res) => (
                      <button
                        key={res}
                        type="button"
                        onClick={() => onUpdateSettings({ ...settings, default_video_resolution: res })}
                        className={`py-1.5 rounded-lg border text-xs font-semibold uppercase transition-all cursor-pointer ${
                          settings.default_video_resolution === res
                            ? "bg-sky-600 border-sky-500 text-white"
                            : "bg-zinc-950 border-zinc-800 text-zinc-400 hover:text-zinc-200"
                        }`}
                      >
                        {res}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Codecs */}
                <div className="grid grid-cols-2 gap-4 pt-2 border-t border-zinc-800/60">
                  <div className="space-y-1.5">
                    <label className="text-xs font-medium text-zinc-300">Preferred Video Codec</label>
                    <div className="grid grid-cols-4 gap-1.5">
                      {[
                        { id: "h264", label: "H.264" },
                        { id: "vp9", label: "VP9" },
                        { id: "av1", label: "AV1" },
                        { id: "any", label: "Auto" },
                      ].map((c) => (
                        <button
                          key={c.id}
                          type="button"
                          onClick={() => onUpdateSettings({ ...settings, default_video_codec: c.id })}
                          className={`py-1.5 rounded-lg border text-xs font-medium transition-all cursor-pointer ${
                            settings.default_video_codec === c.id
                              ? "bg-sky-600 border-sky-500 text-white"
                              : "bg-zinc-950 border-zinc-800 text-zinc-400 hover:text-zinc-200"
                          }`}
                        >
                          {c.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="space-y-1.5">
                    <label className="text-xs font-medium text-zinc-300">Preferred Audio Codec</label>
                    <div className="grid grid-cols-4 gap-1.5">
                      {[
                        { id: "aac", label: "AAC" },
                        { id: "mp3", label: "MP3" },
                        { id: "opus", label: "Opus" },
                        { id: "any", label: "Auto" },
                      ].map((a) => (
                        <button
                          key={a.id}
                          type="button"
                          onClick={() => onUpdateSettings({ ...settings, default_audio_codec: a.id })}
                          className={`py-1.5 rounded-lg border text-xs font-medium transition-all cursor-pointer ${
                            settings.default_audio_codec === a.id
                              ? "bg-sky-600 border-sky-500 text-white"
                              : "bg-zinc-950 border-zinc-800 text-zinc-400 hover:text-zinc-200"
                          }`}
                        >
                          {a.label}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              </div>
            </div>
          </div>
        )}

        {/* TAB 3: METADATA & SUBTITLES */}
        {activeTab === "subtitles" && (
          <div className="space-y-6 animate-fade-in">
            {/* Metadata and Chapters */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 space-y-4">
              <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider">
                Metadata & Chapters
              </h3>

              <div className="space-y-3">
                <div className="flex items-center justify-between gap-6 py-1">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">Embed Media Metadata Tags</h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      Embeds artist, track title, release date, and album into output tags.
                    </p>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={settings.embed_metadata}
                      onChange={(checked) =>
                        onUpdateSettings({ ...settings, embed_metadata: checked })
                      }
                    />
                  </div>
                </div>

                <div className="flex items-center justify-between gap-6 py-1 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">Embed Chapters Track</h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      Embeds chapter markers into video timeline for quick navigation.
                    </p>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={settings.embed_chapters}
                      onChange={(checked) =>
                        onUpdateSettings({ ...settings, embed_chapters: checked })
                      }
                    />
                  </div>
                </div>

                <div className="flex items-center justify-between gap-6 py-1 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">Embed Thumbnail / Cover Art</h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      Embeds album art directly inside MP4, MKV, or MP3 container.
                    </p>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={settings.embed_thumbnail}
                      onChange={(checked) =>
                        onUpdateSettings({ ...settings, embed_thumbnail: checked })
                      }
                    />
                  </div>
                </div>

                <div className="flex items-center justify-between gap-6 py-1 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">Save Separate Thumbnail (.jpg)</h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      Keep disabled to suppress standalone JPG files in your download folder.
                    </p>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={settings.download_thumbnails}
                      onChange={(checked) =>
                        onUpdateSettings({ ...settings, download_thumbnails: checked })
                      }
                    />
                  </div>
                </div>
              </div>
            </div>

            {/* Subtitles */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 space-y-4">
              <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider">
                Subtitles Extraction
              </h3>

              <div className="space-y-4">
                <div className="flex items-center justify-between gap-6 py-1">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">Auto-Download Subtitles</h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      Extract subtitles and closed captions when available.
                    </p>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={settings.download_subtitles}
                      onChange={(checked) =>
                        onUpdateSettings({ ...settings, download_subtitles: checked })
                      }
                    />
                  </div>
                </div>

                <div className="flex items-center justify-between gap-6 py-1 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                    <h4 className="text-xs font-semibold text-zinc-200">Embed Subtitles in Video</h4>
                    <p className="text-[11px] text-zinc-500 leading-relaxed">
                      Embeds subtitle stream into container rather than saving external .srt files.
                    </p>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={settings.embed_subtitles}
                      onChange={(checked) =>
                        onUpdateSettings({ ...settings, embed_subtitles: checked })
                      }
                    />
                  </div>
                </div>

                <div className="grid grid-cols-2 gap-4 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-1.5">
                    <label className="text-xs font-medium text-zinc-300">Subtitle Language</label>
                    <input
                      type="text"
                      placeholder="en, es, all"
                      value={settings.subtitle_language}
                      onChange={(e) =>
                        onUpdateSettings({ ...settings, subtitle_language: e.target.value })
                      }
                      className="w-full bg-zinc-950 border border-zinc-800 rounded-xl px-3 py-2 text-xs font-mono text-zinc-200"
                    />
                  </div>

                  <div className="space-y-1.5">
                    <label className="text-xs font-medium text-zinc-300">Subtitle Format</label>
                    <div className="flex rounded-lg bg-zinc-950 p-1 border border-zinc-800">
                      {["srt", "vtt", "ass"].map((f) => (
                        <button
                          key={f}
                          type="button"
                          onClick={() => onUpdateSettings({ ...settings, subtitle_format: f })}
                          className={`flex-1 py-1 rounded-md text-xs font-medium uppercase transition-all cursor-pointer ${
                            settings.subtitle_format === f
                              ? "bg-zinc-800 text-zinc-100 font-semibold"
                              : "text-zinc-400 hover:text-zinc-200"
                          }`}
                        >
                          {f}
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              </div>
            </div>

            {/* SponsorBlock */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 flex items-center justify-between gap-6">
              <div className="space-y-0.5 max-w-lg pr-4 min-w-0 flex-1">
                <h4 className="text-xs font-semibold text-zinc-200">SponsorBlock Ad & Promo Excision</h4>
                <p className="text-[11px] text-zinc-500 leading-relaxed">
                  Automatically excise sponsor spots, intros, end screens, and subscription nags.
                </p>
              </div>
              <div className="shrink-0">
                <ToggleSwitch
                  checked={settings.sponsor_block}
                  onChange={(checked) =>
                    onUpdateSettings({ ...settings, sponsor_block: checked })
                  }
                />
              </div>
            </div>
          </div>
        )}

        {/* TAB 4: ADVANCED & NETWORK */}
        {activeTab === "advanced" && (
          <div className="space-y-6 animate-fade-in">
            {/* Temporary Directory */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 flex items-center justify-between gap-6">
              <div className="space-y-1 max-w-lg pr-4 min-w-0 flex-1">
                <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider">
                  Isolated Temporary Chunk Storage
                </h3>
                <p className="text-[11px] text-zinc-500 leading-relaxed">
                  Streams (.part, .ytdl, DASH fragments) download into isolated cache storage before clean assembly into your destination folder.
                </p>
              </div>
              <button
                type="button"
                onClick={handleOpenTempFolder}
                className="px-4 py-2.5 rounded-xl bg-zinc-800 hover:bg-zinc-700 text-zinc-200 text-xs font-semibold flex items-center gap-1.5 transition-colors border border-zinc-700/50 cursor-pointer shrink-0 shadow-sm"
              >
                <FolderOpen className="w-3.5 h-3.5" />
                <span>Open Temp Cache</span>
              </button>
            </div>

            {/* Network Controls */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 space-y-4">
              <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider">
                Network & Throughput
              </h3>

              <div className="grid grid-cols-3 gap-6">
                <div className="space-y-1.5">
                  <label className="text-xs font-medium text-zinc-300">Rate Limit</label>
                  <input
                    type="text"
                    placeholder="Unlimited (e.g. 10M)"
                    value={settings.speed_limit}
                    onChange={(e) =>
                      onUpdateSettings({ ...settings, speed_limit: e.target.value })
                    }
                    className="w-full bg-zinc-950 border border-zinc-800 rounded-xl px-3 py-2 text-xs font-mono text-zinc-200"
                  />
                  <p className="text-[10px] text-zinc-500 leading-normal">Leave blank for maximum speed</p>
                </div>

                <div className="space-y-1.5">
                  <label className="text-xs font-medium text-zinc-300">Socket Timeout (s)</label>
                  <input
                    type="number"
                    min="5"
                    max="120"
                    value={settings.socket_timeout}
                    onChange={(e) =>
                      onUpdateSettings({ ...settings, socket_timeout: parseInt(e.target.value) || 30 })
                    }
                    className="w-full bg-zinc-950 border border-zinc-800 rounded-xl px-3 py-2 text-xs font-mono text-zinc-200"
                  />
                  <p className="text-[10px] text-zinc-500 leading-normal">Default: 30 seconds</p>
                </div>

                <div className="space-y-1.5">
                  <label className="text-xs font-medium text-zinc-300">Max Retries</label>
                  <input
                    type="number"
                    min="1"
                    max="50"
                    value={settings.max_retries}
                    onChange={(e) =>
                      onUpdateSettings({ ...settings, max_retries: parseInt(e.target.value) || 10 })
                    }
                    className="w-full bg-zinc-950 border border-zinc-800 rounded-xl px-3 py-2 text-xs font-mono text-zinc-200"
                  />
                  <p className="text-[10px] text-zinc-500 leading-normal">Default: 10 attempts</p>
                </div>
              </div>
            </div>

            {/* Custom Arguments */}
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 space-y-3">
              <div className="space-y-0.5 max-w-xl">
                <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider">
                  Global Additional Arguments
                </h3>
                <p className="text-[11px] text-zinc-500 leading-relaxed">
                  Any raw flags specified here will be appended to every yt-dlp execution (e.g. <span className="font-mono text-zinc-400">--no-mtime --geo-bypass</span>).
                </p>
              </div>
              <input
                type="text"
                placeholder="--no-mtime --geo-bypass"
                value={settings.custom_additional_arguments}
                onChange={(e) =>
                  onUpdateSettings({ ...settings, custom_additional_arguments: e.target.value })
                }
                className="w-full bg-zinc-950 border border-zinc-800 rounded-xl px-3.5 py-2.5 text-xs font-mono text-zinc-200 focus:outline-none focus:border-sky-500"
              />
            </div>
          </div>
        )}

        {/* TAB 5: BROWSER PROFILES */}
        {activeTab === "browser" && (
          <div className="space-y-6 animate-fade-in">
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 space-y-4">
              <div className="space-y-1 max-w-xl">
                <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider">
                  Custom Browser Disk Locations
                </h3>
                <p className="text-[11px] text-zinc-500 leading-relaxed">
                  Omnibolic automatically scans standard system paths for Chrome, Brave, Arc, Edge, Vivaldi, Opera, and Firefox. If you store profiles on external drives or portable browser setups, add their directories here.
                </p>
              </div>

              <form onSubmit={handleAddPath} className="flex items-center gap-3">
                <input
                  type="text"
                  placeholder={isWindows ? "D:\\Portables\\Chrome\\User Data" : "/Volumes/External/BrowserUserData..."}
                  value={customPathInput}
                  onChange={(e) => setCustomPathInput(e.target.value)}
                  className="flex-1 min-w-0 bg-zinc-950 border border-zinc-800 rounded-xl px-3.5 py-2 text-xs font-mono text-zinc-200"
                />
                <button
                  type="submit"
                  className="px-4 py-2 rounded-xl bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold flex items-center gap-1.5 shrink-0 cursor-pointer shadow-sm"
                >
                  <Plus className="w-3.5 h-3.5" />
                  <span>Add Path</span>
                </button>
              </form>

              {settings.custom_browser_paths.length > 0 && (
                <div className="space-y-1.5 pt-2">
                  {settings.custom_browser_paths.map((p) => (
                    <div
                      key={p}
                      className="flex items-center justify-between gap-4 p-2.5 rounded-lg bg-zinc-950 border border-zinc-800 text-xs font-mono text-zinc-300"
                    >
                      <span className="truncate flex-1">{p}</span>
                      <button
                        type="button"
                        onClick={() => onRemoveCustomPath(p)}
                        className="text-zinc-500 hover:text-rose-400 p-1 shrink-0 cursor-pointer"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        )}

        {/* TAB 6: SUBSYSTEMS */}
        {activeTab === "subsystems" && (
          <div className="space-y-6 animate-fade-in">
            <div className="bg-zinc-900/60 border border-zinc-800/80 rounded-2xl p-5 space-y-4">
              <div className="flex items-center justify-between gap-4 flex-wrap">
                <div className="space-y-1">
                  <h3 className="text-xs font-semibold text-zinc-200 uppercase tracking-wider flex items-center gap-2">
                    <span>Subsystems & Binary Engines</span>
                    {engineStatus?.portable_mode && (
                      <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-amber-500/20 text-amber-300 border border-amber-500/30">
                        PORTABLE MODE
                      </span>
                    )}
                  </h3>
                  {engineStatus?.managed_bin_dir && (
                    <p className="text-[11px] font-mono text-zinc-500 break-all">
                      Isolated bin: {engineStatus.managed_bin_dir}
                    </p>
                  )}
                </div>

                {isWindows && (
                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      disabled={isBootstrapping}
                      onClick={() => handleEngineAction(false)}
                      className="px-3 py-1.5 rounded-xl bg-sky-600 hover:bg-sky-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-1.5 transition-colors cursor-pointer"
                    >
                      <Wrench className="w-3.5 h-3.5" />
                      <span>{isBootstrapping ? "Installing..." : "Install / Repair Engines"}</span>
                    </button>
                    <button
                      type="button"
                      disabled={isBootstrapping}
                      onClick={() => handleEngineAction(true)}
                      className="px-3 py-1.5 rounded-xl bg-zinc-800 hover:bg-zinc-700 disabled:opacity-50 text-zinc-200 text-xs font-medium flex items-center gap-1.5 transition-colors border border-zinc-700/60 cursor-pointer"
                    >
                      <RefreshCw className={`w-3.5 h-3.5 ${isBootstrapping ? "animate-spin" : ""}`} />
                      <span>Check for Updates</span>
                    </button>
                  </div>
                )}
              </div>

              {/* Toolchain Mode Toggle */}
              {isWindows && (
                <div className="flex items-center justify-between gap-4 bg-zinc-950 border border-zinc-800 rounded-xl px-4 py-3">
                  <div className="space-y-0.5">
                    <h4 className="text-xs font-semibold text-zinc-200">Toolchain Resolution Mode</h4>
                    <p className="text-[11px] text-zinc-500">
                      Managed mode isolates Omnibolic from stale or broken global PATH binaries.
                    </p>
                  </div>
                  <div className="flex rounded-lg bg-zinc-900 p-1 border border-zinc-800 shrink-0">
                    {[
                      { id: "managed", label: "Managed (Recommended)" },
                      { id: "system", label: "System PATH" },
                    ].map((mode) => {
                      const active = (settings.toolchain_mode || "managed") === mode.id;
                      return (
                        <button
                          key={mode.id}
                          type="button"
                          onClick={() => onUpdateSettings({ ...settings, toolchain_mode: mode.id })}
                          className={`px-3 py-1 rounded-md text-xs font-medium transition-all cursor-pointer ${
                            active
                              ? "bg-sky-600 text-white font-semibold"
                              : "text-zinc-400 hover:text-zinc-200"
                          }`}
                        >
                          {mode.label}
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              {/* Live Engine Bootstrap Progress */}
              {isBootstrapping && bootstrapProgress && (
                <div className="bg-sky-950/30 border border-sky-800/40 rounded-xl p-4 space-y-2">
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-semibold text-sky-300">
                      {bootstrapProgress.message}
                    </span>
                    <span className="font-mono text-sky-200">
                      {bootstrapProgress.percent.toFixed(1)}%
                      {bootstrapProgress.speed !== "-" ? ` • ${bootstrapProgress.speed}` : ""}
                    </span>
                  </div>
                  <div className="h-1.5 w-full bg-zinc-900 rounded-full overflow-hidden">
                    <div
                      className="h-full bg-sky-500 transition-all duration-150"
                      style={{ width: `${Math.max(bootstrapProgress.percent, 4)}%` }}
                    />
                  </div>
                </div>
              )}

              {subsystemError && (
                <div className="bg-rose-950/40 border border-rose-800/50 rounded-xl p-3 text-xs text-rose-300">
                  {subsystemError}
                </div>
              )}

              <div className="grid grid-cols-2 gap-4">
                <div className="bg-zinc-950 border border-zinc-800 rounded-xl p-4 space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-zinc-200">yt-dlp Core</span>
                    <span
                      className={`text-[10px] font-mono px-2 py-0.5 rounded-full shrink-0 ${
                        engineStatus?.ytdlp_installed
                          ? "bg-emerald-500/20 text-emerald-300 border border-emerald-500/30"
                          : "bg-rose-500/20 text-rose-300 border border-rose-500/30"
                      }`}
                    >
                      {engineStatus?.ytdlp_installed ? "RESOLVED" : "MISSING"}
                    </span>
                  </div>
                  <div className="text-[11px] font-mono text-zinc-400 truncate">
                    {engineStatus?.ytdlp_path || "Not found in active toolchain"}
                  </div>
                  {engineStatus?.ytdlp_version && (
                    <div className="text-[10px] text-zinc-500">
                      Version: {engineStatus.ytdlp_version}
                    </div>
                  )}
                </div>

                <div className="bg-zinc-950 border border-zinc-800 rounded-xl p-4 space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-zinc-200">Deno JS Runtime</span>
                    <span
                      className={`text-[10px] font-mono px-2 py-0.5 rounded-full shrink-0 ${
                        engineStatus?.deno_installed
                          ? "bg-emerald-500/20 text-emerald-300 border border-emerald-500/30"
                          : "bg-rose-500/20 text-rose-300 border border-rose-500/30"
                      }`}
                    >
                      {engineStatus?.deno_installed ? "RESOLVED" : "MISSING"}
                    </span>
                  </div>
                  <div className="text-[11px] font-mono text-zinc-400 truncate">
                    {engineStatus?.deno_path || "Not found in active toolchain"}
                  </div>
                  {engineStatus?.deno_version && (
                    <div className="text-[10px] text-zinc-500 truncate">
                      {engineStatus.deno_version}
                    </div>
                  )}
                </div>

                <div className="bg-zinc-950 border border-zinc-800 rounded-xl p-4 space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-zinc-200">FFmpeg + FFprobe</span>
                    <span
                      className={`text-[10px] font-mono px-2 py-0.5 rounded-full shrink-0 ${
                        engineStatus?.ffmpeg_installed && (engineStatus?.ffprobe_installed ?? true)
                          ? "bg-emerald-500/20 text-emerald-300 border border-emerald-500/30"
                          : "bg-rose-500/20 text-rose-300 border border-rose-500/30"
                      }`}
                    >
                      {engineStatus?.ffmpeg_installed ? "RESOLVED" : "MISSING"}
                    </span>
                  </div>
                  <div className="text-[11px] font-mono text-zinc-400 truncate">
                    {engineStatus?.ffmpeg_path || "Not found in active toolchain"}
                  </div>
                  {engineStatus?.ffprobe_path && (
                    <div className="text-[10px] font-mono text-zinc-500 truncate">
                      ffprobe: {engineStatus.ffprobe_path}
                    </div>
                  )}
                </div>

                <div className="bg-zinc-950 border border-zinc-800 rounded-xl p-4 space-y-2">
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-xs font-semibold text-zinc-200">gallery-dl</span>
                    <span
                      className={`text-[10px] font-mono px-2 py-0.5 rounded-full shrink-0 ${
                        engineStatus?.gallery_dl_installed
                          ? "bg-emerald-500/20 text-emerald-300 border border-emerald-500/30"
                          : "bg-rose-500/20 text-rose-300 border border-rose-500/30"
                      }`}
                    >
                      {engineStatus?.gallery_dl_installed ? "RESOLVED" : "MISSING"}
                    </span>
                  </div>
                  <div className="text-[11px] font-mono text-zinc-400 truncate">
                    {engineStatus?.gallery_dl_path || "Not found in active toolchain"}
                  </div>
                  {engineStatus?.gallery_dl_version && (
                    <div className="text-[10px] text-zinc-500">
                      Version: {engineStatus.gallery_dl_version}
                    </div>
                  )}
                </div>
              </div>

              {/* Runtime Info */}
              <div className="bg-emerald-950/20 border border-emerald-800/30 rounded-xl p-4 flex items-start gap-3">
                <CheckCircle className="w-4 h-4 text-emerald-400 shrink-0 mt-0.5" />
                <div className="text-xs space-y-1 max-w-xl">
                  <span className="font-semibold text-emerald-300">
                    Isolated Runtime Active
                  </span>
                  <p className="text-zinc-400 text-[11px] leading-relaxed">
                    {isWindows
                      ? "Instagram Story Reels, native Reddit/X streaming, SHA-256 verified binary isolation, and Windows DPAPI cookie decryption run directly in-process."
                      : "Instagram Story Embedded Reels Extraction & Clean Highlight IDs are enabled. Native Keychain PBKDF2 AES-128-CBC decryption is running in-process with zero Python helpers."}
                  </p>
                </div>
              </div>

              {/* Supported Platforms */}
              <div className="pt-2 border-t border-zinc-800/60 space-y-2.5">
                <span className="text-[11px] font-semibold text-zinc-400 uppercase tracking-wider block">
                  Integrated Platform Modules
                </span>
                <div className="flex flex-wrap gap-2">
                  {["youtube", "instagram", "twitter", "reddit", "tiktok", "imgur", "flickr"].map((p) => (
                    <div
                      key={p}
                      className="px-2.5 py-1.5 rounded-xl bg-zinc-950 border border-zinc-800"
                    >
                      <PlatformIcon platform={p} size="xs" showLabel />
                    </div>
                  ))}
                </div>
              </div>
            </div>
          </div>
        )}
      </div>

      {/* CREATE CUSTOM PRESET MODAL */}
      {showNewPresetModal && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm animate-fade-in">
          <div className="w-full max-w-md bg-zinc-900 border border-zinc-700/60 rounded-2xl p-6 shadow-2xl space-y-4 text-zinc-100">
            <h3 className="text-sm font-semibold text-zinc-100">Create Custom Preset</h3>

            <form onSubmit={handleSaveCustomPreset} className="space-y-4">
              <div className="space-y-1">
                <label className="text-xs font-medium text-zinc-300">Preset Name</label>
                <input
                  type="text"
                  required
                  placeholder="e.g. My 4K Archival Preset"
                  value={presetName}
                  onChange={(e) => setPresetName(e.target.value)}
                  className="w-full bg-zinc-950 border border-zinc-800 rounded-xl px-3 py-2 text-xs text-zinc-100"
                />
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div className="space-y-1">
                  <label className="text-xs font-medium text-zinc-300">Format</label>
                  <select
                    value={presetFileType}
                    onChange={(e) => setPresetFileType(e.target.value)}
                    className="w-full bg-zinc-950 border border-zinc-800 rounded-xl px-3 py-2 text-xs text-zinc-200"
                  >
                    <option value="mp4">MP4</option>
                    <option value="mkv">MKV</option>
                    <option value="webm">WebM</option>
                    <option value="mov">MOV</option>
                    <option value="mp3">MP3</option>
                    <option value="m4a">M4A</option>
                    <option value="flac">FLAC</option>
                  </select>
                </div>

                <div className="space-y-1">
                  <label className="text-xs font-medium text-zinc-300">Max Resolution</label>
                  <select
                    value={presetRes}
                    onChange={(e) => setPresetRes(e.target.value)}
                    className="w-full bg-zinc-950 border border-zinc-800 rounded-xl px-3 py-2 text-xs text-zinc-200"
                  >
                    <option value="best">Best Available</option>
                    <option value="2160p">4K (2160p)</option>
                    <option value="1440p">2K (1440p)</option>
                    <option value="1080p">1080p Full HD</option>
                    <option value="720p">720p HD</option>
                    <option value="480p">480p</option>
                  </select>
                </div>
              </div>

              <div className="grid grid-cols-2 gap-3">
                <div className="space-y-1">
                  <label className="text-xs font-medium text-zinc-300">Video Codec</label>
                  <select
                    value={presetVCodec}
                    onChange={(e) => setPresetVCodec(e.target.value)}
                    className="w-full bg-zinc-950 border border-zinc-800 rounded-xl px-3 py-2 text-xs text-zinc-200"
                  >
                    <option value="h264">H.264 (Universal)</option>
                    <option value="vp9">VP9</option>
                    <option value="av1">AV1</option>
                    <option value="any">Auto</option>
                  </select>
                </div>

                <div className="space-y-1">
                  <label className="text-xs font-medium text-zinc-300">Audio Codec</label>
                  <select
                    value={presetACodec}
                    onChange={(e) => setPresetACodec(e.target.value)}
                    className="w-full bg-zinc-950 border border-zinc-800 rounded-xl px-3 py-2 text-xs text-zinc-200"
                  >
                    <option value="aac">AAC</option>
                    <option value="mp3">MP3</option>
                    <option value="opus">Opus</option>
                    <option value="flac">FLAC</option>
                    <option value="any">Auto</option>
                  </select>
                </div>
              </div>

              <div className="space-y-3 pt-3 border-t border-zinc-800">
                <div className="flex items-center justify-between gap-4">
                  <span className="text-xs text-zinc-300 font-medium">Embed Subtitles</span>
                  <ToggleSwitch
                    checked={presetEmbedSubs}
                    onChange={setPresetEmbedSubs}
                  />
                </div>
                <div className="flex items-center justify-between gap-4">
                  <span className="text-xs text-zinc-300 font-medium">Skip Sponsor Segments</span>
                  <ToggleSwitch
                    checked={presetSponsorBlock}
                    onChange={setPresetSponsorBlock}
                  />
                </div>
              </div>

              <div className="flex items-center justify-end gap-2 pt-3 border-t border-zinc-800">
                <button
                  type="button"
                  onClick={() => setShowNewPresetModal(false)}
                  className="px-4 py-2 rounded-xl text-xs text-zinc-400 hover:text-zinc-200 cursor-pointer"
                >
                  Cancel
                </button>
                <button
                  type="submit"
                  className="px-4 py-2 rounded-xl bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold cursor-pointer shadow-sm"
                >
                  Save Preset
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
};
