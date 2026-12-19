import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Clipboard,
  PlusCircle,
  Play,
  FolderOpen,
  ExternalLink,
} from "lucide-react";
import { DownloadItem, EngineBootstrapProgress, SystemEngineStatus } from "../types";
import { OmnibolicLogo } from "./Logo";
import { PlatformIcon, detectPlatformFromUrl } from "./PlatformIcon";

interface HomeViewProps {
  onOpenAddModal: (initialUrl?: string) => void;
  recentItems: DownloadItem[];
  engineStatus: SystemEngineStatus | null;
  bootstrapProgress: EngineBootstrapProgress | null;
  isBootstrapping: boolean;
  onOpenFile: (path: string) => void;
  onShowInFinder: (path: string) => void;
  outputDirectory: string;
  onOpenFolder: (path: string) => void;
}

export const HomeView: React.FC<HomeViewProps> = ({
  onOpenAddModal,
  recentItems,
  engineStatus,
  bootstrapProgress,
  isBootstrapping,
  onOpenFile,
  onShowInFinder,
  outputDirectory,
  onOpenFolder,
}) => {
  const isWindows = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");
  const [quickUrl, setQuickUrl] = useState("");

  const handlePaste = async () => {
    try {
      const text = await invoke<string | null>("read_clipboard");
      if (text) {
        setQuickUrl(text.trim());
      }
    } catch {
      // Ignore
    }
  };

  const handleStart = (e: React.FormEvent) => {
    e.preventDefault();
    if (quickUrl.trim()) {
      onOpenAddModal(quickUrl.trim());
      setQuickUrl("");
    } else {
      onOpenAddModal();
    }
  };

  return (
    <div className="flex-1 flex flex-col h-full min-h-0 overflow-y-auto bg-zinc-950/40 text-zinc-100">
      <div
        className={`mx-auto w-full flex flex-col items-center ${
          isWindows ? "px-8 py-8 gap-7 max-w-none" : "max-w-3xl px-6 py-12 gap-10"
        }`}
      >
        {/* Hero Section */}
        <div className="flex flex-col items-center text-center gap-4">
          <div className="relative">
            <OmnibolicLogo size={isWindows ? 88 : 80} className="shadow-xl shadow-sky-500/15 rounded-[22px]" />
            <div className="absolute -bottom-1 -right-1 w-6 h-6 rounded-full bg-emerald-500 border-2 border-zinc-950 flex items-center justify-center text-white text-[10px] font-bold">
              ✓
            </div>
          </div>

          <div className="space-y-1.5">
            <h1 className="text-3xl font-extrabold tracking-tight text-zinc-100">
              Omnibolic
            </h1>
            <p className="text-sm text-zinc-400 max-w-md">
              High-performance media downloader with native browser profile cookie extraction and embedded reels support.
            </p>
          </div>
        </div>

        {/* Supported Platform Logos */}
        <div className="flex items-center justify-center gap-2.5 flex-wrap">
          {["youtube", "instagram", "twitter", "reddit", "tiktok"].map((p) => (
            <div
              key={p}
              className="flex items-center gap-1.5 px-2.5 py-1.5 rounded-xl bg-zinc-900/70 border border-zinc-800/80"
            >
              <PlatformIcon platform={p} size="xs" showLabel />
            </div>
          ))}
        </div>

        {/* Quick URL Input Bar */}
        <form onSubmit={handleStart} className="w-full">
          <div className="flex items-center gap-2 bg-zinc-900 border border-zinc-800 rounded-2xl p-2 shadow-xl focus-within:border-sky-500 transition-all">
            {quickUrl.trim().startsWith("http") && (
              <div className="pl-2 shrink-0">
                <PlatformIcon platform={detectPlatformFromUrl(quickUrl)} size="xs" />
              </div>
            )}
            <input
              type="text"
              placeholder="Paste Instagram story, highlight, YouTube, Reddit, or X link..."
              value={quickUrl}
              onChange={(e) => setQuickUrl(e.target.value)}
              className="flex-1 bg-transparent px-3 py-2 text-xs font-mono text-zinc-200 placeholder:text-zinc-600 focus:outline-none"
            />
            <button
              type="button"
              onClick={handlePaste}
              className="px-3 py-2 rounded-xl bg-zinc-800 hover:bg-zinc-700 text-zinc-300 text-xs font-medium flex items-center gap-1.5 transition-colors border border-zinc-700/50 cursor-pointer"
            >
              <Clipboard className="w-3.5 h-3.5" />
              <span>Paste</span>
            </button>
            <button
              type="submit"
              className="px-5 py-2 rounded-xl bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold flex items-center gap-1.5 shadow-sm transition-all cursor-pointer"
            >
              <PlusCircle className="w-4 h-4" />
              <span>{quickUrl.trim() ? "Configure & Download" : "New Download"}</span>
            </button>
          </div>
        </form>

        {/* Recent Completed Downloads */}
        {recentItems.length > 0 && (
          <div className="w-full space-y-3">
            <div className="flex items-center justify-between px-1">
              <span className="text-xs font-semibold text-zinc-400 uppercase tracking-wider">
                Recent Downloads
              </span>
              <button
                onClick={() => onOpenFolder(outputDirectory)}
                className="text-xs text-sky-400 hover:text-sky-300 flex items-center gap-1 transition-colors cursor-pointer"
              >
                <span>{isWindows ? "Show in Explorer" : "Show in Finder"}</span>
                <ExternalLink className="w-3 h-3" />
              </button>
            </div>

            <div className="space-y-2">
              {recentItems.slice(0, 4).map((item) => (
                <div
                  key={item.id}
                  className="bg-zinc-900/60 border border-zinc-800/80 rounded-xl p-3 flex items-center justify-between gap-3 hover:border-zinc-700/70 transition-all"
                >
                  <div className="flex items-center gap-3 min-w-0">
                    <PlatformIcon platform={item.platform} size="sm" />
                    <div className="min-w-0">
                      <h4 className="text-xs font-medium text-zinc-200 truncate">{item.title}</h4>
                      <div className="flex items-center gap-2 text-[10px] text-zinc-500">
                        <span className="uppercase">{item.file_type}</span>
                        {item.total_size && item.total_size !== "-" && (
                          <>
                            <span>•</span>
                            <span>{item.total_size}</span>
                          </>
                        )}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-2 shrink-0">
                    {item.output_path && (
                      <>
                        <button
                          onClick={() => onOpenFile(item.output_path!)}
                          title="Play / Open"
                          className="p-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-300 transition-colors cursor-pointer"
                        >
                          <Play className="w-3.5 h-3.5 fill-current" />
                        </button>
                        <button
                          onClick={() => onShowInFinder(item.output_path!)}
                          title={isWindows ? "Reveal in Explorer" : "Reveal in Finder"}
                          className="p-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-300 transition-colors cursor-pointer"
                        >
                          <FolderOpen className="w-3.5 h-3.5" />
                        </button>
                      </>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {/* First-Run Engine Bootstrap Progress */}
        {isBootstrapping && bootstrapProgress && (
          <div className="w-full bg-sky-950/30 border border-sky-800/40 rounded-xl p-3.5 space-y-2">
            <div className="flex items-center justify-between text-xs">
              <span className="font-semibold text-sky-300">
                Setting up isolated engines: {bootstrapProgress.message}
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

        {/* Engine Status Bar */}
        <div className="w-full bg-zinc-900/40 border border-zinc-800/60 rounded-xl p-3 flex items-center justify-between text-[11px] text-zinc-400">
          <div className="flex items-center gap-2 flex-wrap">
            <div className={`w-2 h-2 rounded-full ${engineStatus?.ytdlp_installed ? "bg-emerald-500" : "bg-rose-500"}`} />
            <span>
              yt-dlp: {engineStatus?.ytdlp_installed ? (engineStatus.ytdlp_version ? `v${engineStatus.ytdlp_version}` : "Active") : "Missing"}
            </span>
            <span className="text-zinc-600">•</span>
            <span>
              ffmpeg: {engineStatus?.ffmpeg_installed ? "Active" : "Missing"}
            </span>
            {engineStatus?.deno_installed !== undefined && (
              <>
                <span className="text-zinc-600">•</span>
                <span>
                  deno: {engineStatus.deno_installed ? "Active" : "Missing"}
                </span>
              </>
            )}
            {engineStatus?.gallery_dl_installed !== undefined && (
              <>
                <span className="text-zinc-600">•</span>
                <span>
                  gallery-dl: {engineStatus.gallery_dl_installed ? (engineStatus.gallery_dl_version ? `v${engineStatus.gallery_dl_version}` : "Active") : "Missing"}
                </span>
              </>
            )}
          </div>

          <div className="flex items-center gap-1.5 text-zinc-500">
            <span className="px-2 py-0.5 rounded bg-zinc-800/80 text-[10px] font-mono text-zinc-400">
              Native Decryption Active
            </span>
          </div>
        </div>
      </div>
    </div>
  );
};
