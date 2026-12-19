import React, { useState, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Download,
  Clipboard,
  AppWindow,
  Check,
  Images,
  Loader2,
  ChevronDown,
} from "lucide-react";
import {
  DownloadItem,
  DownloadOptions,
  DownloadProgressPayload,
  MediaPreviewInfo,
} from "../types";
import { OmnibolicLogo } from "./Logo";
import { PlatformIcon, detectPlatformFromUrl } from "./PlatformIcon";

const PHOTO_PRESETS = [
  { value: "original", label: "Original Format" },
  { value: "jpg", label: "JPG (Universal)" },
  { value: "png", label: "PNG (Lossless)" },
  { value: "webp", label: "WebP (Compact)" },
];

const VIDEO_PRESETS = [
  { value: "max_compatibility", label: "Max Compatibility" },
  { value: "best_quality", label: "Best Quality" },
  { value: "4k", label: "4K Ultra HD" },
  { value: "1080p", label: "1080p Full HD" },
  { value: "720p", label: "720p HD" },
  { value: "480p", label: "480p SD" },
];

const AUDIO_PRESETS = [
  { value: "audio_only", label: "Audio Only (MP3)" },
  { value: "audio_m4a", label: "High Quality (M4A)" },
  { value: "audio_flac", label: "Lossless (FLAC)" },
  { value: "audio_opus", label: "High Efficiency (Opus)" },
  { value: "audio_wav", label: "Uncompressed (WAV)" },
];

