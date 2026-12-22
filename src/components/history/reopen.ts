import { toast } from "sonner";
import { api } from "@/lib/api/client";
import type { HistoryItem } from "@/lib/api/types";
import { setSession } from "@/stores/session";
import { useStudio, type StudioState } from "@/stores/studio";

/** Where an item can be opened again with the script and settings it was made from (null: it was made from a file). */
export function reopenLabel(item: HistoryItem): string | null {
  if (item.kind === "speech" && item.source === "render") return "Open in Speak";
  if ((item.kind === "sound" || item.kind === "music") && item.meta?.prompt) return "Open in Sound";
  if (item.kind === "dialogue") return "Open in Dialogue";
  return null;
}

/** Put what made this item back on its page. Resolves to the page to go to. */
export async function reopen(item: HistoryItem): Promise<string> {
  if (item.kind === "speech") return speech(item);
  if (item.kind === "dialogue") return dialogue(item);
  const m = item.meta as { prompt?: string; kind?: string; duration?: number; seed?: number };
  setSession("sound.kind", m.kind === "music" ? "music" : "sfx", "sfx");
  setSession("sound.prompt", m.prompt ?? "", "");
  if (m.duration) setSession("sound.seconds", m.duration, 5);
  setSession("sound.seed", m.seed != null ? String(m.seed) : "", "");
  return "/sound";
}

async function speech(item: HistoryItem): Promise<string> {
  const r = (await api.keptRender(item.id)).request;
  if (!r?.text) throw new Error("This render was saved without its script.");
  const [voices, engines] = await Promise.all([api.voices().catch(() => null), api.engines().catch(() => null)]);
  const voiceGone = !!voices && !!r.voice && r.voice !== "default" && !r.voice.startsWith("design:") && !voices.some((v) => v.voice_id === r.voice);
  const engineGone = !!engines && !!r.engine && !engines.some((e) => e.name === r.engine && e.ready);
  const { set, setParam: _p, resetParams: _r, ...before } = useStudio.getState();
  const next: Partial<StudioState> = {
    text: r.text,
    voice: voiceGone ? "default" : (r.voice ?? before.voice),
    engine: engineGone ? null : (r.engine ?? null),
    params: engineGone ? {} : (r.params ?? {}),
    style: r.style ?? before.style,
    styleOverrides: r.style_overrides ?? {},
    pace: r.pace ?? 1,
    seed: r.seed ?? before.seed,
    language: r.language ?? null,
    instruct: r.instruct ?? null,
    candidates: r.candidates ?? before.candidates,
    accept: r.accept ?? before.accept,
    validate: r.validate ?? before.validate,
    lufs: r.lufs === undefined ? before.lufs : r.lufs,
    leadMs: r.lead_ms ?? before.leadMs,
    tailMs: r.tail_ms ?? before.tailMs,
    sampleRate: r.sample_rate ?? null,
  };
  set(next);
  const gone = [voiceGone && "Its voice was deleted, so the default voice is chosen.", engineGone && "Its engine is not installed, so the default engine is chosen."].filter(Boolean).join(" ");
  toast.success("Script and settings are back in Speak", {
    description: gone || undefined,
    // the script that was there is only replaced, never lost
    action: { label: "Undo", onClick: () => set(before) },
    duration: 8000,
  });
  return "/speak";
}

async function dialogue(item: HistoryItem): Promise<string> {
  type Cast = Record<string, { voice?: string; style?: string }>;
  const d = JSON.parse(await (await api.historyFile(item, "turns.json")).text()) as { script?: string; cast?: Cast; turns?: unknown[] };
  if (!d.script) throw new Error("This dialogue was saved without its script.");
  const before = localStorage.getItem("firevoice.dialogue");
  const put = (script: string, cast: Cast, turns: number) => {
    localStorage.setItem("firevoice.dialogue", script);
    setSession("dialogue.script", script, "");
    setSession("dialogue.cast", cast, {});
    setSession("dialogue.speakers", Object.keys(cast), []);
    setSession("dialogue.turnsCount", turns, 0);
  };
  put(d.script, d.cast ?? {}, d.turns?.length ?? 0);
  toast.success("The script and its voices are back in Dialogue", before && before !== d.script ? { action: { label: "Undo", onClick: () => put(before, {}, 0) }, duration: 8000 } : undefined);
  return "/dialogue";
}
