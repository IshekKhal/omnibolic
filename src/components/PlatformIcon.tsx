import React from "react";
import { Globe, Images } from "lucide-react";

export type PlatformIconSize = "xs" | "sm" | "md";

export function detectPlatformFromUrl(url: string): string {
  const lower = url.toLowerCase();
  if (lower.includes("instagram.com")) return "instagram";
  if (lower.includes("twitter.com") || lower.includes("x.com") || lower.includes("fxtwitter.com") || lower.includes("vxtwitter.com")) {
    return "twitter";
  }
  if (lower.includes("reddit.com") || lower.includes("redd.it")) return "reddit";
  if (lower.includes("youtube.com") || lower.includes("youtu.be")) return "youtube";
  if (lower.includes("tiktok.com")) return "tiktok";
  if (lower.includes("imgur.com")) return "imgur";
  if (lower.includes("flickr.com")) return "flickr";
  return "generic";
}

export function getPlatformLabel(platform: string): string {
  switch (platform.toLowerCase()) {
    case "instagram":
      return "Instagram";
    case "twitter":
    case "x":
      return "X / Twitter";
    case "reddit":
      return "Reddit";
    case "youtube":
      return "YouTube";
    case "tiktok":
      return "TikTok";
    case "imgur":
      return "Imgur";
    case "flickr":
      return "Flickr";
    case "gallery":
      return "Gallery";
    default:
      return "Web Media";
  }
}

const SIZE_CLASSES: Record<PlatformIconSize, { box: string; svg: string; xSvg: string }> = {
  xs: { box: "w-5 h-5 rounded-md", svg: "w-3 h-3", xSvg: "w-2.5 h-2.5" },
  sm: { box: "w-7 h-7 rounded-lg", svg: "w-4 h-4", xSvg: "w-3.5 h-3.5" },
  md: { box: "w-9 h-9 rounded-xl", svg: "w-5 h-5", xSvg: "w-4 h-4" },
};

interface PlatformIconProps {
  platform: string;
  size?: PlatformIconSize;
  showLabel?: boolean;
  className?: string;
}

