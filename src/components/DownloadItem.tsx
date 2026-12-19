import React from "react";
import {
  Play,
  FolderOpen,
  RotateCw,
  Trash2,
  Images,
} from "lucide-react";
import { DownloadItem } from "../types";
import { PlatformIcon } from "./PlatformIcon";

export interface DownloadItemRowProps {
  item: DownloadItem;
  onOpenFile: (path: string) => void;
  onShowInFinder: (path: string) => void;
  onCancelDownload: (id: string) => Promise<void>;
  onDeleteItem: (id: string) => Promise<void>;
  onOpenAddModal: (url: string) => void;
}

export const DownloadItemRow: React.FC<DownloadItemRowProps> = ({
  item,
  onOpenFile,
  onShowInFinder,
  onCancelDownload,
  onDeleteItem,
  onOpenAddModal,
}) => {
  const isGallery = Boolean(
    item.is_gallery ||
    (item.gallery_count && item.gallery_count > 1) ||
    (item.gallery_items && item.gallery_items.length > 0)
  );

  const galleryCount = item.gallery_count || item.gallery_items?.length || 0;
  const selectedCount = item.selected_indices?.length;

  return (
    <div className="bg-zinc-900/80 border border-zinc-800/90 rounded-2xl p-4 flex flex-col gap-3 hover:border-zinc-700/80 transition-all shadow-sm">
      {/* Header row */}
      <div className="flex items-start justify-between gap-3">
        <div className="flex items-start gap-3 min-w-0">
          <div className="flex items-center gap-1.5 shrink-0 mt-0.5">
            <PlatformIcon platform={item.platform} size="sm" />

            {isGallery && (
              <span className="px-2 py-0.5 rounded text-[10px] font-semibold border tracking-wider bg-purple-950/60 text-purple-300 border-purple-800/40 flex items-center gap-1">
                <Images className="w-3 h-3 text-purple-400" />
                <span>
                  Gallery • {selectedCount !== undefined && selectedCount !== galleryCount
                    ? `${selectedCount}/${galleryCount} Images`
                    : `${galleryCount || "Multi"} Images`}
                </span>
              </span>
            )}
          </div>

          <div className="min-w-0">
            <h4 className="text-xs font-semibold text-zinc-100 truncate" title={item.title}>
              {item.title}
            </h4>
            <div className="flex items-center gap-2 text-[10px] text-zinc-500 mt-0.5">
              <span className="font-mono text-zinc-400 uppercase">{item.file_type}</span>
              {item.resolution && <span>• {item.resolution}</span>}
              {item.total_size && item.total_size !== "-" && <span>• {item.total_size}</span>}
              <span>• {new Date(item.created_at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</span>
            </div>
          </div>
        </div>

        {/* Right actions */}
        <div className="flex items-center gap-1.5 shrink-0">
          {item.status === "completed" && item.output_path && (
            <>
              <button
                onClick={() => onOpenFile(item.output_path!)}
                title="Play / Open Media"
                className="px-2.5 py-1 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-200 text-xs font-medium flex items-center gap-1.5 transition-colors cursor-pointer border border-zinc-700/40"
              >
                <Play className="w-3 h-3 fill-current" />
                <span>Open</span>
              </button>
              <button
                onClick={() => onShowInFinder(item.output_path!)}
                title={typeof navigator !== "undefined" && navigator.userAgent.includes("Windows") ? "Show in Explorer" : "Show in Finder"}
                className="p-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-300 transition-colors cursor-pointer border border-zinc-700/40"
              >
                <FolderOpen className="w-3.5 h-3.5" />
              </button>
            </>
          )}

          {(item.status === "downloading" || item.status === "queued") && (
            <button
              onClick={() => onCancelDownload(item.id)}
              className="px-2.5 py-1 rounded-lg bg-rose-950/40 hover:bg-rose-950 text-rose-300 border border-rose-900/40 text-xs font-medium transition-colors cursor-pointer"
            >
              Cancel
            </button>
          )}

          {(item.status === "error" || item.status === "cancelled") && (
            <button
              onClick={() => onOpenAddModal(item.url)}
              title="Retry download"
              className="p-1.5 rounded-lg bg-zinc-800 hover:bg-zinc-700 text-zinc-300 transition-colors cursor-pointer"
            >
              <RotateCw className="w-3.5 h-3.5" />
            </button>
          )}

          <button
            onClick={() => onDeleteItem(item.id)}
            title="Remove from history"
            className="p-1.5 rounded-lg text-zinc-500 hover:text-rose-400 hover:bg-zinc-800 transition-colors cursor-pointer"
          >
            <Trash2 className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Gallery thumbnail preview strip if available */}
      {isGallery && item.gallery_items && item.gallery_items.length > 0 && (
        <div className="flex items-center gap-1.5 overflow-x-auto py-1 px-1 bg-zinc-950/40 rounded-xl border border-zinc-800/50">
          {item.gallery_items.slice(0, 8).map((gItem, idx) => (
            <div
              key={gItem.id || idx}
              className="relative w-12 h-12 rounded-lg overflow-hidden border border-zinc-800 shrink-0 bg-zinc-900"
              title={`Image ${idx + 1}`}
            >
              <img
                src={gItem.thumbnail || gItem.url}
                alt=""
                loading="lazy"
                decoding="async"
                className="w-full h-full object-cover"
                onError={(e) => {
                  (e.target as HTMLElement).style.display = "none";
                }}
              />
              <span className="absolute bottom-0 right-0 bg-black/70 text-[9px] font-mono px-1 text-zinc-300 rounded-tl">
                #{idx + 1}
              </span>
            </div>
          ))}
          {item.gallery_items.length > 8 && (
            <div className="w-12 h-12 rounded-lg bg-zinc-800/80 border border-zinc-700/60 flex items-center justify-center text-[11px] font-mono text-zinc-400 shrink-0">
              +{item.gallery_items.length - 8}
            </div>
          )}
        </div>
      )}

      {/* Progress bar (when active) */}
      {(item.status === "downloading" || item.status === "queued") && (
        <div className="space-y-1.5">
          <div className="h-1.5 w-full bg-zinc-800 rounded-full overflow-hidden">
            <div
              className={`h-full transition-all duration-200 rounded-full ${
                isGallery
                  ? "bg-gradient-to-r from-purple-500 via-pink-500 to-indigo-500"
                  : "bg-gradient-to-r from-sky-500 to-indigo-500"
              }`}
              style={{ width: `${Math.max(item.progress, 3)}%` }}
            />
          </div>
          <div className="flex items-center justify-between text-[11px] font-mono text-zinc-400">
            <div className="flex items-center gap-2">
              <span>{item.progress.toFixed(1)}%</span>
              {isGallery && (
                <span className="text-purple-300 font-sans text-[11px]">
                  • {item.batch_progress || (
                    galleryCount > 0
                      ? `Image ${Math.min(galleryCount, Math.max(1, Math.ceil((item.progress / 100) * galleryCount)))} of ${galleryCount}`
                      : "Batch downloading"
                  )}
                </span>
              )}
            </div>
            <span>
              {item.speed !== "-" ? `${item.speed}` : ""}
              {item.eta !== "-" ? ` • ETA: ${item.eta}` : ""}
            </span>
          </div>
        </div>
      )}

      {/* Error message */}
      {item.status === "error" && item.error_message && (
        <div className="text-[11px] font-mono text-rose-400 bg-rose-950/30 border border-rose-900/40 rounded-lg p-2.5 break-all">
          {item.error_message}
        </div>
      )}
    </div>
  );
};

export default DownloadItemRow;
