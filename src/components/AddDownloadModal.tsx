import React, { useState, useEffect } from "react";
import {
  X,
  Clipboard,
  Film,
  Music,
  ChevronDown,
  ChevronRight,
  FolderOpen,
  Sliders,
  Download,
  Clock,
  User,
  AlertCircle,
  Images,
  Check,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { AppSettings, DownloadOptions, MediaPreviewInfo } from "../types";
import { ToggleSwitch } from "./ToggleSwitch";
import { OmnibolicLogo } from "./Logo";
import { PlatformIcon, detectPlatformFromUrl } from "./PlatformIcon";

interface AddDownloadModalProps {
  isOpen: boolean;
  onClose: () => void;
  onStartDownload: (options: DownloadOptions) => Promise<void>;
  settings: AppSettings;
  initialUrl?: string;
}

export const AddDownloadModal: React.FC<AddDownloadModalProps> = ({
  isOpen,
  onClose,
  onStartDownload,
  settings,
  initialUrl,
}) => {
  const [url, setUrl] = useState("");
  const [isAnalyzing, setIsAnalyzing] = useState(false);
  const [previewInfo, setPreviewInfo] = useState<MediaPreviewInfo | null>(null);
  const [analysisError, setAnalysisError] = useState<string | null>(null);

  // Form State
  const [activeTab, setActiveTab] = useState<"video" | "audio" | "gallery">("video");
  const [fileType, setFileType] = useState("mp4");
  const [videoResolution, setVideoResolution] = useState("1080p");
  const [videoCodec, setVideoCodec] = useState("h264");
  const [audioCodec, setAudioCodec] = useState("aac");

  // Gallery State
  const [galleryFormat, setGalleryFormat] = useState("original");
  const [selectedIndices, setSelectedIndices] = useState<number[]>([]);

  // Subtitles & Advanced
  const [downloadSubtitles, setDownloadSubtitles] = useState(false);
  const [subtitleLanguage, setSubtitleLanguage] = useState("en");
  const [embedSubtitles, setEmbedSubtitles] = useState(true);
  const [subtitleFormat, setSubtitleFormat] = useState("srt");
  const [downloadThumbnail, setDownloadThumbnail] = useState(false);
  const [embedThumbnail, setEmbedThumbnail] = useState(false);
  const [embedMetadata, setEmbedMetadata] = useState(true);
  const [splitChapters, setSplitChapters] = useState(false);
  const [sponsorBlock, setSponsorBlock] = useState(false);
  const [customFilename, setCustomFilename] = useState("");
  const [additionalArgs, setAdditionalArgs] = useState("");
  const [customSaveFolder, setCustomSaveFolder] = useState<string | null>(null);

  const [showAdvanced, setShowAdvanced] = useState(false);
  const [isSubmitting, setIsSubmitting] = useState(false);

  const isGallery = Boolean(
    previewInfo?.is_gallery === true ||
    (previewInfo?.gallery_count ?? 0) > 0 ||
    (previewInfo?.gallery_items && previewInfo.gallery_items.length > 0)
  );

  const totalGalleryItems = previewInfo?.gallery_items?.length || previewInfo?.gallery_count || 0;

  // Initialize from settings defaults when modal opens
  useEffect(() => {
    if (isOpen) {
      setFileType(settings.default_file_type || "mp4");
      setVideoResolution(settings.default_video_resolution || "1080p");
      setVideoCodec(settings.default_video_codec || "h264");
      setAudioCodec(settings.default_audio_codec || "aac");
      setDownloadThumbnail(settings.download_thumbnails);
      setEmbedThumbnail(settings.embed_thumbnail);
      setEmbedMetadata(settings.embed_metadata);
      setSponsorBlock(settings.sponsor_block);
      setCustomSaveFolder(settings.output_directory);

      if (initialUrl && initialUrl.trim()) {
        setUrl(initialUrl.trim());
        triggerPreviewFetch(initialUrl.trim());
      } else {
        readClipboardUrl();
      }
    } else {
      setUrl("");
      setPreviewInfo(null);
      setAnalysisError(null);
      setSelectedIndices([]);
      setGalleryFormat("original");
      setActiveTab("video");
    }
  }, [isOpen, initialUrl]);

  const readClipboardUrl = async () => {
    try {
      const text = await invoke<string | null>("read_clipboard");
      if (text && (text.startsWith("http://") || text.startsWith("https://"))) {
        setUrl(text.trim());
        triggerPreviewFetch(text.trim());
      }
    } catch {
      // Ignore clipboard read failures
    }
  };

  const handlePaste = async () => {
    try {
      const text = await invoke<string | null>("read_clipboard");
      if (text) {
        setUrl(text.trim());
        triggerPreviewFetch(text.trim());
      }
    } catch {
      // Ignore
    }
  };

  const triggerPreviewFetch = async (targetUrl: string) => {
    if (!targetUrl || (!targetUrl.startsWith("http://") && !targetUrl.startsWith("https://"))) {
      return;
    }
    setIsAnalyzing(true);
    setAnalysisError(null);
    try {
      const info = await invoke<MediaPreviewInfo>("fetch_media_preview", { url: targetUrl });
      setPreviewInfo(info);
      const isGal = Boolean(
        info.is_gallery === true ||
        (info.gallery_count ?? 0) > 0 ||
        (info.gallery_items && info.gallery_items.length > 0)
      );
      if (isGal) {
        setActiveTab("gallery");
        const count = info.gallery_items?.length || info.gallery_count || 0;
        setSelectedIndices(Array.from({ length: count }, (_, i) => i));
      } else {
        if (activeTab === "gallery") {
          setActiveTab("video");
          setFileType("mp4");
        }
      }
    } catch (err: unknown) {
      setAnalysisError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsAnalyzing(false);
    }
  };

  const handleChooseFolder = async () => {
    try {
      const chosen = await invoke<string | null>("choose_folder");
      if (chosen) {
        setCustomSaveFolder(chosen);
      }
    } catch (err) {
      console.error("Choose folder error:", err);
    }
  };

  const handleSelectAll = () => {
    setSelectedIndices(Array.from({ length: totalGalleryItems }, (_, i) => i));
  };

  const handleDeselectAll = () => {
    setSelectedIndices([]);
  };

  const handleToggleIndex = (idx: number) => {
    setSelectedIndices((prev) =>
      prev.includes(idx) ? prev.filter((i) => i !== idx) : [...prev, idx].sort((a, b) => a - b)
    );
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!url.trim()) return;

    setIsSubmitting(true);
    try {
      const options: DownloadOptions = {
        url: url.trim(),
        file_type: activeTab === "gallery" ? galleryFormat : fileType,
        video_resolution: videoResolution,
        video_codec: videoCodec,
        audio_codec: audioCodec,
        download_subtitles: downloadSubtitles,
        subtitle_language: subtitleLanguage.trim() || null,
        embed_subtitles: embedSubtitles,
        subtitle_format: subtitleFormat,
        download_thumbnail: downloadThumbnail,
        embed_thumbnail: embedThumbnail,
        embed_metadata: embedMetadata,
        split_chapters: splitChapters,
        sponsor_block: sponsorBlock,
        custom_filename: customFilename.trim() ? customFilename.trim() : null,
        additional_arguments: additionalArgs.trim() ? additionalArgs.trim() : null,
        custom_save_folder: customSaveFolder || null,
        selected_indices: activeTab === "gallery" && selectedIndices.length > 0 ? selectedIndices : undefined,
        gallery_format: activeTab === "gallery" ? galleryFormat : undefined,
        expected_count: totalGalleryItems > 0 ? totalGalleryItems : undefined,
      };

      await onStartDownload(options);
      onClose();
    } catch (err) {
      console.error("Download start failed:", err);
      setAnalysisError(err instanceof Error ? err.message : String(err));
    } finally {
      setIsSubmitting(false);
    }
  };

  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-sm animate-fade-in">
      <div
        className={`w-full bg-zinc-900 border border-zinc-700/60 rounded-2xl shadow-2xl flex flex-col max-h-[90vh] overflow-hidden text-zinc-100 ${
          typeof navigator !== "undefined" && navigator.userAgent.includes("Windows")
            ? "max-w-3xl"
            : "max-w-2xl"
        }`}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="shrink-0 flex items-center justify-between px-6 py-4 border-b border-zinc-800 bg-zinc-950/50">
          <div className="flex items-center gap-2.5">
            <OmnibolicLogo size={32} className="rounded-lg shadow-sm" />
            <div>
              <h2 className="text-sm font-semibold text-zinc-100">Add New Download</h2>
              <p className="text-[11px] text-zinc-400">Configure format, quality, and extraction rules</p>
            </div>
          </div>
          <button
            onClick={onClose}
            className="w-7 h-7 rounded-lg flex items-center justify-center text-zinc-400 hover:text-zinc-100 hover:bg-zinc-800 transition-colors cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {/* Content Body */}
        <form onSubmit={handleSubmit} className="flex-1 min-h-0 overflow-y-auto p-6 space-y-6">
          {/* URL Input Section */}
          <div className="space-y-2">
            <label className="text-xs font-semibold text-zinc-300">
              Media / Post / Story URL
            </label>
            <div className="flex items-center gap-2">
              <div className="relative flex-1 flex items-center bg-zinc-950 border border-zinc-800 rounded-xl focus-within:border-sky-500 transition-colors">
                {url.trim().startsWith("http") && (
                  <div className="pl-3 shrink-0">
                    <PlatformIcon platform={detectPlatformFromUrl(url)} size="xs" />
                  </div>
                )}
                <input
                  type="text"
                  required
                  placeholder="https://instagram.com/..., https://youtu.be/..., https://x.com/..."
                  value={url}
                  onChange={(e) => {
                    setUrl(e.target.value);
                    if (e.target.value.startsWith("http")) {
                      triggerPreviewFetch(e.target.value);
                    }
                  }}
                  className="w-full bg-transparent px-3.5 py-2.5 text-xs font-mono text-zinc-200 placeholder:text-zinc-600 focus:outline-none"
                />
              </div>
              <button
                type="button"
                onClick={handlePaste}
                title="Paste from clipboard"
                className="px-3 py-2.5 rounded-xl bg-zinc-800 hover:bg-zinc-700 text-zinc-300 text-xs font-medium flex items-center gap-1.5 transition-colors border border-zinc-700/50 cursor-pointer"
              >
                <Clipboard className="w-3.5 h-3.5" />
                <span>Paste</span>
              </button>
            </div>

            {/* Preview Banner */}
            {isAnalyzing && (
              <div className="flex items-center gap-2 text-xs text-sky-400 bg-sky-950/20 border border-sky-800/30 rounded-xl p-3">
                <div className="w-3.5 h-3.5 border-2 border-sky-400 border-t-transparent rounded-full animate-spin" />
                <span>Inspecting media metadata...</span>
              </div>
            )}

            {analysisError && (
              <div className="flex items-start gap-2 text-xs text-rose-400 bg-rose-950/20 border border-rose-900/30 rounded-xl p-3">
                <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
                <span>{analysisError}</span>
              </div>
            )}

            {previewInfo && !isAnalyzing && (
              <div className="flex gap-3 bg-zinc-950 border border-zinc-800 rounded-xl p-3.5 items-center">
                {previewInfo.thumbnail || (previewInfo.gallery_items && previewInfo.gallery_items[0]?.thumbnail) ? (
                  <img
                    src={previewInfo.thumbnail || previewInfo.gallery_items?.[0]?.thumbnail || previewInfo.gallery_items?.[0]?.url}
                    alt={previewInfo.title}
                    loading="lazy"
                    decoding="async"
                    className="w-20 h-14 object-cover rounded-lg bg-zinc-800 shrink-0 border border-zinc-700/40"
                  />
                ) : (
                  <div className="w-20 h-14 bg-zinc-800 rounded-lg flex items-center justify-center shrink-0 text-zinc-500">
                    {isGallery ? <Images className="w-6 h-6 text-purple-400" /> : <Film className="w-6 h-6" />}
                  </div>
                )}
                <div className="flex-1 min-w-0">
                  <div className="flex items-center gap-2 min-w-0">
                    <PlatformIcon platform={detectPlatformFromUrl(previewInfo.url)} size="xs" />
                    <h4 className="text-xs font-medium text-zinc-100 truncate">{previewInfo.title}</h4>
                  </div>
                  <div className="flex items-center gap-3 text-[11px] text-zinc-400 mt-1 flex-wrap">
                    {isGallery && (
                      <span className="px-2 py-0.5 rounded text-[10px] font-semibold border bg-gradient-to-r from-purple-950/80 to-pink-950/80 border-purple-700/50 text-purple-300 flex items-center gap-1.5 shadow-sm">
                        <Images className="w-3.5 h-3.5 text-purple-400" />
                        <span>{totalGalleryItems === 1 ? "Photo • 1 Image" : `Gallery / Carousel • ${totalGalleryItems} Images`}</span>
                      </span>
                    )}
                    {previewInfo.uploader && (
                      <span className="flex items-center gap-1">
                        <User className="w-3 h-3 text-zinc-500" />
                        {previewInfo.uploader}
                      </span>
                    )}
                    {previewInfo.duration && (
                      <span className="flex items-center gap-1">
                        <Clock className="w-3 h-3 text-zinc-500" />
                        {previewInfo.duration}
                      </span>
                    )}
                  </div>
                </div>
              </div>
            )}
          </div>

          {/* Mode Switcher */}
          <div className="space-y-3">
            <div className="flex rounded-xl bg-zinc-950 p-1 border border-zinc-800">
              <button
                type="button"
                onClick={() => setActiveTab("gallery")}
                className={`flex-1 flex items-center justify-center gap-2 py-2 rounded-lg text-xs font-semibold transition-all cursor-pointer ${
                  activeTab === "gallery"
                    ? "bg-purple-600 text-white shadow-sm"
                    : "text-zinc-400 hover:text-zinc-200"
                }`}
              >
                <Images className="w-3.5 h-3.5" />
                <span>Photo / Gallery {totalGalleryItems > 0 ? `(${selectedIndices.length}/${totalGalleryItems})` : ""}</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setActiveTab("video");
                  setFileType("mp4");
                }}
                className={`flex-1 flex items-center justify-center gap-2 py-2 rounded-lg text-xs font-semibold transition-all cursor-pointer ${
                  activeTab === "video"
                    ? "bg-sky-600 text-white shadow-sm"
                    : "text-zinc-400 hover:text-zinc-200"
                }`}
              >
                <Film className="w-3.5 h-3.5" />
                <span>Video (Visual + Audio)</span>
              </button>
              <button
                type="button"
                onClick={() => {
                  setActiveTab("audio");
                  setFileType("mp3");
                }}
                className={`flex-1 flex items-center justify-center gap-2 py-2 rounded-lg text-xs font-semibold transition-all cursor-pointer ${
                  activeTab === "audio"
                    ? "bg-sky-600 text-white shadow-sm"
                    : "text-zinc-400 hover:text-zinc-200"
                }`}
              >
                <Music className="w-3.5 h-3.5" />
                <span>Audio Only (Music / Speech)</span>
              </button>
            </div>

            {/* Gallery View Section */}
            {activeTab === "gallery" && (
              <div className="space-y-4 pt-1">
                {totalGalleryItems > 0 ? (
                  /* Carousel thumbnail preview grid */
                  <div className="space-y-2">
                    <div className="flex items-center justify-between">
                      <div className="flex items-center gap-2">
                        <label className="text-[11px] font-semibold text-zinc-400 uppercase tracking-wider block">
                          Select Gallery Images
                        </label>
                        <span className="text-[10px] font-mono px-2 py-0.5 rounded-full bg-purple-950/60 border border-purple-800/40 text-purple-300">
                          {selectedIndices.length} of {totalGalleryItems} selected
                        </span>
                      </div>
                      <div className="flex items-center gap-2">
                        <button
                          type="button"
                          onClick={handleSelectAll}
                          className="text-[11px] text-sky-400 hover:text-sky-300 transition-colors cursor-pointer font-medium"
                        >
                          Select All
                        </button>
                        <span className="text-zinc-600">•</span>
                        <button
                          type="button"
                          onClick={handleDeselectAll}
                          className="text-[11px] text-zinc-400 hover:text-zinc-300 transition-colors cursor-pointer font-medium"
                        >
                          Deselect All
                        </button>
                      </div>
                    </div>

                    {/* Thumbnail grid */}
                    <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-2.5 max-h-64 overflow-y-auto p-2.5 bg-zinc-950 rounded-xl border border-zinc-800">
                      {Array.from({ length: totalGalleryItems }).map((_, idx) => {
                        const itemData = previewInfo?.gallery_items?.[idx];
                        const isSelected = selectedIndices.includes(idx);
                        const thumbUrl = itemData?.thumbnail || itemData?.url;

                        return (
                          <div
                            key={itemData?.id || idx}
                            onClick={() => handleToggleIndex(idx)}
                            className={`group relative rounded-xl border overflow-hidden cursor-pointer transition-all aspect-square flex flex-col justify-between p-2 select-none ${
                              isSelected
                                ? "border-purple-500 bg-purple-950/20 ring-2 ring-purple-500/30"
                                : "border-zinc-800/80 bg-zinc-900/60 opacity-60 hover:opacity-90"
                            }`}
                          >
                            {thumbUrl ? (
                              <img
                                src={thumbUrl}
                                alt={`Item ${idx + 1}`}
                                loading="lazy"
                                decoding="async"
                                className="absolute inset-0 w-full h-full object-cover transition-transform duration-200 group-hover:scale-105"
                                onError={(e) => {
                                  (e.target as HTMLElement).style.display = "none";
                                }}
                              />
                            ) : (
                              <div className="absolute inset-0 flex items-center justify-center bg-zinc-900 text-zinc-600">
                                <Images className="w-8 h-8" />
                              </div>
                            )}

                            {/* Gradient shade on top and bottom */}
                            <div className="absolute inset-0 bg-gradient-to-t from-black/80 via-transparent to-black/60 pointer-events-none" />

                            {/* Top selection checkmark and item number */}
                            <div className="relative z-10 flex items-center justify-between w-full">
                              <div
                                className={`w-5 h-5 rounded-md flex items-center justify-center text-xs font-bold transition-all shadow-sm ${
                                  isSelected
                                    ? "bg-purple-600 text-white border border-purple-400"
                                    : "bg-zinc-900/80 border border-zinc-600 text-transparent"
                                }`}
                              >
                                <Check className="w-3.5 h-3.5 stroke-[3]" />
                              </div>
                              <span className="text-[10px] font-mono px-1.5 py-0.5 rounded bg-black/70 text-zinc-200 border border-zinc-700/50">
                                #{idx + 1}
                              </span>
                            </div>

                            {/* Bottom info */}
                            <div className="relative z-10 text-[10px] text-zinc-300 font-mono flex items-center justify-between">
                              {itemData?.width && itemData?.height ? (
                                <span>{itemData.width}x{itemData.height}</span>
                              ) : (
                                <span>Image</span>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                ) : (
                  <div className="bg-purple-950/20 border border-purple-800/40 rounded-xl p-4 flex flex-col gap-1.5">
                    <div className="flex items-center gap-2 text-purple-300 font-semibold text-xs">
                      <Images className="w-4 h-4 text-purple-400" />
                      <span>Photo & Gallery Extraction Mode</span>
                    </div>
                    <p className="text-[11px] text-zinc-400 leading-relaxed">
                      Omnibolic will extract all high-resolution photos, slides, and image assets from this post using your active browser session cookies and convert them to your target format below.
                    </p>
                  </div>
                )}

                {/* Target Format Options */}
                <div>
                  <label className="text-[11px] font-semibold text-zinc-400 uppercase tracking-wider block mb-1.5">
                    Target Format Options
                  </label>
                  <div className="grid grid-cols-4 gap-2">
                    {[
                      { id: "original", label: "Original", desc: "Native Source Format" },
                      { id: "jpg", label: "JPG", desc: "Universal Photo" },
                      { id: "png", label: "PNG", desc: "Lossless Crisp" },
                      { id: "webp", label: "WebP", desc: "Modern Compact" },
                    ].map((fmt) => (
                      <button
                        key={fmt.id}
                        type="button"
                        onClick={() => setGalleryFormat(fmt.id)}
                        className={`p-2.5 rounded-xl border text-left transition-all cursor-pointer ${
                          galleryFormat === fmt.id
                            ? "bg-purple-500/15 border-purple-500 text-purple-200 ring-1 ring-purple-500/30"
                            : "bg-zinc-950 border-zinc-800 hover:border-zinc-700 text-zinc-300"
                        }`}
                      >
                        <div className="text-xs font-semibold">{fmt.label}</div>
                        <div className="text-[10px] text-zinc-500">{fmt.desc}</div>
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {activeTab !== "gallery" && (
              <>
                {/* Container Format Selection */}
                <div>
                  <label className="text-[11px] font-semibold text-zinc-400 uppercase tracking-wider block mb-1.5">
                    Output Container
                  </label>
                  <div className="grid grid-cols-4 gap-2">
                    {activeTab === "video" ? (
                      <>
                        {[
                          { id: "mp4", label: "MP4", desc: "Universal" },
                          { id: "mkv", label: "MKV", desc: "Multi-track" },
                          { id: "webm", label: "WebM", desc: "Web Media" },
                          { id: "mov", label: "MOV", desc: "QuickTime" },
                        ].map((fmt) => (
                          <button
                            key={fmt.id}
                            type="button"
                            onClick={() => setFileType(fmt.id)}
                            className={`p-2.5 rounded-xl border text-left transition-all cursor-pointer ${
                              fileType === fmt.id
                                ? "bg-sky-500/15 border-sky-500 text-sky-200"
                                : "bg-zinc-950 border-zinc-800 hover:border-zinc-700 text-zinc-300"
                            }`}
                          >
                            <div className="text-xs font-semibold">{fmt.label}</div>
                            <div className="text-[10px] text-zinc-500">{fmt.desc}</div>
                          </button>
                        ))}
                      </>
                    ) : (
                      <>
                        {[
                          { id: "mp3", label: "MP3", desc: "Standard (320k)" },
                          { id: "m4a", label: "M4A", desc: "Apple AAC" },
                          { id: "flac", label: "FLAC", desc: "Lossless" },
                          { id: "opus", label: "Opus", desc: "High Fidelity" },
                          { id: "wav", label: "WAV", desc: "Uncompressed" },
                        ].map((fmt) => (
                          <button
                            key={fmt.id}
                            type="button"
                            onClick={() => setFileType(fmt.id)}
                            className={`p-2.5 rounded-xl border text-left transition-all cursor-pointer ${
                              fileType === fmt.id
                                ? "bg-sky-500/15 border-sky-500 text-sky-200"
                                : "bg-zinc-950 border-zinc-800 hover:border-zinc-700 text-zinc-300"
                            }`}
                          >
                            <div className="text-xs font-semibold">{fmt.label}</div>
                            <div className="text-[10px] text-zinc-500">{fmt.desc}</div>
                          </button>
                        ))}
                      </>
                    )}
                  </div>
                </div>

                {/* Video Resolution & Codec Selection (if Video) */}
                {activeTab === "video" && (
                  <div className="space-y-3 pt-1">
                    <div>
                      <label className="text-[11px] font-semibold text-zinc-400 uppercase tracking-wider block mb-1.5">
                        Resolution Cap
                      </label>
                      <div className="grid grid-cols-4 gap-2">
                        {[
                          { id: "best", label: "Best", sub: "Max Available" },
                          { id: "2160p", label: "4K 2160p", sub: "Ultra HD" },
                          { id: "1440p", label: "1440p", sub: "2K QHD" },
                          { id: "1080p", label: "1080p", sub: "Full HD" },
                          { id: "720p", label: "720p", sub: "Standard HD" },
                          { id: "480p", label: "480p", sub: "Mobile" },
                        ].map((res) => (
                          <button
                            key={res.id}
                            type="button"
                            onClick={() => setVideoResolution(res.id)}
                            className={`p-2 rounded-xl border text-left transition-all cursor-pointer ${
                              videoResolution === res.id
                                ? "bg-sky-500/15 border-sky-500 text-sky-200"
                                : "bg-zinc-950 border-zinc-800 hover:border-zinc-700 text-zinc-300"
                            }`}
                          >
                            <div className="text-xs font-semibold">{res.label}</div>
                            <div className="text-[10px] text-zinc-500">{res.sub}</div>
                          </button>
                        ))}
                      </div>
                    </div>

                    <div className="grid grid-cols-2 gap-3">
                      <div>
                        <label className="text-[11px] font-semibold text-zinc-400 uppercase tracking-wider block mb-1.5">
                          Video Codec Priority
                        </label>
                        <div className="grid grid-cols-5 gap-1.5">
                          {[
                            { id: "h264", label: "H.264" },
                            { id: "vp9", label: "VP9" },
                            { id: "av1", label: "AV1" },
                            { id: "hevc", label: "HEVC" },
                            { id: "any", label: "Auto" },
                          ].map((c) => (
                            <button
                              key={c.id}
                              type="button"
                              onClick={() => setVideoCodec(c.id)}
                              className={`py-1.5 px-2 rounded-lg border text-center text-xs font-medium transition-all cursor-pointer ${
                                videoCodec === c.id
                                  ? "bg-sky-600 border-sky-500 text-white"
                                  : "bg-zinc-950 border-zinc-800 text-zinc-400 hover:text-zinc-200"
                              }`}
                            >
                              {c.label}
                            </button>
                          ))}
                        </div>
                      </div>

                      <div>
                        <label className="text-[11px] font-semibold text-zinc-400 uppercase tracking-wider block mb-1.5">
                          Audio Codec
                        </label>
                        <div className="grid grid-cols-5 gap-1.5">
                          {[
                            { id: "aac", label: "AAC" },
                            { id: "mp3", label: "MP3" },
                            { id: "opus", label: "Opus" },
                            { id: "flac", label: "FLAC" },
                            { id: "any", label: "Auto" },
                          ].map((a) => (
                            <button
                              key={a.id}
                              type="button"
                              onClick={() => setAudioCodec(a.id)}
                              className={`py-1.5 px-2 rounded-lg border text-center text-xs font-medium transition-all cursor-pointer ${
                                audioCodec === a.id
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
                )}
              </>
            )}
          </div>

          {/* Destination Folder */}
          <div className="space-y-1.5 pt-1">
            <label className="text-xs font-semibold text-zinc-300">
              Save Destination
            </label>
            <div className="flex items-center gap-2">
              <input
                type="text"
                readOnly
                value={customSaveFolder || settings.output_directory}
                className="flex-1 bg-zinc-950 border border-zinc-800 rounded-xl px-3.5 py-2 text-xs font-mono text-zinc-300"
              />
              <button
                type="button"
                onClick={handleChooseFolder}
                className="px-3.5 py-2 rounded-xl bg-zinc-800 hover:bg-zinc-700 text-zinc-200 text-xs font-medium flex items-center gap-1.5 transition-colors border border-zinc-700/50 cursor-pointer"
              >
                <FolderOpen className="w-3.5 h-3.5" />
                <span>Browse...</span>
              </button>
            </div>
          </div>

          {/* Advanced Options Accordion */}
          <div className="border border-zinc-800 rounded-xl overflow-hidden">
            <button
              type="button"
              onClick={() => setShowAdvanced(!showAdvanced)}
              className="w-full flex items-center justify-between p-3.5 bg-zinc-950/60 hover:bg-zinc-950 text-left transition-colors cursor-pointer"
            >
              <div className="flex items-center gap-2">
                <Sliders className="w-4 h-4 text-sky-400" />
                <span className="text-xs font-semibold text-zinc-200">
                  Advanced Extraction Options (SponsorBlock, Subtitles, Chapters)
                </span>
              </div>
              {showAdvanced ? (
                <ChevronDown className="w-4 h-4 text-zinc-400" />
              ) : (
                <ChevronRight className="w-4 h-4 text-zinc-400" />
              )}
            </button>

            {showAdvanced && (
              <div className="p-4 space-y-4 bg-zinc-950/30 border-t border-zinc-800 text-xs">
                {/* SponsorBlock Toggle */}
                <div className="flex items-center justify-between gap-6 py-1">
                  <div className="space-y-0.5 max-w-sm pr-4 min-w-0 flex-1">
                    <div className="font-medium text-zinc-200">SponsorBlock Removal</div>
                    <div className="text-[11px] text-zinc-500 leading-relaxed">
                      Skip sponsored integrations, intros, and non-music segments automatically
                    </div>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={sponsorBlock}
                      onChange={setSponsorBlock}
                    />
                  </div>
                </div>

                {/* Subtitles */}
                <div className="space-y-3 pt-3 border-t border-zinc-800/60">
                  <div className="flex items-center justify-between gap-6 py-1">
                    <div className="space-y-0.5 max-w-sm pr-4 min-w-0 flex-1">
                      <div className="font-medium text-zinc-200">Download Subtitles</div>
                      <div className="text-[11px] text-zinc-500 leading-relaxed">
                        Extract subtitles and closed captions
                      </div>
                    </div>
                    <div className="shrink-0">
                      <ToggleSwitch
                        checked={downloadSubtitles}
                        onChange={setDownloadSubtitles}
                      />
                    </div>
                  </div>

                  {downloadSubtitles && (
                    <div className="grid grid-cols-2 gap-4 pl-1 pt-1">
                      <div>
                        <label className="text-[10px] text-zinc-400 block mb-1">
                          Language Code (e.g. en, es, hi)
                        </label>
                        <input
                          type="text"
                          value={subtitleLanguage}
                          onChange={(e) => setSubtitleLanguage(e.target.value)}
                          className="w-full bg-zinc-900 border border-zinc-800 rounded-lg px-2.5 py-1.5 text-xs text-zinc-200"
                        />
                      </div>
                      <div className="flex items-center justify-between gap-3 pt-3">
                        <div className="flex items-center gap-2">
                          <span className="text-[11px] text-zinc-300">Embed in video</span>
                          <ToggleSwitch
                            checked={embedSubtitles}
                            onChange={setEmbedSubtitles}
                          />
                        </div>
                        <select
                          value={subtitleFormat}
                          onChange={(e) => setSubtitleFormat(e.target.value)}
                          className="bg-zinc-900 border border-zinc-800 rounded px-2 py-1 text-xs text-zinc-300 cursor-pointer"
                        >
                          <option value="srt">SRT</option>
                          <option value="vtt">VTT</option>
                        </select>
                      </div>
                    </div>
                  )}
                </div>

                {/* Split Chapters */}
                <div className="flex items-center justify-between gap-6 py-1 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-0.5 max-w-sm pr-4 min-w-0 flex-1">
                    <div className="font-medium text-zinc-200">Split by Chapters</div>
                    <div className="text-[11px] text-zinc-500 leading-relaxed">
                      Splits multi-chapter videos into individual track files
                    </div>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={splitChapters}
                      onChange={setSplitChapters}
                    />
                  </div>
                </div>

                {/* Standalone Thumbnail Image Clutter Suppression */}
                <div className="flex items-center justify-between gap-6 py-1 pt-3 border-t border-zinc-800/60">
                  <div className="space-y-0.5 max-w-sm pr-4 min-w-0 flex-1">
                    <div className="font-medium text-zinc-200">Save Separate Thumbnail (.jpg)</div>
                    <div className="text-[11px] text-zinc-500 leading-relaxed">
                      Keep disabled to avoid folder clutter with standalone image files
                    </div>
                  </div>
                  <div className="shrink-0">
                    <ToggleSwitch
                      checked={downloadThumbnail}
                      onChange={setDownloadThumbnail}
                    />
                  </div>
                </div>

                {/* Custom Filename */}
                <div className="pt-2 border-t border-zinc-800/60 space-y-1">
                  <label className="text-[11px] font-medium text-zinc-300">
                    Custom Output Filename (Optional)
                  </label>
                  <input
                    type="text"
                    placeholder="Leave blank for original media title"
                    value={customFilename}
                    onChange={(e) => setCustomFilename(e.target.value)}
                    className="w-full bg-zinc-900 border border-zinc-800 rounded-lg px-3 py-2 text-xs text-zinc-200 placeholder:text-zinc-600"
                  />
                </div>

                {/* Additional CLI args */}
                <div className="pt-2 border-t border-zinc-800/60 space-y-1">
                  <label className="text-[11px] font-medium text-zinc-300">
                    Additional yt-dlp Flags
                  </label>
                  <input
                    type="text"
                    placeholder="e.g. --limit-rate 5M --no-mtime"
                    value={additionalArgs}
                    onChange={(e) => setAdditionalArgs(e.target.value)}
                    className="w-full bg-zinc-900 border border-zinc-800 rounded-lg px-3 py-2 text-xs font-mono text-zinc-200 placeholder:text-zinc-600"
                  />
                </div>
              </div>
            )}
          </div>

          {/* Footer Actions */}
          <div className="flex items-center justify-end gap-3 pt-3 border-t border-zinc-800">
            <button
              type="button"
              onClick={onClose}
              className="px-4 py-2.5 rounded-xl bg-zinc-800 hover:bg-zinc-700 text-zinc-300 text-xs font-medium transition-colors cursor-pointer"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={isSubmitting || !url.trim()}
              className={`px-6 py-2.5 rounded-xl disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-2 shadow-sm transition-all cursor-pointer ${
                activeTab === "gallery"
                  ? "bg-purple-600 hover:bg-purple-500"
                  : "bg-sky-600 hover:bg-sky-500"
              }`}
            >
              {isSubmitting ? (
                <>
                  <div className="w-3.5 h-3.5 border-2 border-white border-t-transparent rounded-full animate-spin" />
                  <span>Starting...</span>
                </>
              ) : (
                <>
                  {activeTab === "gallery" ? (
                    <Images className="w-3.5 h-3.5" />
                  ) : (
                    <Download className="w-3.5 h-3.5" />
                  )}
                  <span>
                    {activeTab === "gallery"
                      ? selectedIndices.length > 0
                        ? `Download ${selectedIndices.length} Image${selectedIndices.length === 1 ? "" : "s"} (${galleryFormat.toUpperCase()})`
                        : `Download All Gallery Images (${galleryFormat.toUpperCase()})`
                      : "Start Download"}
                  </span>
                </>
              )}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
