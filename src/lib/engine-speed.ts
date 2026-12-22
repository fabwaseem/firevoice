import type { Engine } from "@/lib/api/types";

/** The speed word for this computer. The tier's own word was measured on a strong graphics card, so where the server
 *  has an estimate for this one, the word comes from that (same limits as speed_label in core/brands.py). */
export function speedLabel(engine: Engine): string | null {
  const c = engine.compat;
  const word = c?.est_rtf != null ? speedWord(c.est_rtf) : c?.status === "slow" ? "Slow" : (engine.tier?.speed ?? null);
  return word && c?.device === "cpu" ? `${word} on your processor` : word;
}

function speedWord(rtf: number): string {
  return rtf < 0.1 ? "Instant" : rtf < 0.35 ? "Fast" : rtf < 1 ? "Real-time" : "Slow";
}

/** Estimated seconds to make one second of speech here (below 1 is faster than real time). */
export function engineRtf(engine: Engine | undefined): number | null {
  return engine?.compat?.est_rtf ?? engine?.speed_rtf ?? engine?.tier?.rtf ?? null;
}
