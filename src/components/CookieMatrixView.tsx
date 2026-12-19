import React, { useEffect, useState } from "react";
import { RefreshCw, KeyRound, ShieldAlert, ExternalLink, FileUp, X, HelpCircle, ChevronDown, ChevronUp } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { BrowserProfile, SiteMatrixRow } from "../types";
import { PlatformIcon } from "./PlatformIcon";

interface CookieMatrixViewProps {
  matrix: SiteMatrixRow[];
  onSelectProfile: (siteId: string, profileId: string) => Promise<void>;
  onImportCookiesTxt: (siteId: string) => Promise<void>;
  onClearCookiesTxt: (siteId: string) => Promise<void>;
  onRefresh: () => Promise<void>;
  isScanning: boolean;
}

export const CookieMatrixView: React.FC<CookieMatrixViewProps> = ({
  matrix,
  onSelectProfile,
  onImportCookiesTxt,
  onClearCookiesTxt,
  onRefresh,
  isScanning,
}) => {
  const isWindows = typeof navigator !== "undefined" && navigator.userAgent.includes("Windows");
  const [browserSummary, setBrowserSummary] = useState<Array<{ name: string; count: number }>>([]);
  const [lockedProfiles, setLockedProfiles] = useState<string[]>([]);
  const [showCookieGuide, setShowCookieGuide] = useState(false);

  useEffect(() => {
    invoke<BrowserProfile[]>("scan_browser_profiles")
      .then((profiles) => {
        const counts = new Map<string, number>();
        for (const p of profiles) {
          counts.set(p.browser_name, (counts.get(p.browser_name) || 0) + 1);
        }
        setBrowserSummary(
          Array.from(counts.entries()).map(([name, count]) => ({ name, count }))
        );
      })
      .catch(() => {});

    if (isWindows) {
      invoke<string[]>("get_locked_browser_profiles")
        .then((locked) => setLockedProfiles(locked))
        .catch(() => setLockedProfiles([]));
    }
  }, [matrix, isWindows]);

  return (
    <div className="flex-1 flex flex-col h-full min-h-0 bg-zinc-900/40 overflow-hidden">
      {/* Top draggable macOS titlebar */}
      <div data-tauri-drag-region className="h-10 flex items-center justify-between px-6 shrink-0 border-b border-zinc-800/40 bg-zinc-950/30">
        <span className="text-xs font-semibold text-zinc-400 tracking-wide uppercase">
          Browser & Profile Matrix
        </span>

        <button
          onClick={onRefresh}
          disabled={isScanning}
          className="bg-zinc-800 hover:bg-zinc-700 disabled:opacity-50 text-zinc-200 text-[11px] font-medium px-3 py-1 rounded-lg flex items-center gap-1.5 border border-zinc-700/50 transition-colors cursor-pointer"
        >
          <RefreshCw className={`w-3 h-3 ${isScanning ? "animate-spin" : ""}`} />
          <span>{isScanning ? "Scanning..." : "Rescan Browsers"}</span>
        </button>
      </div>

      <div
        className={`flex-1 min-h-0 flex flex-col mx-auto w-full gap-5 overflow-y-auto ${
          isWindows ? "px-7 py-6 max-w-none" : "p-6 max-w-5xl gap-6"
        }`}
      >
        {/* Info Banner */}
        <section className="shrink-0 bg-zinc-950 border border-zinc-800 rounded-2xl p-5 shadow-lg flex flex-col gap-3">
          <div className="flex items-center justify-between gap-6">
            <div className="flex items-center gap-4">
              <div className="w-10 h-10 rounded-xl bg-purple-950/60 border border-purple-800/50 flex items-center justify-center text-purple-400 shrink-0">
                <KeyRound className="w-5 h-5" />
              </div>
              <div className="flex flex-col">
                <h2 className="text-sm font-semibold text-zinc-100 flex items-center gap-2">
                  <span>In-Process Browser Decryption Matrix</span>
                  <span className="px-2 py-0.2 rounded-full text-[10px] font-mono bg-emerald-950 text-emerald-400 border border-emerald-800/50">
                    Zero Python Scripts
                  </span>
                </h2>
                <p className="text-xs text-zinc-400 leading-relaxed mt-0.5">
                  {isWindows
                    ? "Omnibolic reads Firefox cookies and decrypts Chromium v10/v11 sessions natively via Windows DPAPI. Chrome/Edge v20 App-Bound sites are detected automatically — import a Netscape cookies.txt or use Firefox to unlock authenticated downloads."
                    : "Omnibolic reads and decrypts session cookies natively via macOS Keychain. Assign which browser profile handles downloads for each website."}
                </p>
              </div>
            </div>

            {isWindows ? (
              <button
                type="button"
                onClick={() => setShowCookieGuide((prev) => !prev)}
                className="px-3 py-1.5 rounded-xl text-xs font-medium bg-zinc-900 hover:bg-zinc-800 text-zinc-300 border border-zinc-700/60 flex items-center gap-1.5 transition-colors shrink-0 cursor-pointer"
              >
                <HelpCircle className="w-3.5 h-3.5 text-sky-400" />
                <span>How to get cookies.txt</span>
                {showCookieGuide ? <ChevronUp className="w-3.5 h-3.5" /> : <ChevronDown className="w-3.5 h-3.5" />}
              </button>
            ) : (
              <button
                onClick={() => invoke("open_privacy_settings")}
                className="px-3 py-1.5 rounded-xl text-xs font-medium bg-zinc-900 hover:bg-zinc-800 text-zinc-300 border border-zinc-700/60 flex items-center gap-1.5 transition-colors shrink-0 cursor-pointer"
              >
                <ExternalLink className="w-3.5 h-3.5" />
                <span>macOS Permissions</span>
              </button>
            )}
          </div>

          {isWindows && showCookieGuide && (
            <div className="rounded-xl bg-zinc-900/70 border border-zinc-800 p-4 text-xs text-zinc-300 flex flex-col gap-2">
              <div className="font-semibold text-zinc-100">Two ways to connect a site on Windows</div>
              <div className="text-zinc-400 leading-relaxed">
                <span className="text-zinc-200 font-medium">Option 1 (no export needed):</span> Sign in on <span className="text-zinc-200 font-medium">Firefox</span>, then click Rescan Browsers. Omnibolic reads Firefox cookies directly.
              </div>
              <div className="text-zinc-400 leading-relaxed">
                <span className="text-zinc-200 font-medium">Option 2 (Chrome / Edge / Brave):</span>
                <ol className="list-decimal list-inside mt-1 space-y-1 text-zinc-300">
                  <li>Install the <span className="font-mono text-sky-300">Get cookies.txt LOCALLY</span> extension from the Chrome Web Store or Edge Add-ons.</li>
                  <li>Open the site while signed in (<span className="font-mono">reddit.com</span>, <span className="font-mono">x.com</span>, <span className="font-mono">instagram.com</span>, or <span className="font-mono">youtube.com</span>).</li>
                  <li>Click the extension and export that site as a <span className="font-medium">Netscape</span> <span className="font-mono">.txt</span> file (keep it private — it holds your login session).</li>
                  <li>Click the blue upload button (<span className="font-medium">Import</span>) on that platform row below and select the saved <span className="font-mono">.txt</span> file.</li>
                </ol>
              </div>
            </div>
          )}

          {browserSummary.length > 0 && (
            <div className="flex items-center gap-2 flex-wrap pt-2 border-t border-zinc-900">
              <span className="text-[11px] text-zinc-500 font-medium">Detected Browsers:</span>
              {browserSummary.map((b) => (
                <span
                  key={b.name}
                  className="px-2 py-0.5 rounded-lg text-[11px] font-mono bg-zinc-900 text-zinc-300 border border-zinc-800"
                >
                  {b.name} ({b.count} {b.count === 1 ? "profile" : "profiles"})
                </span>
              ))}
            </div>
          )}

          {isWindows && lockedProfiles.length > 0 && (
            <div className="rounded-xl bg-amber-950/30 border border-amber-800/50 px-3.5 py-2.5 flex items-start gap-2.5">
              <ShieldAlert className="w-4 h-4 text-amber-400 shrink-0 mt-0.5" />
              <div className="text-[11px] text-amber-200/90 leading-relaxed">
                <span className="font-semibold text-amber-200">Browser profile still locked:</span>{" "}
                {lockedProfiles.join(", ")}. Chrome holds an exclusive lock on an open profile&apos;s cookie file on Windows, and often keeps running in the background after you close its window. Quit Chrome from the Windows system tray (or disable &quot;Continue running background apps when Google Chrome is closed&quot; in Chrome Settings &gt; System), then click <span className="font-semibold">Rescan Browsers</span> — or import <span className="font-mono">cookies.txt</span>.
              </div>
            </div>
          )}
        </section>

        {/* If no profiles detected, show FDA guide on macOS */}
        {!isWindows && matrix.length > 0 && matrix.every((r) => r.valid_profiles.length === 0) && (
          <div className="shrink-0 bg-amber-950/30 border border-amber-800/50 rounded-2xl p-4 flex items-center justify-between gap-4">
            <div className="flex items-center gap-3">
              <ShieldAlert className="w-5 h-5 text-amber-400 shrink-0" />
              <div className="flex flex-col">
                <span className="text-xs font-semibold text-amber-200">
                  macOS Full Disk Access Required to Read Browser Profiles
                </span>
                <span className="text-[11px] text-amber-300/80 leading-relaxed mt-0.5">
                  macOS blocks third-party apps from reading Chrome and Edge cookies. Toggle Omnibolic ON in System Settings &gt; Privacy &amp; Security &gt; Full Disk Access, then click "Rescan Browsers".
                </span>
              </div>
            </div>
            <button
              onClick={() => invoke("open_privacy_settings")}
              className="px-3.5 py-1.5 rounded-xl bg-amber-500 hover:bg-amber-400 text-zinc-950 font-semibold text-xs transition-colors shrink-0 cursor-pointer shadow-sm"
            >
              Open Privacy Settings
            </button>
          </div>
        )}

        {/* Matrix Grid / Cards */}
        <div className="shrink-0 bg-zinc-950 border border-zinc-800 rounded-2xl overflow-hidden shadow-sm divide-y divide-zinc-900">
          <div className="grid grid-cols-12 px-5 py-3 border-b border-zinc-800/80 text-[11px] font-semibold text-zinc-400 uppercase tracking-wider bg-zinc-900/40 gap-2">
            <div className="col-span-3">Platform</div>
            <div className="col-span-4">Active Profile</div>
            <div className="col-span-3">Session Status</div>
            <div className="col-span-2 text-right">Cookies</div>
          </div>

          {matrix.map((row) => {
            const hasValidProfiles = row.valid_profiles.length > 0;
            const currentSession = row.active_session;

            {
              const isAnyV20 = row.app_bound_blocked || currentSession?.app_bound_encrypted;
              return (
                <div
                  key={row.site_id}
                  className="grid grid-cols-12 px-5 py-3.5 items-center hover:bg-zinc-900/30 transition-colors gap-2"
                >
                  {/* Platform Identity */}
                  <div className="col-span-3 flex items-center gap-3 min-w-0">
                    <PlatformIcon platform={row.site_id} size="md" />
                    <div className="flex flex-col min-w-0">
                      <span className="text-xs font-semibold text-zinc-100 truncate">{row.site_name}</span>
                      <span className="text-[11px] text-zinc-500 font-mono truncate">{row.site_domain}</span>
                    </div>
                  </div>

                  {/* Profile Selector */}
                  <div className="col-span-4 pr-2">
                    {hasValidProfiles ? (
                      <div className="relative">
                        <select
                          value={row.selected_profile_id || ""}
                          onChange={(e) => onSelectProfile(row.site_id, e.target.value)}
                          className="w-full bg-zinc-900 border border-zinc-800 rounded-xl px-3 py-2 pr-8 text-xs text-zinc-100 focus:outline-none focus:border-sky-500 cursor-pointer font-medium appearance-none truncate"
                        >
                          {row.valid_profiles.map((p) => (
                            <option key={p.profile_id} value={p.profile_id}>
                              {p.label}
                            </option>
                          ))}
                        </select>
                        <div className="pointer-events-none absolute inset-y-0 right-0 flex items-center px-2 text-zinc-400">
                          <svg className="w-4 h-4 fill-current" viewBox="0 0 20 20">
                            <path d="M5.293 7.293a1 1 0 011.414 0L10 10.586l3.293-3.293a1 1 0 111.414 1.414l-4 4a1 1 0 01-1.414 0l-4-4a1 1 0 010-1.414z" />
                          </svg>
                        </div>
                      </div>
                    ) : (
                      <span className="text-xs text-zinc-500 italic">No profiles logged in</span>
                    )}
                  </div>

                  {/* Session Status Indicator */}
                  <div className="col-span-3 flex items-center gap-2 min-w-0">
                    {currentSession?.has_session ? (
                      <div className="flex items-center gap-2 min-w-0">
                        <span className="w-2 h-2 rounded-full bg-emerald-400 animate-pulse shrink-0" />
                        <div className="flex flex-col min-w-0">
                          <span className="text-xs text-emerald-400 font-medium">
                            Active Session
                          </span>
                          {currentSession.account_handle ? (
                            <span
                              className="text-[11px] text-zinc-300 font-medium truncate max-w-[180px]"
                              title={currentSession.account_handle}
                            >
                              {currentSession.account_handle.includes("@") || currentSession.account_handle === "cookies.txt"
                                ? currentSession.account_handle
                                : `@${currentSession.account_handle}`}
                            </span>
                          ) : currentSession.account_id ? (
                            <span
                              className="text-[11px] text-zinc-400 font-mono truncate max-w-[180px]"
                              title={`ID: ${currentSession.account_id}`}
                            >
                              ID: {currentSession.account_id}
                            </span>
                          ) : null}
                        </div>
                      </div>
                    ) : isAnyV20 ? (
                      <div className="flex items-center gap-2 min-w-0">
                        <ShieldAlert className="w-3.5 h-3.5 text-amber-400 shrink-0" />
                        <div className="flex flex-col min-w-0">
                          <span className="text-xs text-amber-300 font-medium truncate">
                            v20 Locked
                          </span>
                          {currentSession?.account_handle && (
                            <span
                              className="text-[11px] text-zinc-400 truncate max-w-[180px]"
                              title={currentSession.account_handle}
                            >
                              {currentSession.account_handle}
                            </span>
                          )}
                        </div>
                      </div>
                    ) : (
                      <div className="flex items-center gap-2 text-zinc-500">
                        <span className="w-2 h-2 rounded-full bg-zinc-700 shrink-0" />
                        <span className="text-xs">No session detected</span>
                      </div>
                    )}
                  </div>

                  {/* Cookie Count & Compact Import Action */}
                  <div className="col-span-2 flex items-center justify-end gap-1.5">
                    <span className="px-2 py-1 rounded-lg text-[11px] font-mono bg-zinc-900 text-zinc-300 border border-zinc-800 whitespace-nowrap">
                      {currentSession
                        ? currentSession.has_session && currentSession.cookie_count > 0
                          ? `${currentSession.cookie_count} cookies`
                          : currentSession.v20_session_detected && (currentSession.v20_cookie_count || 0) > 0
                          ? `${currentSession.v20_cookie_count} v20`
                          : currentSession.cookie_count > 0
                          ? `${currentSession.cookie_count} cookies`
                          : "0"
                        : "0"}
                    </span>
                    {isWindows && (
                      <>
                        <button
                          type="button"
                          onClick={() => onImportCookiesTxt(row.site_id)}
                          className="p-1.5 rounded-lg bg-zinc-900 hover:bg-zinc-800 text-sky-400 hover:text-sky-300 border border-zinc-800 transition-colors cursor-pointer shrink-0"
                          title={row.imported_cookie_path ? "Replace cookies.txt" : "Import Netscape cookies.txt"}
                        >
                          <FileUp className="w-3.5 h-3.5" />
                        </button>
                        {row.imported_cookie_path && (
                          <button
                            type="button"
                            onClick={() => onClearCookiesTxt(row.site_id)}
                            className="p-1 rounded-lg text-zinc-500 hover:text-rose-400 hover:bg-zinc-900 transition-colors cursor-pointer shrink-0"
                            title="Remove imported cookies.txt"
                          >
                            <X className="w-3.5 h-3.5" />
                          </button>
                        )}
                      </>
                    )}
                  </div>
                </div>
              );
            }
          })}
        </div>
      </div>
    </div>
  );
};