export const TrayPopoverView: React.FC = () => {
  const [url, setUrl] = useState("");
  const [format, setFormat] = useState<"photo" | "video" | "audio">("video");
  const [preset, setPreset] = useState("max_compatibility");
  const [isPresetOpen, setIsPresetOpen] = useState(false);
  const dropdownRef = useRef<HTMLDivElement>(null);
  const [isDownloading, setIsDownloading] = useState(false);
  const [downloadSuccess, setDownloadSuccess] = useState(false);
  const [trayError, setTrayError] = useState<string | null>(null);
  const [previewInfo, setPreviewInfo] = useState<MediaPreviewInfo | null>(null);
  const [isAnalyzing, setIsAnalyzing] = useState(false);
  const [activeDownload, setActiveDownload] = useState<DownloadItem | null>(null);
  const successTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (dropdownRef.current && !dropdownRef.current.contains(e.target as Node)) {
        setIsPresetOpen(false);
      }
    };
    if (isPresetOpen) {
      document.addEventListener("mousedown", handleClickOutside);
      return () => document.removeEventListener("mousedown", handleClickOutside);
    }
  }, [isPresetOpen]);

  useEffect(() => {
    // Ensure document and body backgrounds are completely transparent so no ghost canvas shows
    document.documentElement.classList.add("tray-view");
    document.body.classList.add("tray-view");
    document.documentElement.style.backgroundColor = "transparent";
    document.documentElement.style.background = "transparent";
    document.body.style.backgroundColor = "transparent";
    document.body.style.background = "transparent";

    // Auto-read URL from clipboard on mount
    const checkClipboard = async () => {
      try {
        const text = await invoke<string | null>("read_clipboard");
        if (text && (text.startsWith("http://") || text.startsWith("https://"))) {
          const trimmed = text.trim();
          setUrl(trimmed);
          triggerPreview(trimmed);
        }
      } catch {
        // Ignore clipboard read errors
      }
    };
    checkClipboard();

    // Fetch initial active download
    const fetchActive = async () => {
      try {
        const items = await invoke<DownloadItem[]>("get_download_items");
        const active = items.find(
          (i) => i.status === "downloading" || i.status === "queued"
        );
        if (active) {
          setActiveDownload(active);
        }
      } catch {
        // Ignore
      }
    };
    fetchActive();

    // Listen to real-time progress events
    let unlisten: (() => void) | undefined;
    listen<DownloadProgressPayload>("download:progress", (event) => {
      const payload = event.payload;
      if (payload.status === "downloading" || payload.status === "queued") {
        setActiveDownload((prev) => {
          if (prev && prev.id === payload.id && prev.status === "cancelled") {
            return prev;
          }
          return {
          ...(prev || {
            id: payload.id,
            url: "",
            title: payload.title || "Downloading...",
            platform: payload.platform || "media",
            status: payload.status as DownloadItem["status"],
            progress: payload.progress,
            speed: payload.speed,
            eta: payload.eta,
            total_size: payload.total_size,
            downloaded_bytes: 0,
            error_message: null,
            output_path: payload.output_path,
            thumbnail_url: payload.thumbnail_url,
            file_type: "media",
            resolution: "",
            created_at: new Date().toISOString(),
          }),
          platform: payload.platform || prev?.platform || "media",
          progress: payload.progress,
          speed: payload.speed,
          eta: payload.eta,
          total_size: payload.total_size,
          status: payload.status as DownloadItem["status"],
          title: payload.title || prev?.title || "Downloading...",
          is_gallery:
            payload.is_gallery !== undefined
              ? payload.is_gallery
              : prev?.is_gallery,
          gallery_count:
            payload.gallery_count !== undefined
              ? payload.gallery_count
              : prev?.gallery_count,
          batch_progress:
            payload.batch_progress !== undefined
              ? payload.batch_progress || undefined
              : prev?.batch_progress,
          };
        });
      } else {
        setActiveDownload((prev) => (prev?.id === payload.id ? null : prev));
      }
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      if (unlisten) unlisten();
      if (successTimerRef.current) clearTimeout(successTimerRef.current);
    };
  }, []);

  const triggerPreview = async (targetUrl: string) => {
    if (!targetUrl || (!targetUrl.startsWith("http://") && !targetUrl.startsWith("https://"))) {
      return;
    }
    setIsAnalyzing(true);
    setTrayError(null);
    try {
      const info = await invoke<MediaPreviewInfo>("fetch_media_preview", { url: targetUrl });
      setPreviewInfo(info);
      const count = info.gallery_count ?? info.gallery_items?.length ?? 0;
      const firstUrl = (info.gallery_items?.[0]?.url || "").toLowerCase();
      const looksLikeVideo =
        targetUrl.toLowerCase().includes("/reel/") ||
        firstUrl.includes(".mp4") ||
        firstUrl.includes(".m4v") ||
        firstUrl.includes(".webm") ||
        firstUrl.includes("video.twimg.com") ||
        firstUrl.includes("v.redd.it");
      const isPhotoOrGal = Boolean(
        !looksLikeVideo &&
          ((info.is_gallery && count >= 1) ||
            (info.gallery_items && info.gallery_items.length >= 1))
      );
      if (isPhotoOrGal) {
        setFormat("photo");
        setPreset("original");
      }
    } catch {
      // Ignore preview errors in tray
    } finally {
      setIsAnalyzing(false);
    }
  };

  const handleUrlChange = (newUrl: string) => {
    setUrl(newUrl);
    setTrayError(null);
    if (newUrl.startsWith("http://") || newUrl.startsWith("https://")) {
      triggerPreview(newUrl.trim());
    } else {
      setPreviewInfo(null);
    }
  };

  const handlePaste = async () => {
    try {
      const text = await invoke<string | null>("read_clipboard");
      if (text) {
        const trimmed = text.trim();
        setUrl(trimmed);
        triggerPreview(trimmed);
      }
    } catch {
      // Ignore
    }
  };

  const handleOpenMain = async () => {
    try {
      await invoke("show_main_window");
    } catch (err) {
      console.error("Failed to show main window:", err);
    }
  };

  const handleQuit = async () => {
    try {
      await invoke("quit_app");
    } catch (err) {
      console.error("Failed to quit app:", err);
    }
  };

  const isGalleryPreview = Boolean(
    (previewInfo?.is_gallery && (previewInfo?.gallery_count ?? 0) > 1) ||
    (previewInfo?.gallery_items && previewInfo.gallery_items.length > 1)
  );

  const galleryPreviewCount = previewInfo?.gallery_count || previewInfo?.gallery_items?.length || 0;

  const currentPresetOptions =
    format === "photo"
      ? PHOTO_PRESETS
      : format === "video"
      ? VIDEO_PRESETS
      : AUDIO_PRESETS;

  const currentPresetLabel =
    currentPresetOptions.find((p) => p.value === preset)?.label ||
    currentPresetOptions[0]?.label ||
    "Select Preset";

  const handleDownload = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!url.trim()) return;

    setIsDownloading(true);
    setTrayError(null);

    let file_type = "mp4";
    let video_resolution = "1080p";
    let video_codec = "h264";
    let audio_codec = "aac";
    let gallery_format: string | undefined = undefined;

    if (format === "photo") {
      file_type = preset;
      gallery_format = preset;
    } else if (format === "video") {
      switch (preset) {
        case "max_compatibility":
          file_type = "mp4";
          video_resolution = "1080p";
          video_codec = "h264";
          audio_codec = "aac";
          break;
        case "best_quality":
          file_type = "mp4";
          video_resolution = "best";
          video_codec = "any";
          audio_codec = "any";
          break;
        case "4k":
          file_type = "mp4";
          video_resolution = "2160p";
          video_codec = "any";
          audio_codec = "any";
          break;
        case "1080p":
          file_type = "mp4";
          video_resolution = "1080p";
          video_codec = "h264";
          audio_codec = "aac";
          break;
        case "720p":
          file_type = "mp4";
          video_resolution = "720p";
          video_codec = "h264";
          audio_codec = "aac";
          break;
        case "480p":
          file_type = "mp4";
          video_resolution = "480p";
          video_codec = "h264";
          audio_codec = "aac";
          break;
        default:
          file_type = "mp4";
          video_resolution = "1080p";
          video_codec = "h264";
          audio_codec = "aac";
      }
    } else {
      switch (preset) {
        case "audio_mp3":
        case "audio_only":
          file_type = "mp3";
          audio_codec = "mp3";
          break;
        case "audio_m4a":
          file_type = "m4a";
          audio_codec = "aac";
          break;
        case "audio_flac":
          file_type = "flac";
          audio_codec = "flac";
          break;
        case "audio_opus":
          file_type = "opus";
          audio_codec = "opus";
          break;
        case "audio_wav":
          file_type = "wav";
          audio_codec = "any";
          break;
        default:
          file_type = "mp3";
          audio_codec = "mp3";
      }
    }

    const options: DownloadOptions = {
      url: url.trim(),
      file_type,
      video_resolution,
      video_codec,
      audio_codec,
      download_subtitles: false,
      subtitle_language: null,
      embed_subtitles: true,
      subtitle_format: "srt",
      download_thumbnail: false,
      embed_thumbnail: false,
      embed_metadata: true,
      split_chapters: false,
      sponsor_block: false,
      custom_filename: null,
      additional_arguments: null,
      custom_save_folder: null,
      gallery_format,
      expected_count: galleryPreviewCount > 0 ? galleryPreviewCount : undefined,
    };

    try {
      await invoke("start_download", { options });
      setUrl("");
      setPreviewInfo(null);
      setDownloadSuccess(true);
      if (successTimerRef.current) clearTimeout(successTimerRef.current);
      successTimerRef.current = setTimeout(() => {
        setDownloadSuccess(false);
      }, 2000);
    } catch (err) {
      console.error("Tray download error:", err);
      setTrayError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsDownloading(false);
    }
  };

  const isWindows = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");
  const [trayAnchor, setTrayAnchor] = useState<"top" | "bottom">(() => {
    if (typeof window !== "undefined") {
      const winAnchor = (window as unknown as { __OMNIBOLIC_TRAY_ANCHOR__?: string }).__OMNIBOLIC_TRAY_ANCHOR__;
      if (winAnchor === "top" || winAnchor === "bottom") return winAnchor;
    }
    return isWindows ? "bottom" : "top";
  });

  useEffect(() => {
    invoke<string>("get_tray_anchor")
      .then((a) => {
        if (a === "top" || a === "bottom") setTrayAnchor(a);
      })
      .catch(() => {});
    const onAnchor = (e: Event) => {
      const detail = (e as CustomEvent<string>).detail;
      if (detail === "top" || detail === "bottom") {
        setTrayAnchor(detail);
      }
    };
    window.addEventListener("omnibolic:tray-anchor", onAnchor);
    return () => window.removeEventListener("omnibolic:tray-anchor", onAnchor);
  }, []);

  const anchorBottom = isWindows && trayAnchor === "bottom";

  return (
    <div
      className={`w-full px-1.5 text-zinc-100 select-none overflow-visible ${
        isWindows ? "max-w-[356px]" : "w-[340px]"
      } ${
        anchorBottom ? "min-h-screen flex flex-col justify-end pb-2.5" : "pt-2"
      }`}
    >
      {/* Popover Card */}
      <div className="relative w-full bg-zinc-900/95 backdrop-blur-2xl border border-white/10 rounded-2xl p-3.5 flex flex-col justify-between shadow-2xl gap-2.5">
        {/* Popover Arrow Pointer anchoring to macOS menu bar / Windows top or bottom taskbar */}
        <div
          className={
            anchorBottom
              ? "absolute -bottom-[6px] left-1/2 -translate-x-1/2 w-3 h-3 rotate-45 bg-zinc-900/95 border-b border-r border-white/10 z-20 pointer-events-none"
              : "absolute -top-[6px] left-1/2 -translate-x-1/2 w-3 h-3 rotate-45 bg-zinc-900/95 border-t border-l border-white/10 z-20 pointer-events-none"
          }
          aria-hidden="true"
        />

        {/* Header: App icon + "Omnibolic" (bold white) on the left, Full View icon on the right */}
        <div className="flex items-center justify-between pb-0.5">
          <div className="flex items-center gap-2">
            <OmnibolicLogo size={20} className="rounded-md shadow-sm" />
            <span className="text-xs font-bold tracking-tight text-white">
              Omnibolic
            </span>
          </div>

          <button
            onClick={handleOpenMain}
            title="Open Full View"
            className="p-1 rounded-lg text-zinc-400 hover:text-white hover:bg-zinc-800/80 transition-colors cursor-pointer"
          >
            <AppWindow className="w-3.5 h-3.5" />
          </button>
        </div>

        {/* Active Download Status Badge & Progress */}
        {activeDownload && (
          <div className="bg-zinc-950/90 border border-zinc-800/80 rounded-xl p-2 flex flex-col gap-1.5">
            <div className="flex items-center justify-between gap-1.5">
              <div className="flex items-center gap-1.5 min-w-0">
                <PlatformIcon platform={activeDownload.platform} size="xs" />
                {(activeDownload.is_gallery || (activeDownload.gallery_count && activeDownload.gallery_count > 1)) && (
                  <span className="px-1.5 py-0.5 rounded text-[9px] font-semibold bg-purple-950/80 border border-purple-800/60 text-purple-300 flex items-center gap-1 shrink-0">
                    <Images className="w-2.5 h-2.5 text-purple-400" />
                    <span>{activeDownload.gallery_count || 4}</span>
                  </span>
                )}
                <span className="text-[10px] font-medium text-zinc-200 truncate">
                  {activeDownload.title}
                </span>
              </div>
              <span className="text-[10px] font-mono text-zinc-400 shrink-0">
                {activeDownload.progress.toFixed(0)}%
              </span>
            </div>

            <div className="h-1 w-full bg-zinc-800 rounded-full overflow-hidden">
              <div
                className={`h-full rounded-full transition-all duration-200 ${
                  activeDownload.is_gallery
                    ? "bg-gradient-to-r from-purple-500 to-indigo-500"
                    : "bg-gradient-to-r from-sky-500 to-indigo-500"
                }`}
                style={{ width: `${Math.max(activeDownload.progress, 3)}%` }}
              />
            </div>

            <div className="flex items-center justify-between text-[9px] text-zinc-400 font-mono">
              <span className="text-purple-300 truncate">
                {activeDownload.batch_progress || (
                  activeDownload.is_gallery
                    ? `Batch image progress • ${activeDownload.speed !== "-" ? activeDownload.speed : "processing"}`
                    : activeDownload.speed !== "-" ? activeDownload.speed : "Downloading"
                )}
              </span>
              {activeDownload.eta !== "-" && <span>ETA: {activeDownload.eta}</span>}
            </div>
          </div>
        )}

        {/* URL Input */}
        <form onSubmit={handleDownload} className="flex flex-col gap-2.5">
          <div className="flex items-center gap-2 bg-zinc-900/80 border border-zinc-700/50 rounded-xl px-3 py-1.5 focus-within:border-sky-500 transition-colors">
            {url.trim().startsWith("http") && (
              <PlatformIcon platform={detectPlatformFromUrl(url)} size="xs" />
            )}
            <input
              type="text"
              placeholder="YouTube, Instagram, Reddit, X link..."
              value={url}
              onChange={(e) => handleUrlChange(e.target.value)}
              className="flex-1 bg-transparent text-xs font-mono text-zinc-200 placeholder:text-zinc-500 focus:outline-none"
            />
            {isAnalyzing ? (
              <Loader2 className="w-3.5 h-3.5 text-sky-400 animate-spin" />
            ) : (
              <button
                type="button"
                onClick={handlePaste}
                title="Paste URL"
                className="p-1 rounded-md text-zinc-400 hover:text-white transition-colors cursor-pointer"
              >
                <Clipboard className="w-3.5 h-3.5" />
              </button>
            )}
          </div>

          {/* Gallery Badge Notification if Gallery Detected */}
          {isGalleryPreview && (
            <div className="flex items-center justify-between bg-purple-950/40 border border-purple-800/50 rounded-lg px-2.5 py-1 text-[11px] text-purple-300">
              <div className="flex items-center gap-1.5 font-medium">
                <Images className="w-3.5 h-3.5 text-purple-400" />
                <span>Gallery • {galleryPreviewCount || "Multi"} Images</span>
              </div>
              <span className="font-mono text-[10px] text-purple-400">Carousel</span>
            </div>
          )}

          {trayError && (
            <div className="bg-rose-950/50 border border-rose-800/60 rounded-lg px-2.5 py-1.5 text-[10px] text-rose-300 break-words">
              {trayError}
            </div>
          )}

          {/* Format Selector: Segmented Pill Controls */}
          <div className="flex items-center justify-between">
            <span className="text-xs text-zinc-400 font-medium">Format:</span>
            <div className="flex rounded-lg bg-zinc-950/80 p-0.5 border border-zinc-800/80">
              <button
                type="button"
                onClick={() => {
                  setFormat("photo");
                  setPreset("original");
                  setIsPresetOpen(false);
                }}
                className={`px-3 py-1 rounded-md text-xs font-medium transition-all cursor-pointer ${
                  format === "photo"
                    ? "bg-sky-500 text-white font-semibold shadow-sm"
                    : "text-zinc-400 hover:text-zinc-200"
                }`}
              >
                Photo
              </button>
              <button
                type="button"
                onClick={() => {
                  setFormat("video");
                  setPreset("max_compatibility");
                  setIsPresetOpen(false);
                }}
                className={`px-3 py-1 rounded-md text-xs font-medium transition-all cursor-pointer ${
                  format === "video"
                    ? "bg-sky-500 text-white font-semibold shadow-sm"
                    : "text-zinc-400 hover:text-zinc-200"
                }`}
              >
                Video
              </button>
              <button
                type="button"
                onClick={() => {
                  setFormat("audio");
                  setPreset("audio_only");
                  setIsPresetOpen(false);
                }}
                className={`px-3 py-1 rounded-md text-xs font-medium transition-all cursor-pointer ${
                  format === "audio"
                    ? "bg-sky-500 text-white font-semibold shadow-sm"
                    : "text-zinc-400 hover:text-zinc-200"
                }`}
              >
                Audio
              </button>
            </div>
          </div>

          {/* Preset Selector */}
          <div className="flex items-center justify-between relative" ref={dropdownRef}>
            <span className="text-xs text-zinc-400 font-medium">Preset:</span>
            <button
              type="button"
              onClick={() => setIsPresetOpen((prev) => !prev)}
              className="flex items-center gap-1.5 bg-zinc-900/90 border border-zinc-750/80 hover:border-zinc-600 rounded-lg px-2.5 py-1 text-xs text-zinc-200 font-medium focus:outline-none transition-colors cursor-pointer"
            >
              <span>{currentPresetLabel}</span>
              <ChevronDown
                className={`w-3 h-3 text-zinc-400 transition-transform duration-150 ${
                  isPresetOpen ? "rotate-180" : ""
                }`}
              />
            </button>

            {isPresetOpen && (
              <div
                className={`absolute right-0 w-48 bg-zinc-900/98 backdrop-blur-2xl border border-zinc-750/90 rounded-xl shadow-2xl py-1 z-50 max-h-52 overflow-y-auto ${
                  anchorBottom ? "bottom-full mb-1.5" : "top-full mt-1.5"
                }`}
              >
                {currentPresetOptions.map((opt) => {
                  const isSelected = preset === opt.value;
                  return (
                    <button
                      key={opt.value}
                      type="button"
                      onClick={() => {
                        setPreset(opt.value);
                        setIsPresetOpen(false);
                      }}
                      className={`w-full px-3 py-1.5 text-left text-xs flex items-center justify-between transition-colors cursor-pointer ${
                        isSelected
                          ? "bg-sky-500/15 text-sky-400 font-medium"
                          : "text-zinc-300 hover:bg-zinc-800 hover:text-white"
                      }`}
                    >
                      <span>{opt.label}</span>
                      {isSelected && <Check className="w-3.5 h-3.5 text-sky-400" />}
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {/* Main Action Button */}
          <button
            type="submit"
            disabled={!url.trim() || isDownloading}
            className={`w-full py-2 rounded-xl text-xs font-medium flex items-center justify-center gap-1.5 shadow-md shadow-sky-600/20 active:scale-[0.99] transition-all cursor-pointer ${
              downloadSuccess
                ? "bg-emerald-600 text-white"
                : !url.trim() || isDownloading
                ? "bg-zinc-800 text-zinc-500 cursor-not-allowed border border-zinc-750"
                : "bg-sky-600 hover:bg-sky-500 text-white"
            }`}
          >
            {downloadSuccess ? (
              <>
                <Check className="w-3.5 h-3.5" />
                <span>Queued Successfully!</span>
              </>
            ) : isDownloading ? (
              <span>Adding to queue...</span>
            ) : (
              <>
                <Download className="w-3.5 h-3.5" />
                <span>
                  {format === "photo" && galleryPreviewCount > 0
                    ? `Download ${galleryPreviewCount} Images`
                    : "Download"}
                </span>
              </>
            )}
          </button>
        </form>

        {/* Separator line and bottom footer */}
        <div className="pt-2 border-t border-zinc-800/80 flex items-center justify-between">
          <button
            onClick={handleQuit}
            className="text-xs text-zinc-400 hover:text-zinc-200 transition-colors cursor-pointer"
          >
            Quit
          </button>
          <button
            onClick={handleOpenMain}
            className="text-xs text-zinc-400 hover:text-zinc-200 transition-colors cursor-pointer flex items-center gap-1"
          >
            <span>Full View</span>
            <span>↗</span>
          </button>
        </div>
      </div>
    </div>
  );
};

export default TrayPopoverView;
