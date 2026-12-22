import { AudioLines, Ban, BookOpen, Download, HardDriveDownload, Languages, Layers, Library, MessagesSquare, Mic, Palette, Play, Sparkles, Trash2 } from "@/components/icons";
import { jobStep } from "./jobStep";
import type { Job } from "@/lib/api/types";
import { errMessage } from "@/lib/api/hooks";
import { toast } from "sonner";
import { cn, fmtDuration, relTime } from "@/lib/utils";
import { usePlayer } from "@/stores/player";
import { ArtTile, Badge, Button, Equalizer, ProgressBar, Tooltip } from "@/components/ui";
import { downloadJobAudio, plainError, hasAudio, jobAudioSrc, isTerminal, jobTitle, kindLabel, resultNumber, statusLabel, statusTone } from "./jobUtils";

const KIND_ICON: Record<Job["kind"], typeof AudioLines> = {
  tts: AudioLines, batch: Layers, design: Sparkles, previews: Play, project: BookOpen, style_refs: Palette, dialogue: MessagesSquare, install: HardDriveDownload, dub: Languages, voices: Library, writer: Sparkles, fast_speech: Mic,
};

export function JobRow({
  job,
  selected,
  onSelect,
  onCancel,
  onDelete,
}: {
  job: Job;
  selected: boolean;
  onSelect: () => void;
  onCancel: () => void;
  onDelete: () => void;
}) {
  const isCurrent = usePlayer((s) => s.track?.id === job.id);
  const isPlaying = usePlayer((s) => s.playing && s.track?.id === job.id);
  const Icon = KIND_ICON[job.kind] ?? AudioLines;
  const title = jobTitle(job);
  // window.open does nothing useful in the desktop webview (or leaks a token-bearing URL to the browser): fetch the
  // file and save it through the system save dialog instead
  const download = async () => {
    try {
      await downloadJobAudio(job);
    } catch (e) {
      toast.error(`Download failed: ${errMessage(e)}`);
    }
  };
  const running = job.status === "running";
  const duration = resultNumber(job, "duration");
  const err = plainError(job);

  const play = () => {
    const player = usePlayer.getState();
    if (isCurrent) {
      player.toggle();
      return;
    }
    player.load({ id: job.id, title, subtitle: `${kindLabel(job.kind)}, ${relTime(job.created)}`, src: jobAudioSrc(job), href: `/jobs/${job.id}`, duration });
  };

  return (
    <div
      role="button"
      tabIndex={0}
      aria-pressed={selected}
      onClick={onSelect}
      onKeyDown={(e) => {
        // keys pressed on the row's own buttons (play, download, delete) belong to those buttons
        if (e.target !== e.currentTarget) return;
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onSelect();
        }
      }}
      className={cn(
        "group flex cursor-pointer items-center gap-4 rounded-xl border px-3 py-3 transition-[background,border,box-shadow]",
        selected ? "surface-raised border-fire/40" : "border-transparent hover:bg-surface/70",
      )}
    >
      <ArtTile seed={job.id} className="size-12 shrink-0">
        {running ? <Equalizer className="text-white" /> : <Icon className="size-5 opacity-90" />}
      </ArtTile>

      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <span className="truncate text-[14px] font-semibold text-ink">{title}</span>
          <Badge tone={statusTone(job.status)} dot={!running}>
            {running && <Equalizer className="h-2.5" />}
            {statusLabel(job.status)}
          </Badge>
        </div>
        <p className="mt-0.5 text-[12px] text-muted">
          {kindLabel(job.kind)}, {relTime(job.created)}
          {job.elapsed != null && <span className="tabular">, took {fmtDuration(job.elapsed)}</span>}
          {duration != null && <span className="tabular">, {fmtDuration(duration)} of audio</span>}
        </p>
        {running && (
          <div className="mt-2 flex items-center gap-3">
            <ProgressBar value={job.progress ?? 0} className="max-w-xs" />
            <span className="truncate text-[12px] text-muted">
              {(() => {
                const st = jobStep(job.step, job.steps);
                return st && <span className="tabular">Step {st.at} of {st.of}{job.message ? ": " : ""}</span>;
              })()}
              {job.message}
            </span>
          </div>
        )}
        {err && <p className="mt-1 truncate text-[12px] text-bad" title={err.detail ?? err.text}>{err.text}</p>}
      </div>

      <div className="flex shrink-0 items-center gap-1" onClick={(e) => e.stopPropagation()}>
        {hasAudio(job) && (
          <>
            <Tooltip content={isPlaying ? "Pause" : "Play"}>
              <Button variant={isCurrent ? "soft" : "ghost"} size="icon-sm" aria-label={isPlaying ? "Pause" : `Play ${title}`} onClick={play}>
                {isPlaying ? <Equalizer className="h-3 text-fire" /> : <Play className="size-4" />}
              </Button>
            </Tooltip>
            <Tooltip content="Download audio">
              <Button variant="ghost" size="icon-sm" aria-label={`Download ${title}`} onClick={download}>
                <Download className="size-4" />
              </Button>
            </Tooltip>
          </>
        )}
        {!isTerminal(job) && (
          <Tooltip content="Cancel job">
            <Button variant="ghost" size="icon-sm" aria-label={`Cancel ${title}`} onClick={onCancel}>
              <Ban className="size-4" />
            </Button>
          </Tooltip>
        )}
        {isTerminal(job) && (
          <Tooltip content="Delete job">
            <Button variant="ghost" size="icon-sm" aria-label={`Delete ${title}`} onClick={onDelete} className="hover:text-bad">
              <Trash2 className="size-4" />
            </Button>
          </Tooltip>
        )}
      </div>
    </div>
  );
}
