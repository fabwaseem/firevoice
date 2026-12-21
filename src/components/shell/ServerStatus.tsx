import { Link } from "react-router";
import { useHealth, useSystem } from "@/lib/api/hooks";
import { cn, fmtGB } from "@/lib/utils";
import { Tooltip } from "@/components/ui";

/** Connection and GPU memory at the bottom of the sidebar. */
export function ServerStatus({ compact }: { compact?: boolean }) {
  const health = useHealth();
  const online = health.isSuccess;
  const system = useSystem(online);
  const gpu = system.data?.gpu;
  const total = gpu?.vram_total_gb;
  const used = gpu?.vram_used_gb ?? (total != null && gpu?.vram_free_gb != null ? total - gpu.vram_free_gb : null);
  const pct = total && used != null ? used / total : 0;
  const state = online ? "Online" : health.isLoading ? "Connecting" : "Offline";
  const gpuName = gpu?.name?.replace(/^NVIDIA\s+(GeForce\s+)?/i, "") ?? null;
  const label = online ? (gpu?.name ? `${gpu.name}: ${fmtGB(used)} of ${fmtGB(total)} in use` : "Connected") : health.isLoading ? "Connecting to the voice engine" : "Voice engine is not running";
  // a plain dot, no halo: the word beside it carries the state
  const dot = (
    <span className={cn("size-[7px] shrink-0 rounded-full", online ? "bg-ok" : health.isLoading ? "animate-pulse bg-warn" : "bg-bad")} />
  );
  // memory filled by a loaded engine is normal, so the bar stays neutral and only turns amber when the card is all but full
  const bar = online && total ? (
    <span className="block h-[3px] w-full overflow-hidden rounded-full bg-surface-3" aria-hidden>
      <span
        className={cn("block h-full rounded-full transition-[width] duration-500", pct > 0.95 ? "bg-warn" : "bg-ink-2/55")}
        style={{ width: `${Math.max(3, Math.round(pct * 100))}%` }}
      />
    </span>
  ) : null;

  if (compact) {
    return (
      <Tooltip content={`${state}, ${label}`} side="right">
        <Link to="/engines" aria-label={label} className="mx-auto flex w-10 flex-col items-center gap-2 rounded-md py-2.5 transition-colors hover:bg-surface-3/70">
          {dot}
          {bar && <span className="w-5">{bar}</span>}
        </Link>
      </Tooltip>
    );
  }
  // a small panel: the state and the card on one line, its memory as a thin bar with the figures under it
  return (
    <Tooltip content={label} side="right">
      <Link
        to="/engines"
        aria-label={label}
        className="block rounded-lg bg-surface/70 px-3 py-2.5 ring-1 ring-line transition-colors hover:bg-surface short:py-2"
      >
        <span className="flex items-center gap-2">
          {dot}
          <span className="text-[12.5px] font-medium text-ink">{state}</span>
          {gpuName && <span className="ml-auto truncate text-[11.5px] text-faint short:hidden">{gpuName}</span>}
          {/* short windows: one line, the memory figures in place of the card's name */}
          {bar && (
            <span className="ml-auto hidden text-[11px] text-faint tabular short:inline">
              {used != null ? used.toFixed(1) : "–"} of {total?.toFixed(0)} GB
            </span>
          )}
        </span>
        {bar && (
          <span className="short:hidden">
            <span className="mt-2.5 block">{bar}</span>
            <span className="mt-1.5 flex items-baseline justify-between text-[11px] text-faint">
              <span>GPU memory</span>
              <span className="tabular">
                {used != null ? used.toFixed(1) : "–"} of {total?.toFixed(0)} GB
              </span>
            </span>
          </span>
        )}
      </Link>
    </Tooltip>
  );
}
