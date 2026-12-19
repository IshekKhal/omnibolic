import React from "react";
import {
  Download,
  FolderOpen,
  Plus,
} from "lucide-react";
import { DownloadItem } from "../types";
import { NavView } from "./Sidebar";
import { DownloadItemRow } from "./DownloadItem";

interface DownloadsListViewProps {
  currentView: NavView;
  items: DownloadItem[];
  onOpenAddModal: (initialUrl?: string) => void;
  onCancelDownload: (id: string) => Promise<void>;
  onClearCompleted: () => Promise<void>;
  onDeleteItem: (id: string) => Promise<void>;
  onOpenFile: (path: string) => void;
  onShowInFinder: (path: string) => void;
  outputDirectory: string;
  onOpenFolder: (path: string) => void;
}

export const DownloadsListView: React.FC<DownloadsListViewProps> = ({
  currentView,
  items,
  onOpenAddModal,
  onCancelDownload,
  onClearCompleted,
  onDeleteItem,
  onOpenFile,
  onShowInFinder,
  outputDirectory,
  onOpenFolder,
}) => {
  const filteredItems = items.filter((item) => {
    switch (currentView) {
      case "downloading":
        return item.status === "downloading";
      case "queued":
        return item.status === "queued";
      case "completed":
        return item.status === "completed";
      case "failed":
        return item.status === "error" || item.status === "cancelled";
      default:
        return true;
    }
  });

  const getTitle = () => {
    switch (currentView) {
      case "downloading":
        return "Downloading";
      case "queued":
        return "Queued Downloads";
      case "completed":
        return "Completed Downloads";
      case "failed":
        return "Failed Downloads";
      default:
        return "All Downloads";
    }
  };


  return (
    <div className="flex-1 flex flex-col h-full min-h-0 overflow-hidden bg-zinc-950/40 text-zinc-100">
      {/* Draggable macOS titlebar */}
      <div data-tauri-drag-region className="h-11 flex items-center justify-between px-6 shrink-0 border-b border-zinc-900 bg-zinc-950/30">
        <div className="flex items-center gap-2">
          <h2 className="text-xs font-semibold text-zinc-200 tracking-wide">
            {getTitle()}
          </h2>
          <span className="text-[10px] font-mono px-1.5 py-0.2 rounded-full bg-zinc-800 text-zinc-400">
            {filteredItems.length}
          </span>
        </div>

        <div className="flex items-center gap-2">
          {currentView === "completed" && filteredItems.length > 0 && (
            <button
              onClick={onClearCompleted}
              className="px-2.5 py-1 rounded-lg bg-zinc-900 hover:bg-zinc-800 text-zinc-400 hover:text-zinc-200 text-xs font-medium transition-colors cursor-pointer border border-zinc-800"
            >
              Clear Completed
            </button>
          )}

          <button
            onClick={() => onOpenFolder(outputDirectory)}
            title={typeof navigator !== "undefined" && navigator.userAgent.includes("Windows") ? "Open destination folder in Explorer" : "Open destination folder in Finder"}
            className="p-1.5 rounded-lg bg-zinc-900 hover:bg-zinc-800 text-zinc-400 hover:text-zinc-200 transition-colors cursor-pointer border border-zinc-800"
          >
            <FolderOpen className="w-3.5 h-3.5" />
          </button>

          <button
            onClick={() => onOpenAddModal()}
            className="px-3 py-1 rounded-lg bg-sky-600 hover:bg-sky-500 text-white text-xs font-semibold flex items-center gap-1.5 shadow-sm transition-all cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5" />
            <span>New Download</span>
          </button>
        </div>
      </div>

      {/* Downloads List */}
      <div className="flex-1 min-h-0 overflow-y-auto p-6">
        {filteredItems.length === 0 ? (
          <div className="h-full flex flex-col items-center justify-center text-center p-8 text-zinc-500 gap-3">
            <div className="w-12 h-12 rounded-2xl bg-zinc-900 border border-zinc-800 flex items-center justify-center text-zinc-600">
              <Download className="w-6 h-6" />
            </div>
            <div>
              <p className="text-sm font-medium text-zinc-300">No downloads in this view</p>
              <p className="text-xs text-zinc-500 mt-0.5">Click "New Download" to fetch media</p>
            </div>
            <button
              onClick={() => onOpenAddModal()}
              className="mt-2 px-4 py-2 rounded-xl bg-zinc-900 hover:bg-zinc-800 border border-zinc-800 text-sky-400 text-xs font-medium transition-colors cursor-pointer"
            >
              + New Download
            </button>
          </div>
        ) : (
          <div
            className={`space-y-3 mx-auto w-full ${
              typeof navigator !== "undefined" && navigator.userAgent.includes("Windows")
                ? "max-w-none"
                : "max-w-4xl"
            }`}
          >
            {filteredItems.map((item) => (
              <DownloadItemRow
                key={item.id}
                item={item}
                onOpenFile={onOpenFile}
                onShowInFinder={onShowInFinder}
                onCancelDownload={onCancelDownload}
                onDeleteItem={onDeleteItem}
                onOpenAddModal={onOpenAddModal}
              />
            ))}
          </div>
        )}
      </div>
    </div>
  );
};
