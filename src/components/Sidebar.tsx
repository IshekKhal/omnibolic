import React from "react";
import {
  Home,
  Download,
  Clock,
  CheckCircle2,
  XCircle,
  Database,
  Settings,
  FolderOpen,
} from "lucide-react";
import { OmnibolicLogo } from "./Logo";
import { SystemEngineStatus } from "../types";

export type NavView = "home" | "downloading" | "queued" | "completed" | "failed" | "matrix" | "settings";

interface SidebarProps {
  currentView: NavView;
  setCurrentView: (view: NavView) => void;
  downloadingCount: number;
  queuedCount: number;
  completedCount: number;
  failedCount: number;
  activeSessionsCount: number;
  engineStatus: SystemEngineStatus | null;
  outputDirectory: string;
  onOpenFolder: (path: string) => void;
}

export const Sidebar: React.FC<SidebarProps> = ({
  currentView,
  setCurrentView,
  downloadingCount,
  queuedCount,
  completedCount,
  failedCount,
  activeSessionsCount,
  engineStatus,
  outputDirectory,
  onOpenFolder,
}) => {
  const isWindows = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");

  return (
    <aside className="w-56 border-r border-zinc-800/80 bg-zinc-950 flex flex-col justify-between select-none shrink-0 h-full">
      <div className="flex-1 flex flex-col min-h-0">
        {/* macOS Traffic Lights spacer - leave left 80px clean for native close/minimize/zoom clicks */}
        {!isWindows ? (
          <div className="h-10 w-full shrink-0 flex items-center">
            <div className="w-20 h-full pointer-events-none" />
            <div data-tauri-drag-region className="flex-1 h-full" />
          </div>
        ) : (
          <div className="h-3 w-full shrink-0" />
        )}

        {/* Brand Header */}
        <div className="shrink-0 px-4 pb-4 pt-1 flex items-center justify-between border-b border-zinc-900">
          <div className="flex items-center gap-2.5">
            <OmnibolicLogo size={24} />
            <div className="flex flex-col">
              <span className="font-semibold text-xs tracking-tight text-zinc-100 flex items-center gap-1.5">
                Omnibolic
                <span className="text-[9px] font-mono px-1.5 py-0.2 rounded bg-sky-950 text-sky-400 border border-sky-800/40">
                  v1.0
                </span>
              </span>
              <div className="flex items-center gap-1.5 mt-0.5">
                <span
                  className={`w-1.5 h-1.5 rounded-full ${
                    engineStatus?.ytdlp_installed ? "bg-emerald-400" : "bg-rose-400"
                  }`}
                />
                <span className="text-[10px] text-zinc-500 font-medium">
                  {engineStatus?.ytdlp_installed ? "Engine Ready" : "Checking Path"}
                </span>
              </div>
            </div>
          </div>
        </div>

        {/* Navigation Sections */}
        <div className="flex-1 min-h-0 overflow-y-auto px-2.5 py-3 flex flex-col gap-4">
          {/* Quick Access */}
          <div className="flex flex-col gap-0.5">
            <button
              onClick={() => setCurrentView("home")}
              className={`w-full px-2.5 py-1.5 rounded-lg text-xs font-medium flex items-center justify-between transition-colors cursor-pointer ${
                currentView === "home"
                  ? "bg-zinc-800 text-zinc-100 font-semibold shadow-sm"
                  : "text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900"
              }`}
            >
              <div className="flex items-center gap-2">
                <Home className="w-3.5 h-3.5 text-sky-400" />
                <span>Home</span>
              </div>
            </button>
          </div>

          {/* Downloading Section */}
          <div className="flex flex-col gap-0.5">
            <span className="px-2 text-[10px] font-semibold text-zinc-500 uppercase tracking-wider">
              Downloading
            </span>

            <button
              onClick={() => setCurrentView("downloading")}
              className={`w-full px-2.5 py-1.5 rounded-lg text-xs font-medium flex items-center justify-between transition-colors cursor-pointer ${
                currentView === "downloading"
                  ? "bg-zinc-800 text-zinc-100 font-semibold shadow-sm"
                  : "text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900"
              }`}
            >
              <div className="flex items-center gap-2">
                <Download className="w-3.5 h-3.5 text-blue-400" />
                <span>Downloading</span>
              </div>
              {downloadingCount > 0 && (
                <span className="text-[10px] font-mono px-1.5 py-0.2 rounded-full bg-blue-500/20 text-blue-300 font-bold border border-blue-500/30">
                  {downloadingCount}
                </span>
              )}
            </button>

            <button
              onClick={() => setCurrentView("queued")}
              className={`w-full px-2.5 py-1.5 rounded-lg text-xs font-medium flex items-center justify-between transition-colors cursor-pointer ${
                currentView === "queued"
                  ? "bg-zinc-800 text-zinc-100 font-semibold shadow-sm"
                  : "text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900"
              }`}
            >
              <div className="flex items-center gap-2">
                <Clock className="w-3.5 h-3.5 text-amber-400" />
                <span>Queued</span>
              </div>
              {queuedCount > 0 && (
                <span className="text-[10px] font-mono px-1.5 py-0.2 rounded-full bg-amber-500/20 text-amber-300 font-bold border border-amber-500/30">
                  {queuedCount}
                </span>
              )}
            </button>
          </div>

          {/* History Section */}
          <div className="flex flex-col gap-0.5">
            <span className="px-2 text-[10px] font-semibold text-zinc-500 uppercase tracking-wider">
              History
            </span>

            <button
              onClick={() => setCurrentView("completed")}
              className={`w-full px-2.5 py-1.5 rounded-lg text-xs font-medium flex items-center justify-between transition-colors cursor-pointer ${
                currentView === "completed"
                  ? "bg-zinc-800 text-zinc-100 font-semibold shadow-sm"
                  : "text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900"
              }`}
            >
              <div className="flex items-center gap-2">
                <CheckCircle2 className="w-3.5 h-3.5 text-emerald-400" />
                <span>Completed</span>
              </div>
              {completedCount > 0 && (
                <span className="text-[10px] font-mono px-1.5 py-0.2 rounded-full bg-emerald-500/20 text-emerald-300 font-bold border border-emerald-500/30">
                  {completedCount}
                </span>
              )}
            </button>

            <button
              onClick={() => setCurrentView("failed")}
              className={`w-full px-2.5 py-1.5 rounded-lg text-xs font-medium flex items-center justify-between transition-colors cursor-pointer ${
                currentView === "failed"
                  ? "bg-zinc-800 text-zinc-100 font-semibold shadow-sm"
                  : "text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900"
              }`}
            >
              <div className="flex items-center gap-2">
                <XCircle className="w-3.5 h-3.5 text-rose-400" />
                <span>Failed</span>
              </div>
              {failedCount > 0 && (
                <span className="text-[10px] font-mono px-1.5 py-0.2 rounded-full bg-rose-500/20 text-rose-300 font-bold border border-rose-500/30">
                  {failedCount}
                </span>
              )}
            </button>
          </div>

          {/* Integrations Section */}
          <div className="flex flex-col gap-0.5">
            <span className="px-2 text-[10px] font-semibold text-zinc-500 uppercase tracking-wider">
              Integrations
            </span>

            <button
              onClick={() => setCurrentView("matrix")}
              className={`w-full px-2.5 py-1.5 rounded-lg text-xs font-medium flex items-center justify-between transition-colors cursor-pointer ${
                currentView === "matrix"
                  ? "bg-zinc-800 text-zinc-100 font-semibold shadow-sm"
                  : "text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900"
              }`}
            >
              <div className="flex items-center gap-2">
                <Database className="w-3.5 h-3.5 text-indigo-400" />
                <span>Cookie Matrix</span>
              </div>
              {activeSessionsCount > 0 && (
                <span className="text-[10px] font-mono px-1.5 py-0.2 rounded-full bg-indigo-500/20 text-indigo-300 font-bold border border-indigo-500/30">
                  {activeSessionsCount}
                </span>
              )}
            </button>
          </div>
        </div>
      </div>

      {/* Bottom Footer */}
      <div className="p-3 border-t border-zinc-900 flex flex-col gap-2">
        <button
          onClick={() => onOpenFolder(outputDirectory)}
          className="w-full px-2.5 py-1.5 rounded-lg text-xs text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900 flex items-center gap-2 transition-colors cursor-pointer"
          title={outputDirectory}
        >
          <FolderOpen className="w-3.5 h-3.5 text-zinc-500" />
          <span className="truncate">Open Folder</span>
        </button>

        <button
          onClick={() => setCurrentView("settings")}
          className={`w-full px-2.5 py-1.5 rounded-lg text-xs font-medium flex items-center justify-between transition-colors cursor-pointer ${
            currentView === "settings"
              ? "bg-zinc-800 text-zinc-100 font-semibold"
              : "text-zinc-400 hover:text-zinc-200 hover:bg-zinc-900"
          }`}
        >
          <div className="flex items-center gap-2">
            <Settings className="w-3.5 h-3.5 text-zinc-400" />
            <span>Preferences</span>
          </div>
          <span className="text-[10px] text-zinc-500 font-mono">{isWindows ? "Ctrl+," : "⌘,"}</span>
        </button>
      </div>
    </aside>
  );
};
