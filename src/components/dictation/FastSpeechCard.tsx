import { useEffect, useState } from "react";
import { toast } from "sonner";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Download, Trash2, X, Zap } from "@/components/icons";
import { api } from "@/lib/api/client";
import { errMessage, useJobs } from "@/lib/api/hooks";
import { jobActive, jobError, useLiveJob } from "@/components/onboarding/useLiveJob";
import { Badge, Button, Card, CardBody, ConfirmDialog, ProgressBar } from "@/components/ui";

const KEY = ["dictation-fast-speech"];

/** The optional faster model for English dictation. Shown only where it helps: not with an NVIDIA card (dictation runs
 * on it already), nor without the memory for it. */
export function FastSpeechCard() {
  const qc = useQueryClient();
  const st = useQuery({ queryKey: KEY, queryFn: api.fastSpeech, staleTime: 60_000 }).data;
  // the download is a server job: follow it whichever page or click started it
  const latest = useJobs({ kind: "fast_speech", limit: 1 }).data?.jobs?.[0] ?? null;
  const [jobId, setJobId] = useState<string | null>(null);
  const followed = jobId ?? (latest && jobActive(latest) ? latest.id : null);
  const job = useLiveJob(followed) ?? (latest && latest.id === followed ? latest : undefined);
  const running = jobActive(job);
  const error = jobId && job?.status === "failed" ? jobError(job) : null;
  const [removing, setRemoving] = useState(false);
  const install = useMutation({
    mutationFn: api.installFastSpeech,
    onSuccess: (j) => {
      setJobId(j.id);
      void qc.invalidateQueries({ queryKey: ["jobs"] });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
  const cancel = useMutation({ mutationFn: (id: string) => api.cancelJob(id), onError: (e) => toast.error(errMessage(e)) });
  const remove = useMutation({
    mutationFn: api.removeFastSpeech,
    onSuccess: (s) => {
      setRemoving(false);
      qc.setQueryData(KEY, s);
    },
    onError: (e) => toast.error(errMessage(e)),
  });
  useEffect(() => {
    if (job?.status === "done") void qc.invalidateQueries({ queryKey: KEY });
  }, [job?.status, qc]);

  if (!st || (!st.suits && !st.installed)) return null;
  const size = `${Math.round(st.size_gb * 1000)} MB`;
  return (
    <Card>
      <CardBody className="pt-5">
        <div className="flex flex-wrap items-start justify-between gap-4">
          <div className="flex min-w-0 flex-1 items-start gap-3">
            <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-fire-soft text-fire"><Zap className="size-5" /></span>
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <h2 className="text-[15px] font-semibold text-ink">Faster English dictation</h2>
                {st.installed && <Badge tone="ok" dot>Installed</Badge>}
              </div>
              <p className="mt-1 text-[13px] leading-relaxed text-muted">
                A speech model that writes English quicker and with fewer mistakes on computers without an NVIDIA card. Other languages are written as before.
                It works offline and uses about 1.3 GB of memory while you dictate.
              </p>
              <p className="mt-1 text-[12px] text-faint">
                {st.installed ? "Quickest when English is your only dictation language. " : ""}Parakeet by NVIDIA, CC BY 4.0
              </p>
            </div>
          </div>
          {!st.installed && !running && (
            <Button variant="outline" leading={<Download className="size-4" />} loading={install.isPending} onClick={() => install.mutate()}>
              {error ? "Try again" : `Download (${size})`}
            </Button>
          )}
          {st.installed && (
            <Button variant="ghost" size="sm" leading={<Trash2 className="size-4" />} onClick={() => setRemoving(true)}>Remove</Button>
          )}
        </div>
        {running && job && (
          <div className="mt-4">
            <div className="mb-1.5 flex items-center justify-between gap-3 text-[12.5px] text-muted">
              <span role="status" className="truncate">{job.message || "Starting…"}</span>
              <span className="tabular">{Math.round((job.progress ?? 0) * 100)}%</span>
            </div>
            <ProgressBar value={job.progress ?? 0} label="Downloading faster dictation" />
            <Button className="mt-2" size="sm" variant="ghost" leading={<X className="size-3.5" />} loading={cancel.isPending} onClick={() => cancel.mutate(job.id)}>Cancel</Button>
          </div>
        )}
        {error && <p role="alert" className="mt-3 rounded-md bg-bad-soft px-3 py-2 text-[12.5px] text-bad">{error}</p>}
      </CardBody>
      <ConfirmDialog
        open={removing}
        onOpenChange={setRemoving}
        title="Remove faster English dictation?"
        description={`Its model is deleted from this computer (${size} freed). Dictation goes on with the standard model; you can download it again any time.`}
        confirmLabel="Remove"
        destructive
        loading={remove.isPending}
        onConfirm={() => remove.mutate()}
      />
    </Card>
  );
}
