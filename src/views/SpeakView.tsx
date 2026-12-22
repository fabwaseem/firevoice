import { useEffect, useRef, useState } from "react";
import { modKey } from "@/lib/platform";
import { motion } from "motion/react";
import { AudioLines, Clock, Gauge, ListPlus, Mic2, Palette, Repeat, Square, Zap } from "@/components/icons";
import { useCreateJob, useEngines, useHealth, useOptions, useStyles, useEngineName } from "@/lib/api/hooks";
import type { TTSRequest } from "@/lib/api/types";
import { useStudio } from "@/stores/studio";
import { useSettings } from "@/stores/settings";
import { PageHeader } from "@/components/shell/PageHeader";
import { Badge, Button, Card, Label, ProgressBar, Skeleton, Tooltip } from "@/components/ui";
import { ScriptEditor } from "@/components/speak/ScriptEditor";
import { VoicePicker } from "@/components/speak/VoicePicker";
import { StylePicker } from "@/components/speak/StylePicker";
import { actsStyles, PLAIN_STYLE } from "@/lib/styles";
import { SettingsPanel } from "@/components/speak/SettingsPanel";
import { ReadAlong } from "@/components/speak/ReadAlong";
import { useRender } from "@/components/speak/useRender";
import { TakesPanel, SubtitleButtons } from "@/components/speak/TakesPanel";
import { cn, fmtDuration, truncate } from "@/lib/utils";
import { engineRtf } from "@/lib/engine-speed";

