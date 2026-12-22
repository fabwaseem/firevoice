import { useEffect, useState } from "react";
import { ConfirmDialog } from "@/components/ui";
import { inTauri } from "@/lib/backend";
import { invoke, listen } from "@/lib/ipc";
import { useJobs } from "@/lib/api/hooks";
import { useMaking } from "@/stores/session";

/** Closing FireVoice stops its engine, and with it whatever is being made. While something is, the shell asks here
 * first (with dictation on, or on a Mac, closing only hides the window and nothing stops: then it never asks). */
export function CloseGuard() {
  const making = useMaking();
  const jobs = (useJobs({ limit: 50 }).data?.jobs ?? []).filter((j) => j.status === "running" || j.status === "queued");
  const working = making || jobs.length > 0;
  const [ask, setAsk] = useState(false);

  useEffect(() => {
    if (inTauri()) void invoke("window_working", { working }).catch(() => undefined);
    if (!working) setAsk(false);   // it finished while the question was open
  }, [working]);
  useEffect(() => {
    if (!inTauri()) return;
    const off = listen("close-asked", () => setAsk(true));
    return () => void off.then((f) => f());
  }, []);

  const what = jobs.some((j) => j.kind === "install") ? "An engine is still installing" : making ? "FireVoice is still making something" : jobs.length === 1 ? "A background job is still running" : `${jobs.length} background jobs are not finished`;
  return (
    <ConfirmDialog
      open={ask}
      onOpenChange={setAsk}
      title="Close FireVoice now?"
      description={`${what}. Closing stops it, and the unfinished part is lost.`}
      confirmLabel="Close anyway"
      destructive
      onConfirm={() => void invoke("app_quit")}
    />
  );
}
