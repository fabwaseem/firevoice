import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { toast } from "sonner";
import { api, ApiError, subscribeJobEvents } from "./client";
import type { HistoryItem, HistoryKind, Job, Style, Voice } from "./types";
import { useSettings } from "@/stores/settings";
import { engineName } from "@/lib/engineNames";

export const qk = {
  health: ["health"] as const,
  system: ["system"] as const,
  options: ["options"] as const,
  engines: ["engines"] as const,
  voices: (f?: Record<string, string | undefined>) => ["voices", f ?? {}] as const,
  voice: (id: string) => ["voice", id] as const,
  styles: ["styles"] as const,
  jobs: (f?: Record<string, string | number | undefined>) => ["jobs", f ?? {}] as const,
  job: (id: string) => ["job", id] as const,
  dictionary: ["dictionary"] as const,
  projects: ["projects"] as const,
  project: (id: string) => ["project", id] as const,
  kept: (id: string) => ["kept", id] as const,
  installPlan: (name: string) => ["install-plan", name] as const,
  paths: ["paths"] as const,
  history: (f?: Record<string, string | number | undefined>) => ["history", f ?? {}] as const,
};

/** Every number for the Stats screen over the last `days` days (0 = all time). */
export function useStats(days: number) {
  return useQuery({ queryKey: ["stats", days], queryFn: () => api.stats(days), staleTime: 20_000, refetchInterval: 60_000, retry: 1, placeholderData: keepPreviousData });
}

/** Saved outputs, newest first (all kinds, or the given ones). */
export function useHistory(kind?: HistoryKind | HistoryKind[], opts: { limit?: number; q?: string } = {}) {
  const k = Array.isArray(kind) ? kind.join(",") : kind;
  return useQuery({
    queryKey: qk.history({ kind: k, limit: opts.limit, q: opts.q }),
    queryFn: () => api.history({ kind, limit: opts.limit, q: opts.q }),
    staleTime: 15_000,
    retry: 1,
  });
}