export function SpeakView() {
  // Only what this view shows; the full request is read from the store when a render starts.
  const hasText = useStudio((x) => !!x.text.trim());
  const wordCount = useStudio((x) => x.text.replace(/\[[^\]]*\]/g, " ").split(/\s+/).filter(Boolean).length);
  const studioEngine = useStudio((x) => x.engine);
  const voice = useStudio((x) => x.voice);
  const styleName = useStudio((x) => x.style);
  const setStudio = useStudio((x) => x.set);
  const health = useHealth();
  const options = useOptions();
  const enginesQ = useEngines();
  const stylesQ = useStyles();
  const format = useSettings((x) => x.format);
  const createJob = useCreateJob();
  const { state, busy, renderWhole, stop, replaceResult } = useRender();

  const engines = enginesQ.data ?? options.data?.engines ?? [];
  const styles = stylesQ.data ?? options.data?.styles ?? [];
  const nameOf = useEngineName();
  const engineName = studioEngine ?? options.data?.default_engine ?? null;
  const engine = engines.find((e) => e.name === engineName);
  const style = styles.find((x) => x.name === styleName);
  const offline = health.isError;

  // Drop params that the newly chosen engine doesn't know.
  useEffect(() => {
    if (!engine) return;
    const known = new Set((engine.params ?? []).map((p) => p.name));
    const params = useStudio.getState().params;
    const extra = Object.keys(params).filter((k) => !known.has(k));
    if (extra.length) setStudio({ params: Object.fromEntries(Object.entries(params).filter(([k]) => known.has(k))) });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [engine?.name]);

  const buildRequest = (): TTSRequest => {
    const s = useStudio.getState();
    return {
      text: s.text,
      engine: s.engine,
      voice: s.voice,
      // styles are a Firebrand feature: other engines read in the voice's own delivery
      style: actsStyles(engine) ? s.style : PLAIN_STYLE,
      pace: s.pace,
      seed: s.seed,
      language: s.language,
      instruct: s.instruct,
      params: s.params,
      style_overrides: s.styleOverrides,
      candidates: s.candidates,
      accept: s.accept,
      validate: s.validate,
      lufs: s.lufs,
      lead_ms: s.leadMs,
      tail_ms: s.tailMs,
      format,
      sample_rate: s.sampleRate,
      keep_takes: s.keepTakes,
    };
  };

  const canRender = hasText && !offline && !busy;
  const go = () => {
    const request = buildRequest();
    return renderWhole(request);
  };
  const queueJob = () => {
    const { format: f, sample_rate, ...req } = buildRequest();
    createJob.mutate({ kind: "tts", payload: { request: req, format: f, sample_rate }, title: truncate(req.text.replace(/\[[^\]]*\]/g, " ").replace(/\s+/g, " ").trim(), 60) });
  };

  // Ctrl/Cmd+Enter renders, Esc stops. Bound once; the handler reads the latest state through a ref.
  const keys = useRef({ canRender, busy, go, stop });
  keys.current = { canRender, busy, go, stop };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const k = keys.current;
      if (e.defaultPrevented) return;
      const t = e.target as HTMLElement | null;
      // a dialog, a menu or another text box (a passage being edited) has its own Enter and Esc
      if (t?.closest?.("[role=dialog], [role=menu], [role=listbox]")) return;
      if (t instanceof HTMLTextAreaElement && t.getAttribute("aria-label") !== "Script") return;
      if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
        e.preventDefault();
        if (k.canRender) void k.go();
      } else if (e.key === "Escape" && k.busy) k.stop();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="page-width">
      <PageHeader
        title="Speak"
        subtitle="Write a script, pick a voice, and render it on this computer."
      />

      <div className="grid gap-5 lg:grid-cols-[minmax(0,1fr)_360px]">
        {/* Left: voice, style, script, render */}
        <div className="flex min-w-0 flex-col gap-4">
          <Card className="p-4">
            {/* styles are a Firebrand feature: with any other engine the voice picker has the whole row */}
            <div className={cn("grid gap-4", actsStyles(engine) && "xl:grid-cols-2")}>
              <div>
                <Label icon={<Mic2 />}>Voice</Label>
                <VoicePicker value={voice} onChange={(v) => setStudio({ voice: v })} engine={engine} disabled={busy} />
              </div>
              {actsStyles(engine) && (
                <div className="min-w-0">
                  <Label icon={<Palette />}>Style</Label>
                  {stylesQ.isLoading && !styles.length ? (
                    <Skeleton className="h-[62px] w-full rounded-xl" />
                  ) : (
                    <StylePicker styles={styles} value={styleName} onChange={(st) => setStudio({ style: st, instruct: null })} disabled={busy} />
                  )}
                </div>
              )}
            </div>
          </Card>

          <Card raised data-tour="speak-editor" className="flex min-h-[420px] flex-col p-4 short:min-h-[300px] transition-shadow has-[textarea[aria-label=Script]:focus-visible]:ring-2 has-[textarea[aria-label=Script]:focus-visible]:ring-fire/35">
            <ScriptEditor supportsTags={!!engine?.tags} supportsStyles={actsStyles(engine)} disabled={busy} className="flex-1" />
          </Card>

          {/* Render bar */}
          <div className="flex flex-wrap items-center gap-3">
            {busy ? (
              <Button size="lg" variant="secondary" onClick={stop} leading={<Square className="size-4 fill-current" />} className="min-w-44">
                Stop <span className="ml-1 text-[11px] opacity-60">Esc</span>
              </Button>
            ) : (
              <Tooltip content="Render the whole script: every sentence checked and mastered" shortcut={`${modKey} ↵`}>
                <Button size="lg" variant="primary" onClick={go} disabled={!canRender} leading={<AudioLines className="size-[18px]" />} className="min-w-44">
                  {state.phase === "done" ? "Render again" : "Render"}
                </Button>
              </Tooltip>
            )}
            <Tooltip content="Queue as a background job; it is kept in Jobs history">
              <Button size="lg" variant="outline" onClick={queueJob} disabled={!hasText || offline} loading={createJob.isPending} leading={<ListPlus className="size-[18px]" />}>
                Render as job
              </Button>
            </Tooltip>
            <div className="min-w-0 flex-1">
              <RenderStatus
                phase={state.phase}
                startedAt={state.startedAt}
                words={wordCount}
                rtf={engineRtf(engine)}
                error={state.error}
                engineLoaded={!!engine?.loaded}
              />
            </div>
          </div>

          {(state.words.length > 0 || state.stats) && (
            <motion.div initial={{ opacity: 0, y: 8 }} animate={{ opacity: 1, y: 0 }} className="space-y-3">
              {state.stats && (
                <div className="flex flex-wrap gap-2">
                  <Stat icon={<Clock className="size-3.5" />} label="Duration" value={fmtDuration(state.stats.duration)} />
                  {state.stats.seconds != null && <Stat icon={<Zap className="size-3.5" />} label="Rendered in" value={fmtDuration(state.stats.seconds)} />}
                  {state.stats.rtf != null && <Stat icon={<Gauge className="size-3.5" />} label="Speed" value={state.stats.rtf > 0 ? `${(1 / state.stats.rtf).toFixed(1)}× real time` : "–"} />}
                  {state.stats.takes != null && <Stat icon={<Repeat className="size-3.5" />} label="Takes / redone" value={`${state.stats.takes} / ${state.stats.retries ?? 0}`} />}
                  {state.stats.engine && <Stat label="Engine" value={nameOf(state.stats.engine)} />}
                  {state.stats.warnings.map((w) => <Badge key={w} tone="warn">{w}</Badge>)}
                </div>
              )}
              <ReadAlong words={state.words} />
              {state.phase === "done" && <SubtitleButtons renderId={state.stats?.renderId ?? null} words={state.words} />}
              {state.phase === "done" && state.stats?.renderId && (
                <TakesPanel renderId={state.stats.renderId} format={format} onAudio={replaceResult} />
              )}
            </motion.div>
          )}
        </div>

        {/* Right: settings rail */}
        <Card className="h-fit px-4 py-1 lg:sticky lg:top-0">
          {enginesQ.isLoading && !engines.length ? (
            <div className="space-y-3 py-4"><Skeleton className="h-9" /><Skeleton className="h-24" /><Skeleton className="h-16" /></div>
          ) : (
            <SettingsPanel engines={engines} engine={engine} style={style} disabled={busy} />
          )}
        </Card>
      </div>
    </div>
  );
}

