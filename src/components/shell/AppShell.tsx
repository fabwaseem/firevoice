import { Suspense, useEffect, useRef } from "react";
import { Outlet, useLocation } from "react-router";
import { Toaster } from "sonner";
import { useSettings, applyTheme } from "@/stores/settings";
import { useJobFeed } from "@/lib/api/hooks";
import { TooltipProvider } from "@/components/ui";
import { inTauri } from "@/lib/backend";
import { cn } from "@/lib/utils";
import { Sidebar } from "./Sidebar";
import { PlayerBar } from "./PlayerBar";
import { OfflineBanner } from "./OfflineBanner";
import { BackendManager } from "./BackendManager";
import { FinishSetupBanner } from "./FinishSetupBanner";
import { BackgroundSetup } from "./BackgroundSetup";
import { CloseGuard } from "./CloseGuard";
import { usePlayer } from "@/stores/player";
import { useStagger } from "@/lib/stagger";
import { TitleBar } from "./TitleBar";
import { Tour } from "@/components/tour/Tour";
import { ConsentDialog } from "@/components/cloud/ConsentDialog";
import { hello, reportError, track } from "@/lib/cloud";
import { useSystem } from "@/lib/api/hooks";

export function AppShell() {
  const theme = useSettings((s) => s.theme);
  const hasTrack = usePlayer((s) => !!s.track);

  useEffect(() => {
    applyTheme(theme);
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => theme === "system" && applyTheme(theme);
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [theme]);

  useJobFeed();

  // the corner cards (update, setup) sit above the player bar while it shows
  useEffect(() => {
    document.documentElement.style.setProperty("--fv-corner-bottom", hasTrack ? "112px" : "20px");
    return () => void document.documentElement.style.removeProperty("--fv-corner-bottom");
  }, [hasTrack]);

  // Each view starts at the top; the scroll container is <main>, not the window.
  const { pathname } = useLocation();
  const mainRef = useRef<HTMLElement>(null);
  // each page eases in part by part (cards, rows, tiles), including content that loads after it opens
  const pageKey = pathname.split("/")[1] || "home";
  const pageRef = useRef<HTMLDivElement>(null);
  useStagger(pageRef, pageKey);
  useEffect(() => {
    mainRef.current?.scrollTo({ top: 0 });
  }, [pathname]);
  // usage statistics: which page was opened (its name only), and the computer details only the window knows
  useEffect(() => track("page.view", { route: `/${pageKey === "home" ? "" : pageKey}` }), [pageKey]);
  const gpu = useSystem().data?.gpu?.name;
  useEffect(() => hello(gpu), [gpu]);
  // errors in the window are reported like crashes (with sharing on)
  useEffect(() => {
    const onError = (e: ErrorEvent) => reportError(e.message || "error", e.error instanceof Error ? e.error.stack : undefined);
    const onRejection = (e: PromiseRejectionEvent) => {
      const r = e.reason;
      // a failed request is already shown to the person; only real faults are reported
      if (r && typeof r === "object" && "status" in r) return;
      reportError(r instanceof Error ? r.message : String(r), r instanceof Error ? r.stack : undefined);
    };
    window.addEventListener("error", onError);
    window.addEventListener("unhandledrejection", onRejection);
    return () => {
      window.removeEventListener("error", onError);
      window.removeEventListener("unhandledrejection", onRejection);
    };
  }, []);

  return (
    <TooltipProvider>
      {/* the sidebar is the recessed well of the window; the page is the raised panel beside it */}
      <div className="relative flex h-full w-full overflow-hidden bg-bg-elev">
        {/* keyboard users jump past the sidebar's links straight to the page */}
        <a
          href="#main"
          onClick={(e) => { e.preventDefault(); document.getElementById("main")?.focus(); }}
          className="sr-only z-50 rounded-lg bg-surface px-3 py-2 text-[13px] font-medium text-ink shadow-lg ring-2 ring-fire/50 focus:not-sr-only focus:absolute focus:top-2 focus:left-2"
        >
          Skip to the page
        </a>
        <Sidebar />
        {/* content column: the window's own strip (drag, account, window buttons) on the well, the page panel under it;
            the player floats over the panel, never over the sidebar */}
        <div className="flex min-w-0 flex-1 flex-col">
          <TitleBar />
          <div className={cn("stage ambient relative mr-2 mb-2 flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl", !inTauri() && "mt-2")}>
          <main
            ref={mainRef}
            id="main"
            tabIndex={-1}
            className={cn("main-scroll relative min-h-0 flex-1 overflow-y-auto px-8 pt-5 pb-6 short:px-6 short:pt-4 transition-[padding] duration-300")}
            style={{ paddingBottom: hasTrack ? 116 : 28 }}
          >
            <FinishSetupBanner />
            <BackendManager />
            <OfflineBanner />
            <Suspense fallback={<PageLoading />}>
              {/* keyed by page: each page (and its sections, staggered) eases in when opened */}
              <div key={pageKey} ref={pageRef} className="page-enter">
                <Outlet />
              </div>
            </Suspense>
          </main>
          <PlayerBar />
          </div>
        </div>
        {/* torch and the voice libraries still installing after the first run, and engines installing */}
        <BackgroundSetup />
        <CloseGuard />
        <Tour />
        <ConsentDialog />

        <Toaster
          position="top-right"
          offset={16}
          toastOptions={{
            classNames: {
              toast: "!surface-raised !rounded-xl !text-ink !text-[13px] !font-medium",
              description: "!text-muted",
            },
          }}
        />
      </div>
    </TooltipProvider>
  );
}

/** Shown for the moment a page's code loads the first time it opens. */
function PageLoading() {
  return (
    <div className="mx-auto max-w-[1000px] animate-pulse" aria-busy="true" aria-label="Loading">
      <div className="mb-2 h-8 w-48 rounded-lg bg-surface-3" />
      <div className="mb-6 h-4 w-80 rounded bg-surface-3/70" />
      <div className="h-64 rounded-xl bg-surface-3/50" />
    </div>
  );
}