export function useDeleteHistory() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (item: HistoryItem) => api.deleteHistory(item),
    onSuccess: () => {
      toast.success("Deleted");
      qc.invalidateQueries({ queryKey: ["history"] });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useInstallPlan(name: string, enabled = true) {
  return useQuery({ queryKey: qk.installPlan(name), queryFn: () => api.installPlan(name), enabled, staleTime: 60_000 });
}

/** The newest install job for an engine that is still queued or running, if any (so a card shows it after a reload). */
export function useActiveInstall(name: string) {
  const jobs = useJobs({ kind: "install", limit: 50 });
  return (jobs.data?.jobs ?? []).find((j) => j.payload?.engine === name && (j.status === "queued" || j.status === "running")) ?? null;
}

export function useInstallEngine() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ name, force }: { name: string; force?: boolean }) => api.installEngine(name, force),
    onSuccess: (job) => {
      qc.setQueryData(qk.job(job.id), job);
      qc.invalidateQueries({ queryKey: ["jobs"] });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useUninstallEngine() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ name, weights }: { name: string; weights?: boolean }) => api.uninstallEngine(name, weights),
    onSuccess: (r) => {
      toast.success(`${engineName(r.engine)} removed` + (r.also_affects.length ? ` (this also affects ${r.also_affects.map(engineName).join(", ")})` : ""));
      qc.invalidateQueries({ queryKey: qk.engines });
      qc.invalidateQueries({ queryKey: qk.options });
      qc.invalidateQueries({ queryKey: ["install-plan"] });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useSetupReport(enabled = true) {
  return useQuery({ queryKey: ["setup-report"], queryFn: api.setupReport, enabled, staleTime: 30_000, retry: 1 });
}

export function usePaths() {
  return useQuery({ queryKey: qk.paths, queryFn: api.paths, staleTime: 30_000 });
}

export function useSaveSettings() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: api.saveSettings,
    onSuccess: (r) => {
      qc.setQueryData(qk.paths, r.paths);
      toast.success(r.restart_required ? "Saved. Restart FireVoice to use the new folders." : "Saved");
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useDictionary() {
  return useQuery({ queryKey: qk.dictionary, queryFn: api.dictionary });
}

export function useProjects() {
  return useQuery({ queryKey: qk.projects, queryFn: api.projects });
}

export function useProject(id: string | null | undefined) {
  return useQuery({ queryKey: qk.project(id ?? ""), queryFn: () => api.project(id!), enabled: !!id });
}

export function useKeptRender(id: string | null | undefined) {
  return useQuery({ queryKey: qk.kept(id ?? ""), queryFn: () => api.keptRender(id!), enabled: !!id });
}

export function errMessage(e: unknown): string {
  if (e instanceof ApiError) return e.message;
  if (e instanceof TypeError) return "Cannot reach FireVoice right now. Check that it is running, then try again.";
  if (e instanceof Error) return e.message;
  return String(e);
}

export function useHealth() {
  const server = useSettings((s) => s.serverUrl);
  return useQuery({
    queryKey: [...qk.health, server],
    queryFn: api.health,
    // while the engine starts, ask twice a second so the app opens the moment it is up (local and cheap: a refused
    // connection answers at once); after half a minute of no answer, every 3 s. Counted from the last good answer, so
    // a later restart is picked up as fast as the first start (a session-long error count never went back down).
    refetchInterval: (q) => {
      if (q.state.status !== "error") return 15000;
      const fresh = q.state.dataUpdatedAt ? Date.now() - q.state.dataUpdatedAt < 45_000 : q.state.errorUpdateCount < 60;
      return fresh ? 500 : 3000;
    },
    retry: false,
    staleTime: 5000,
  });
}

export function useSystem(enabled = true) {
  return useQuery({ queryKey: qk.system, queryFn: api.system, refetchInterval: 15_000, enabled, retry: 1 });
}

export function useOptions() {
  return useQuery({ queryKey: qk.options, queryFn: api.options, staleTime: 60_000, retry: 1 });
}

export function useEngines(task: "tts" | "sfx" | "vc" | "all" = "tts") {
  return useQuery({ queryKey: [...qk.engines, task], queryFn: () => api.engines(task), refetchInterval: 30_000, retry: 1 });
}

/** Engine id -> its FireVoice name ("voxcpm2" -> "Inferno"); unknown ids come back unchanged. */
export function useEngineName() {
  const all = useEngines("all");
  return (id?: string | null) => (id ? (all.data ?? []).find((e) => e.name === id)?.title ?? engineName(id) : "");
}

export function useVoices(filters?: { language?: string; gender?: string; kind?: string; tag?: string; q?: string }) {
  const clean = Object.fromEntries(Object.entries(filters ?? {}).filter(([, v]) => v)) as Record<string, string>;
  // keep showing the last list while a new search or filter loads
  return useQuery({ queryKey: qk.voices(clean), queryFn: () => api.voices(clean), staleTime: 30_000, retry: 1, placeholderData: (prev) => prev });
}

export function useVoiceCollections() {
  return useQuery({ queryKey: ["voice-collections"], queryFn: api.voiceCollections, staleTime: 60_000, retry: 1 });
}

export function useVoice(id: string | null) {
  return useQuery({ queryKey: qk.voice(id ?? ""), queryFn: () => api.voice(id!), enabled: !!id, retry: 1 });
}

export function useStyles() {
  return useQuery({ queryKey: qk.styles, queryFn: api.styles, staleTime: 60_000, retry: 1 });
}

export function useJobs(filters?: { status?: string; kind?: string; limit?: number }) {
  return useQuery({ queryKey: qk.jobs(filters), queryFn: () => api.jobs(filters), staleTime: 5000, retry: 1 });
}

export function useJob(id: string | null) {
  return useQuery({ queryKey: qk.job(id ?? ""), queryFn: () => api.job(id!), enabled: !!id, retry: 1 });
}

/** Keeps every cached job list and job in sync with the server's SSE feed. Mount once in the shell. */
export function useJobFeed(onConnection?: (open: boolean) => void) {
  const qc = useQueryClient();
  const server = useSettings((s) => s.serverUrl);
  const token = useSettings((s) => s.token);
  useEffect(() => {
    const unsub = subscribeJobEvents((e) => {
      const job = e.job;
      if (e.type === "deleted") {
        qc.removeQueries({ queryKey: qk.job(job.id) });
        qc.setQueriesData<{ jobs: Job[]; counts: Record<string, number> }>({ queryKey: ["jobs"] }, (old) =>
          old ? { ...old, jobs: old.jobs.filter((j) => j.id !== job.id) } : old,
        );
        qc.invalidateQueries({ queryKey: ["jobs"] });
        return;
      }
      qc.setQueryData(qk.job(job.id), job);
      // every cached list gets the update; a job it does not hold yet joins only the lists whose filters it matches
      // (an "install" list must not gain other kinds of jobs, or it changes on every event and back on every refresh)
      for (const q of qc.getQueryCache().findAll({ queryKey: ["jobs"] })) {
        const f = (q.queryKey[1] ?? {}) as { kind?: string; status?: string };
        qc.setQueryData<{ jobs: Job[]; counts: Record<string, number> }>(q.queryKey, (old) => {
          if (!old) return old;
          const idx = old.jobs.findIndex((j) => j.id === job.id);
          if (idx >= 0) return { ...old, jobs: old.jobs.map((j) => (j.id === job.id ? job : j)) };
          if ((f.kind && f.kind !== job.kind) || (f.status && f.status !== job.status)) return old;
          return { ...old, jobs: [job, ...old.jobs] };
        });
      }
      if (e.type === "done" || e.type === "failed" || e.type === "cancelled" || ["done", "failed", "cancelled"].includes(job.status)) {
        qc.invalidateQueries({ queryKey: ["jobs"] });
        qc.invalidateQueries({ queryKey: qk.system });
        if (job.kind === "design") qc.invalidateQueries({ queryKey: ["voices"] });
      }
    }, onConnection);
    return unsub;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [qc, server, token]);
}

// ---------------------------------------------------------------- mutations
export function useLoadEngine() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ name, workers }: { name: string; workers?: number }) => api.loadEngine(name, workers),
    onSuccess: (_, v) => {
      toast.success(`${engineName(v.name)} is loaded`);
      qc.invalidateQueries({ queryKey: qk.engines });
      qc.invalidateQueries({ queryKey: qk.system });
      qc.invalidateQueries({ queryKey: qk.options });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useUnloadEngine() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => api.unloadEngine(name),
    onSuccess: (_, name) => {
      toast.success(`${engineName(name)} unloaded`);
      qc.invalidateQueries({ queryKey: qk.engines });
      qc.invalidateQueries({ queryKey: qk.system });
      qc.invalidateQueries({ queryKey: qk.options });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useUpdateVoice() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, patch }: { id: string; patch: Parameters<typeof api.updateVoice>[1] }) => api.updateVoice(id, patch),
    onMutate: async ({ id, patch }) => {
      await qc.cancelQueries({ queryKey: ["voices"] });
      const prev = qc.getQueriesData<Voice[]>({ queryKey: ["voices"] });
      qc.setQueriesData<Voice[]>({ queryKey: ["voices"] }, (old) => old?.map((v) => (v.voice_id === id ? { ...v, ...patch } : v)));
      return { prev };
    },
    onError: (e, _v, ctx) => {
      ctx?.prev.forEach(([k, d]) => qc.setQueryData(k, d));
      toast.error(errMessage(e));
    },
    onSettled: (_d, _e, { id }) => {
      qc.invalidateQueries({ queryKey: ["voices"] });
      qc.invalidateQueries({ queryKey: qk.voice(id) });
    },
  });
}