export const PlatformIcon: React.FC<PlatformIconProps> = ({
  platform,
  size = "sm",
  showLabel = false,
  className = "",
}) => {
  const key = platform.toLowerCase();
  const label = getPlatformLabel(key);
  const dim = SIZE_CLASSES[size];

  const renderGlyph = () => {
    switch (key) {
      case "instagram":
        return (
          <div
            title={label}
            className={`${dim.box} bg-gradient-to-tr from-amber-500 via-rose-500 to-purple-600 flex items-center justify-center text-white shadow-sm shrink-0`}
          >
            <svg className={`${dim.svg} fill-current`} viewBox="0 0 24 24">
              <path d="M12 2.163c3.204 0 3.584.012 4.85.07 3.252.148 4.771 1.691 4.919 4.919.058 1.265.069 1.645.069 4.849 0 3.205-.012 3.584-.069 4.849-.149 3.225-1.664 4.771-4.919 4.919-1.266.058-1.644.07-4.85.07-3.204 0-3.584-.012-4.849-.07-3.26-.149-4.771-1.699-4.919-4.92-.058-1.265-.07-1.644-.07-4.849 0-3.204.013-3.583.07-4.849.149-3.227 1.664-4.771 4.919-4.919 1.266-.057 1.645-.069 4.849-.069zm0-2.163c-3.259 0-3.667.014-4.947.072-4.358.2-6.78 2.618-6.98 6.98-.059 1.281-.073 1.689-.073 4.948 0 3.259.014 3.668.072 4.948.2 4.358 2.618 6.78 6.98 6.98 1.281.058 1.689.072 4.948.072 3.259 0 3.668-.014 4.948-.072 4.354-.2 6.782-2.618 6.979-6.98.059-1.28.073-1.689.073-4.948 0-3.259-.014-3.667-.072-4.947-.196-4.354-2.617-6.78-6.979-6.98-1.281-.059-1.69-.073-4.949-.073zm0 5.838c-3.403 0-6.162 2.759-6.162 6.162s2.759 6.163 6.162 6.163 6.162-2.759 6.162-6.163c0-3.403-2.759-6.162-6.162-6.162zm0 10.162c-2.209 0-4-1.79-4-4 0-2.209 1.791-4 4-4s4 1.791 4 4c0 2.21-1.791 4-4 4zm6.406-11.845c-.796 0-1.441.645-1.441 1.44s.645 1.44 1.441 1.44c.795 0 1.439-.645 1.439-1.44s-.644-1.44-1.439-1.44z" />
            </svg>
          </div>
        );
      case "twitter":
      case "x":
        return (
          <div
            title={label}
            className={`${dim.box} bg-zinc-900 border border-zinc-700 flex items-center justify-center text-zinc-100 shadow-sm shrink-0`}
          >
            <svg className={`${dim.xSvg} fill-current`} viewBox="0 0 24 24">
              <path d="M18.244 2.25h3.308l-7.227 8.26 8.502 11.24H16.17l-5.214-6.817L4.99 21.75H1.68l7.73-8.835L1.254 2.25H8.08l4.713 6.231zm-1.161 17.52h1.833L7.084 4.126H5.117z" />
            </svg>
          </div>
        );
      case "reddit":
        return (
          <div
            title={label}
            className={`${dim.box} bg-orange-600 flex items-center justify-center text-white shadow-sm shrink-0`}
          >
            <svg className={`${dim.svg} fill-current`} viewBox="0 0 24 24">
              <path d="M12 0A12 12 0 0 0 0 12a12 12 0 0 0 12 12 12 12 0 0 0 12-12A12 12 0 0 0 12 0zm5.01 4.744c.688 0 1.25.56 1.25 1.249a1.25 1.25 0 0 1-2.498.056l-2.597-.547-.8 3.747c1.824.07 3.48.632 4.674 1.488.308-.309.73-.491 1.207-.491.968 0 1.754.786 1.754 1.754 0 .716-.435 1.333-1.01 1.614a3.111 3.111 0 0 1 .042.52c0 2.694-3.13 4.87-7.004 4.87-3.874 0-7.004-2.176-7.004-4.87 0-.183.015-.366.043-.534A1.748 1.748 0 0 1 4.028 12c0-.968.786-1.754 1.754-1.754.463 0 .898.196 1.207.49 1.207-.883 2.878-1.43 4.744-1.487l.885-4.182a.342.342 0 0 1 .14-.197.35.35 0 0 1 .238-.042l2.906.617a1.214 1.214 0 0 1 1.108-.702zM9.25 12C8.561 12 8 12.562 8 13.25c0 .687.561 1.248 1.25 1.248.687 0 1.248-.561 1.248-1.249 0-.688-.561-1.249-1.249-1.249zm5.5 0c-.687 0-1.248.561-1.248 1.25 0 .687.561 1.248 1.249 1.248.688 0 1.249-.561 1.249-1.249 0-.687-.562-1.249-1.25-1.249zm-5.466 3.99a.327.327 0 0 0-.231.094.33.33 0 0 0 0 .463c.842.842 2.484.913 2.961.913.477 0 2.105-.056 2.961-.913a.361.361 0 0 0 .029-.463.33.33 0 0 0-.464 0c-.547.533-1.684.73-2.512.73-.828 0-1.979-.196-2.512-.73a.326.326 0 0 0-.232-.095z" />
            </svg>
          </div>
        );
      case "youtube":
        return (
          <div
            title={label}
            className={`${dim.box} bg-red-600 flex items-center justify-center text-white shadow-sm shrink-0`}
          >
            <svg className={`${dim.svg} fill-current`} viewBox="0 0 24 24">
              <path d="M23.498 6.186a3.016 3.016 0 0 0-2.122-2.136C19.505 3.545 12 3.545 12 3.545s-7.505 0-9.377.505A3.017 3.017 0 0 0 .502 6.186C0 8.07 0 12 0 12s0 3.93.502 5.814a3.016 3.016 0 0 0 2.122 2.136c1.871.505 9.376.505 9.376.505s7.505 0 9.377-.505a3.015 3.015 0 0 0 2.122-2.136C24 15.93 24 12 24 12s0-3.93-.502-5.814zM9.545 15.568V8.432L15.818 12l-6.273 3.568z" />
            </svg>
          </div>
        );
      case "tiktok":
        return (
          <div
            title={label}
            className={`${dim.box} bg-black border border-zinc-800 flex items-center justify-center text-white shadow-sm shrink-0`}
          >
            <svg className={`${dim.svg} fill-current`} viewBox="0 0 24 24">
              <path d="M12.525.02c1.31-.02 2.61-.01 3.91-.02.08 1.53.63 3.09 1.75 4.17 1.12 1.11 2.7 1.62 4.24 1.79v4.03c-1.44-.05-2.89-.35-4.2-.97-.57-.26-1.1-.59-1.62-.93-.01 2.92.01 5.84-.02 8.75-.08 1.4-.54 2.79-1.35 3.94-1.31 1.92-3.58 3.17-5.91 3.21-1.43.08-2.86-.31-4.08-1.03-2.02-1.19-3.44-3.37-3.65-5.71-.02-.5-.03-1-.01-1.49.18-1.9 1.12-3.72 2.58-4.96 1.66-1.44 3.98-2.13 6.15-1.72.02 1.48-.04 2.96-.04 4.44-.99-.32-2.15-.23-3.02.37-.63.41-1.11 1.04-1.36 1.75-.21.51-.24 1.07-.14 1.61.24 1.64 1.82 3.02 3.5 2.87 1.12-.01 2.19-.66 2.77-1.61.19-.33.4-.67.41-1.06.1-1.79.06-3.57.07-5.36.01-4.03-.01-8.05.02-12.07z" />
            </svg>
          </div>
        );
      case "imgur":
        return (
          <div
            title={label}
            className={`${dim.box} bg-emerald-600 flex items-center justify-center text-white shadow-sm shrink-0`}
          >
            <svg className={`${dim.svg} fill-current`} viewBox="0 0 24 24">
              <circle cx="12" cy="5.5" r="2.3" />
              <rect x="9.8" y="9.5" width="4.4" height="11" rx="2.2" />
            </svg>
          </div>
        );
      case "flickr":
        return (
          <div
            title={label}
            className={`${dim.box} bg-zinc-900 border border-zinc-700 flex items-center justify-center shadow-sm shrink-0`}
          >
            <svg className={dim.svg} viewBox="0 0 24 24">
              <circle cx="7.5" cy="12" r="4.2" fill="#0063DC" />
              <circle cx="16.5" cy="12" r="4.2" fill="#FF0084" />
            </svg>
          </div>
        );
      case "gallery":
        return (
          <div
            title={label}
            className={`${dim.box} bg-purple-900/80 border border-purple-700/60 flex items-center justify-center text-purple-200 shadow-sm shrink-0`}
          >
            <Images className={dim.xSvg} />
          </div>
        );
      default:
        return (
          <div
            title={label}
            className={`${dim.box} bg-zinc-800 border border-zinc-700/80 flex items-center justify-center text-sky-400 shadow-sm shrink-0`}
          >
            <Globe className={dim.xSvg} />
          </div>
        );
    }
  };

  if (!showLabel) {
    return <div className={`inline-flex shrink-0 ${className}`}>{renderGlyph()}</div>;
  }

  return (
    <div className={`inline-flex items-center gap-2 shrink-0 ${className}`}>
      {renderGlyph()}
      <span className="text-xs font-medium text-zinc-200">{label}</span>
    </div>
  );
};