function Stat({ icon, label, value }: { icon?: React.ReactNode; label: string; value: string }) {
  return (
    <span className="inline-flex h-8 items-center gap-1.5 rounded-full border border-line bg-surface px-3 text-[12.5px]">
      {icon && <span className="text-muted">{icon}</span>}
      <span className="text-muted">{label}</span>
      <span className="font-semibold text-ink tabular">{value}</span>
    </span>
  );
}

function RenderStatus({ phase, startedAt, words, rtf, error, engineLoaded }: {
  phase: string;
  startedAt?: number;
  words: number;
  rtf?: number | null;
  error: string | null;
  engineLoaded: boolean;
}) {
  const working = phase === "starting" || phase === "rendering";
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!working) return;
    const t = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(t);
  }, [working]);
  if (working) {
    const elapsed = startedAt ? Math.max(0, (now - startedAt) / 1000) : 0;
    // a rough expectation: about 2.6 spoken words a second, made at the engine's real-time factor, sentences in
    // parallel (so never less than a few seconds); the bar never claims to be done before the render is
    const estimate = engineLoaded && rtf ? Math.max(4, (words / 2.6) * rtf * 1.4) : null;
    const frac = estimate ? Math.min(0.95, elapsed / estimate) : null;
    const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
    return (
      <div role="status" className="flex min-w-0 items-center gap-3 text-[13px] text-muted">
        {frac != null ? (
          <ProgressBar value={frac} className="max-w-48" />
        ) : (
          <span className="size-2 shrink-0 animate-pulse rounded-full bg-fire" />
        )}
        <span className="shrink-0 tabular text-ink-2">
          {clock(elapsed)}
          {estimate && elapsed < estimate * 1.5 && <span className="text-faint"> / ~{clock(estimate)}</span>}
        </span>
        <span className="truncate">{engineLoaded ? "Rendering and checking every sentence" : "Loading the engine (the first time takes a minute or two)"}</span>
      </div>
    );
  }
  if (phase === "error" && error) return <p role="alert" className="line-clamp-2 text-[13px] text-bad" title={error}>{error}</p>;
  return null;
}