export function useDeleteVoice() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.deleteVoice(id),
    onSuccess: () => {
      toast.success("Voice removed");
      qc.invalidateQueries({ queryKey: ["voices"] });
      qc.invalidateQueries({ queryKey: qk.options });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useSetDefaultVoice() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.setDefaultVoice(id),
    onSuccess: () => {
      toast.success("Default voice updated");
      qc.invalidateQueries({ queryKey: ["voices"] });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useAddVoice() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (form: FormData) => api.addVoice(form),
    onSuccess: (v) => {
      toast.success(`Added voice “${v.name}”`);
      qc.invalidateQueries({ queryKey: ["voices"] });
      qc.invalidateQueries({ queryKey: qk.options });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useDesignVoice() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (body: Parameters<typeof api.designVoice>[0]) => api.designVoice(body, false) as Promise<Job>,
    onSuccess: (job) => {
      toast.success(`Designing “${job.title || "voice"}” in the background`);
      qc.invalidateQueries({ queryKey: ["jobs"] });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function usePutStyle() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ name, body }: { name: string; body: Partial<Style> }) => api.putStyle(name, body),
    onSuccess: (_, { name }) => {
      toast.success(`Style “${name}” saved`);
      qc.invalidateQueries({ queryKey: qk.styles });
      qc.invalidateQueries({ queryKey: qk.options });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useDeleteStyle() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (name: string) => api.deleteStyle(name),
    onSuccess: () => {
      toast.success("Style removed");
      qc.invalidateQueries({ queryKey: qk.styles });
      qc.invalidateQueries({ queryKey: qk.options });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useCreateJob() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ kind, payload, title }: { kind: Job["kind"]; payload: Record<string, unknown>; title?: string }) => api.createJob(kind, payload, title),
    onSuccess: (job) => {
      toast.success(job.title ? `Queued “${job.title}”` : "Added to the queue");
      qc.invalidateQueries({ queryKey: ["jobs"] });
    },
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useCancelJob() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.cancelJob(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["jobs"] }),
    onError: (e) => toast.error(errMessage(e)),
  });
}

export function useDeleteJob() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: (id: string) => api.deleteJob(id),
    onSuccess: () => qc.invalidateQueries({ queryKey: ["jobs"] }),
    onError: (e) => toast.error(errMessage(e)),
  });
}
