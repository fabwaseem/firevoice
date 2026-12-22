import { useEffect, useRef, useState } from "react";
import { VoiceOptions } from "@/components/voices/VoiceOptions";
import { useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { Download, FileText, Lightbulb, MessagesSquare, Play, Search, Square, Timer, Users } from "@/components/icons";
import { api } from "@/lib/api/client";
import { errMessage, useHealth, useStyles, useVoices, useEngines } from "@/lib/api/hooks";
import type { DialogueMix } from "@/lib/api/types";
import { saveBlob } from "@/lib/audio";
import { useStudio } from "@/stores/studio";
import { useActsStyles } from "@/lib/styles";
import { PageHeader } from "@/components/shell/PageHeader";
import { ArtTile, AudioPlayer, Badge, Button, Card, EmptyState, Label, NativeSelect, Slider, Textarea } from "@/components/ui";
import { cn, fmtTime } from "@/lib/utils";
import { RecentHistory } from "@/components/history/HistoryList";
import { useReleaseOnReplace, useSessionState } from "@/stores/session";

const EXAMPLE = `Evelyn: Hello, and welcome back to the show!
Arthur: Thanks for having me. (laughs) I promise to keep it short this time.
Evelyn: You said that last week too.
Arthur: Fair. But this time I mean it.
Narrator: He did not keep it short.`;

type Cast = Record<string, { voice?: string; style?: string }>;

// outside the component: a render keeps going on other pages, and Stop must still reach it on return
let running: AbortController | null = null;

/** Multi-speaker scripts: one line per turn as "Name: text"; every speaker keeps their own voice. */
export function DialogueView() {
  const voices = useVoices();
  const styles = useStyles();
  const studioEngine = useStudio((s) => s.engine);
  const qc = useQueryClient();
  const [script, setScript] = useSessionState("dialogue.script", () => localStorage.getItem("firevoice.dialogue") || EXAMPLE);   // a ready example on first visit
  const [speakers, setSpeakers] = useSessionState<string[]>("dialogue.speakers", []);
  const [cast, setCast] = useSessionState<Cast>("dialogue.cast", {});
  const [turnsCount, setTurnsCount] = useSessionState("dialogue.turnsCount", 0);
  const [gap, setGap] = useSessionState("dialogue.gap", 350);
  const [busy, setBusy] = useSessionState<string | null>("dialogue.busy", null);
  const [result, setResult] = useSessionState<(DialogueMix & { url: string }) | null>("dialogue.result", null);
  const [now, setNow] = useState(0);
  const player = useRef<HTMLAudioElement>(null);
  const preview = useRef<HTMLAudioElement | null>(null);

  useEffect(() => {
    const t = setTimeout(() => localStorage.setItem("firevoice.dialogue", script), 400);
    return () => clearTimeout(t);
  }, [script]);

  const online = useHealth().isSuccess;
  const detect = async (text = script, quiet = false) => {
    if (!text.trim()) {
      toast.error("Write a script first");
      return;
    }
    try {
      const r = await api.dialogueParse(text, cast);
      setSpeakers(r.speakers);
      setCast(r.cast);
      setTurnsCount(r.turns.length);
      detected.current = true;
    } catch (e) {
      if (!quiet) toast.error(errMessage(e));
    }
  };

  // the cast is ready as soon as the page opens with a script (the example on a first visit)
  // (only once the engine answers, and quietly: opening the page while it is offline is not an error)
  const detected = useRef(false);
  useEffect(() => {
    if (online && !detected.current && script.trim() && speakers.length === 0) {   // a cast from an earlier visit stays
      detected.current = true;
      void detect(script, true);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [online]);

  // Speak's engine is the default for every speaker, but only when it is a speech engine that is set up
  const speechEngines = useEngines("tts");
  const engine = studioEngine && (speechEngines.data ?? []).some((e) => e.name === studioEngine && e.ready) ? studioEngine : undefined;
  // styles are a Firebrand feature: with another engine every speaker reads in their voice's own delivery
  const { acts: styled } = useActsStyles(engine);
  const body = () => ({
    script,
    cast: styled ? cast : Object.fromEntries(Object.entries(cast).map(([n, c]) => [n, { voice: c.voice }])),
    gap_ms: gap,
    defaults: { engine },
  });
  // the mix's object URL is released when a new mix replaces it (it stays while you are on other pages)
  useReleaseOnReplace(result?.url);

  const render = async () => {
    setBusy("render");
    const ctrl = (running = new AbortController());
    try {
      const r = await api.dialogue({ ...body(), format: "mp3" }, ctrl.signal);
      setResult({ ...r, url: URL.createObjectURL(r.blob) });
      void qc.invalidateQueries({ queryKey: ["history"] });
    } catch (e) {
      if (!ctrl.signal.aborted) toast.error(errMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const downloadZip = async () => {
    setBusy("zip");
    const ctrl = (running = new AbortController());
    try {
      await saveBlob(await api.dialogueZip({ ...body(), format: "wav" }, ctrl.signal), "dialogue.zip");
    } catch (e) {
      if (!ctrl.signal.aborted) toast.error(errMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const voiceOf = (id?: string) => (voices.data ?? []).find((v) => v.voice_id === id);

  return (
    <div className="page-width">
      <PageHeader title="Dialogue" subtitle="One line per turn as “Name: what they say”. Every speaker keeps their own voice; you get one mix, a track per speaker and labelled subtitles." />
      <div className="grid gap-4 lg:grid-cols-[minmax(0,1.1fr)_minmax(0,1fr)]">
        <Card className="p-4">
          <div className="mb-2 flex items-center gap-2">
            <h3 className="text-[14px] font-semibold text-ink flex items-center gap-2"><FileText className="size-4 shrink-0 text-faint" />Script</h3>
            <div className="flex-1" />
            <Button size="sm" variant="ghost" onClick={() => { setScript(EXAMPLE); void detect(EXAMPLE); }} leading={<Lightbulb className="size-3.5" />}>Example</Button>
          </div>
          <Textarea rows={14} value={script} onChange={(e) => setScript(e.target.value)} aria-label="Dialogue script"
            placeholder={"Evelyn: Hello, and welcome to the show.\nArthur: Thanks for having me. (laughs)\nNarrator: And so it began."} />
          <p className="mt-2 text-[12px] text-faint">
            Sound cues on their own line: <code className="font-mono">[sfx: a door creaks open, 2s]</code> and one{" "}
            <code className="font-mono">[music: calm lo-fi piano]</code> bed under everything (needs the sound engines from Engines).
          </p>
          <div className="mt-2 flex items-center gap-2">
            <Button variant="outline" leading={<Search className="size-4" />} onClick={() => void detect()}>Find speakers</Button>
            {turnsCount > 0 && <span className="text-[12.5px] text-muted">{turnsCount} turns, {speakers.length} speaker{speakers.length === 1 ? "" : "s"}</span>}
          </div>
        </Card>
        <Card className="p-4">
          <h3 className="mb-2 text-[14px] font-semibold text-ink flex items-center gap-2"><Users className="size-4 shrink-0 text-faint" />Cast</h3>
          {speakers.length === 0 ? (
            <EmptyState icon={<MessagesSquare className="size-5" />} title="No speakers yet" description="Write a script and press Find speakers." />
          ) : (
            <div className="space-y-2">
              {speakers.map((n) => {
                const c = cast[n] ?? {};
                const v = voiceOf(c.voice);
                return (
                  <div key={n} className="flex items-center gap-2">
                    <ArtTile seed={c.voice ?? n} image={api.voiceAvatarUrl(v)} className="size-9 shrink-0 text-[11px] font-bold">{v?.avatar ? null : n.slice(0, 2).toUpperCase()}</ArtTile>
                    <span className="w-24 shrink-0 truncate text-[13.5px] font-semibold text-ink">{n}</span>
                    <NativeSelect aria-label={`Voice for ${n}`} value={c.voice ?? ""} onChange={(e) => setCast({ ...cast, [n]: { ...c, voice: e.target.value } })}>
                      <VoiceOptions voices={voices} />
                    </NativeSelect>
{styled && (
                    <NativeSelect aria-label={`Style for ${n}`} className="w-36 shrink-0" value={c.style ?? ""} onChange={(e) => setCast({ ...cast, [n]: { ...c, style: e.target.value || undefined } })}>
                      <option value="">default style</option>
                      {(styles.data ?? []).map((s) => <option key={s.name} value={s.name}>{s.title || s.name}</option>)}
                    </NativeSelect>
                    )}
                    <Button size="icon-sm" variant="ghost" aria-label={`Hear ${n}'s voice`} onClick={() => {
                      if (!c.voice) return;
                      preview.current?.pause();
                      preview.current = new Audio(api.voicePreviewUrl(c.voice));
                      preview.current.play().catch(() => toast.error("Could not play this voice's preview"));
                    }}><Play className="size-4" /></Button>
                  </div>
                );
              })}
            </div>
          )}
          <div className="mt-4">
            <Label hint={`${gap} ms`} icon={<Timer />}>Pause between speakers</Label>
            <Slider value={gap} min={0} max={1500} step={50} onChange={setGap} ariaLabel="Pause between speakers" />
          </div>
          <Button className="mt-3" variant="primary" leading={<Play className="size-4" />} onClick={render} disabled={!speakers.length || !!busy} loading={busy === "render"}>
            Render dialogue
          </Button>
          {busy && <Button className="ml-2 mt-3" variant="outline" leading={<Square className="size-4" />} onClick={() => running?.abort()}>Stop</Button>}
          {result && (
            <div className="mt-4 space-y-2">
              <AudioPlayer ref={player} autoPlay src={result.url} label="Dialogue" onTimeUpdate={setNow} onDownload={() => void saveBlob(result.blob, "dialogue.mp3")} />
              <div className="max-h-80 space-y-0.5 overflow-y-auto">
                {result.turns.map((t, i) => {
                  const on = now >= t.start && (i === result.turns.length - 1 || now < result.turns[i + 1].start);
                  return (
                    <button key={i} type="button" onClick={() => { if (player.current) { player.current.currentTime = t.start; player.current.play().catch(() => undefined); } }}
                      className={cn("block w-full rounded-lg px-2.5 py-1.5 text-left text-[13.5px] leading-relaxed text-ink-2 hover:bg-surface-2", on && "bg-fire-soft text-ink")}>
                      <Badge>{t.speaker}</Badge> {t.text} <span className="text-[11.5px] text-muted">{fmtTime(t.start)}</span>
                    </button>
                  );
                })}
              </div>
              <div className="flex flex-wrap gap-2">
                <Button size="sm" variant="ghost" leading={<Download className="size-4" />} onClick={() => void saveBlob(result.blob, "dialogue.mp3")}>Mix (MP3)</Button>
                <Button size="sm" variant="ghost" leading={<Download className="size-4" />} onClick={downloadZip} loading={busy === "zip"}>Mix, stems and subtitles (zip)</Button>
              </div>
            </div>
          )}
        </Card>
      </div>
      <RecentHistory kinds={["dialogue"]} title="Recent dialogues" limit={5} empty="Dialogues you render are saved automatically and listed here." />
    </div>
  );
}
