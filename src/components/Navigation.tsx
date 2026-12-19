import React from "react";
import { Download, Database, Settings, AlertCircle } from "lucide-react";
import { SystemEngineStatus } from "../types";

interface NavigationProps {
  currentTab: "downloads" | "matrix" | "settings";
  setCurrentTab: (tab: "downloads" | "matrix" | "settings") => void;
  activeCount: number;
  engineStatus: SystemEngineStatus | null;
}

export const Navigation: React.FC<NavigationProps> = ({
  currentTab,
  setCurrentTab,
  activeCount,
  engineStatus,
}) => {
  return (
    <header className="h-14 border-b border-zinc-800 bg-zinc-950/80 backdrop-blur px-5 flex items-center justify-between select-none">
      <div className="flex items-center gap-6">
        <div className="flex items-center gap-2.5">
          <div className="w-8 h-8 rounded-lg bg-zinc-900 border border-zinc-700/80 flex items-center justify-center font-bold text-sky-400 text-sm tracking-wide shadow-sm">
            Ω
          </div>
          <div className="flex flex-col">
            <span className="font-semibold text-sm tracking-tight text-zinc-100 flex items-center gap-2">
              Omnibolic
              <span className="text-[10px] uppercase font-mono px-1.5 py-0.5 rounded bg-zinc-800 text-zinc-400 border border-zinc-700/50">
                v0.1.0
              </span>
            </span>
          </div>
        </div>

        <nav className="flex items-center gap-1 bg-zinc-900/90 p-1 rounded-lg border border-zinc-800/80">
          <button
            onClick={() => setCurrentTab("downloads")}
            className={`px-3 py-1.5 rounded-md text-xs font-medium flex items-center gap-2 transition-colors ${
              currentTab === "downloads"
                ? "bg-zinc-800 text-zinc-100 shadow-sm"
                : "text-zinc-400 hover:text-zinc-200 hover:bg-zinc-800/50"
            }`}
          >
            <Download className="w-3.5 h-3.5" />
            Downloads
            {activeCount > 0 && (
              <span className="ml-1 px-1.5 py-0.2 rounded-full text-[10px] font-mono bg-sky-500/20 text-sky-400 border border-sky-500/30">
                {activeCount}
              </span>
            )}
          </button>

          <button
            onClick={() => setCurrentTab("matrix")}
            className={`px-3 py-1.5 rounded-md text-xs font-medium flex items-center gap-2 transition-colors ${
              currentTab === "matrix"
                ? "bg-zinc-800 text-zinc-100 shadow-sm"
                : "text-zinc-400 hover:text-zinc-200 hover:bg-zinc-800/50"
            }`}
          >
            <Database className="w-3.5 h-3.5" />
            Cookie Matrix
          </button>

          <button
            onClick={() => setCurrentTab("settings")}
            className={`px-3 py-1.5 rounded-md text-xs font-medium flex items-center gap-2 transition-colors ${
              currentTab === "settings"
                ? "bg-zinc-800 text-zinc-100 shadow-sm"
                : "text-zinc-400 hover:text-zinc-200 hover:bg-zinc-800/50"
            }`}
          >
            <Settings className="w-3.5 h-3.5" />
            Settings
          </button>
        </nav>
      </div>

      <div className="flex items-center gap-3">
        {engineStatus?.ytdlp_installed ? (
          <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-emerald-950/40 border border-emerald-900/60 text-emerald-400 text-xs">
            <span className="w-1.5 h-1.5 rounded-full bg-emerald-400 animate-pulse" />
            <span className="font-mono text-[11px]">
              Engine Active {engineStatus.ytdlp_version ? `(${engineStatus.ytdlp_version})` : ""}
            </span>
          </div>
        ) : (
          <div className="flex items-center gap-1.5 px-2.5 py-1 rounded-full bg-rose-950/40 border border-rose-900/60 text-rose-400 text-xs">
            <AlertCircle className="w-3.5 h-3.5" />
            <span className="text-[11px]">yt-dlp Missing</span>
          </div>
        )}
      </div>
    </header>
  );
};
